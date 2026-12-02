//! Rewriting stored plugin values in place, for field migrations.
//!
//! A plugin can change what a field holds between versions (text becomes
//! rows, seconds become a time). The host finds the values that still have
//! the old form ([`Store::plugin_values`]), asks the plugin for their new
//! form and writes it back with [`Store::replace_value`]. That write is not a
//! user edit: it opens no undo step, so it is not on the undo stack. (The
//! host makes a backup first; see the app's upgrade runner.)
//!
//! It is an **undo barrier** though: steps recorded before it hold inverse SQL
//! for the old shape of the values, and replaying one would write that shape
//! back. So a rewrite that writes values drops the earlier undo history in
//! its own transaction, and [`Store::undo`] answers "nothing to undo" at the
//! barrier, exactly as for an empty history. Steps recorded afterwards undo as
//! usual. There is no redo (see the `undo` module), so there is no redo past
//! the barrier either. D66 accepts losing undo across an upgrade.
//!
//! [`Store::replace_values`] writes a batch in one transaction. If a value of
//! the batch fails (a slot that is gone, a number that cannot be stored) the
//! transaction is rolled back and the batch leaves no trace; batches
//! committed earlier stay, which is why the runner writes a chunk at a time
//! and records the plugin's version only after the last one.

use diurna_sdk::{FieldValue, Phase};
use rusqlite::{params, Row, TransactionBehavior};

use crate::columns::{opt_date_col, InRow, SqlDate, SqlPhase};
use crate::fields::{check_write, decode, encode};
use crate::undo::cut_history;
use crate::{Store, StoreError};
use diurna_core::Date;

/// Where a stored plugin value lives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValuePlace {
    /// A field of an item: the series-level value (`date` is `None`) or a
    /// day's override.
    Field {
        /// The stored item's id.
        item_id: String,
        /// The day of an override, `None` for the series-level slot.
        date: Option<Date>,
        /// The phase the value is stored in.
        phase: Phase,
    },
    /// A plugin setting.
    Setting,
}

/// One value a plugin stored, with where it is.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredValue {
    /// The slot.
    pub place: ValuePlace,
    /// The type of the item a field belongs to; `None` for a setting.
    pub item_type: Option<String>,
    /// The field or setting key.
    pub key: String,
    /// The value as stored.
    pub value: FieldValue,
}

/// Reads a row of `item_fields` as selected by [`Store::plugin_values`]
/// into the value of `plugin`'s field it holds.
///
/// # Errors
///
/// [`StoreError::MalformedRow`] if the date is bad and
/// [`StoreError::MalformedValue`] if the phase or value is.
fn stored_from_row(r: &Row<'_>, plugin: &str) -> Result<StoredValue, StoreError> {
    let key: String = r.get(3)?;
    let row_key = format!("{plugin}.{key}");
    let date = opt_date_col(r, 1, "item_fields", &row_key)?;
    let phase = r.get::<_, SqlPhase>(2).in_row("item_fields", &row_key)?;
    Ok(StoredValue {
        value: decode("item_fields", &row_key, &r.get::<_, String>(4)?)?,
        place: ValuePlace::Field {
            item_id: r.get(0)?,
            date,
            phase: phase.phase(),
        },
        item_type: Some(r.get(5)?),
        key,
    })
}

impl Store {
    /// Every value `plugin` has stored, item fields first (ordered by item,
    /// day, phase and key) and then settings (by key).
    ///
    /// # Errors
    ///
    /// [`StoreError::MalformedRow`] if a stored date is not a real day;
    /// [`StoreError::MalformedValue`] if a stored value is not a field value;
    /// [`StoreError::Sqlite`] on database failure.
    pub fn plugin_values(&self, plugin: &str) -> Result<Vec<StoredValue>, StoreError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT f.item_id, f.date, f.phase, f.key, f.value_json, i.type_id
             FROM item_fields f JOIN items i ON i.id = f.item_id
             WHERE f.plugin = ?1
             ORDER BY f.item_id, COALESCE(f.date, ''), f.phase, f.key",
        )?;
        let mut values = stmt
            .query_map([plugin], |r| Ok(stored_from_row(r, plugin)))?
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .collect::<Result<Vec<_>, _>>()?;
        for field in self.settings(plugin)? {
            values.push(StoredValue {
                place: ValuePlace::Setting,
                item_type: None,
                key: field.key,
                value: field.value,
            });
        }
        Ok(values)
    }

    /// Replaces the value at `at` with `new`, as a migration and not as an
    /// edit: no undo step is opened, so the write is not on the undo stack, and
    /// it is an undo barrier (see [`Store::replace_values`]). The slot must
    /// exist. Same as [`Store::replace_values`] for one value.
    ///
    /// # Errors
    ///
    /// As [`Store::replace_values`].
    pub fn replace_value(
        &mut self,
        plugin: &str,
        at: &StoredValue,
        new: &FieldValue,
    ) -> Result<(), StoreError> {
        self.replace_values(plugin, &[(at, new)])
    }

    /// Replaces several values in one transaction, as a migration: no undo
    /// step is opened, so the writes are not on the undo stack. Either all of
    /// them are written or, if one fails, none (a failing value leaves the
    /// batch unwritten; batches written before stay). Every slot must exist.
    ///
    /// A batch that writes values is an **undo barrier**: the undo history
    /// recorded so far is dropped in the same transaction, so
    /// [`Store::undo`] returns `None` instead of replaying inverse SQL for the
    /// old shape of the values. Steps recorded after the batch undo normally,
    /// back to the barrier. An empty batch, and one that fails, change nothing
    /// and leave the history alone.
    ///
    /// # Errors
    ///
    /// [`StoreError::InvalidPluginData`] for a number that is not finite, an
    /// empty name, a slot in the phase [`Phase::Both`] (none can exist), or a
    /// slot that is gone; [`StoreError::Sqlite`] on database
    /// failure.
    pub fn replace_values(
        &mut self,
        plugin: &str,
        replacements: &[(&StoredValue, &FieldValue)],
    ) -> Result<(), StoreError> {
        // Checked and encoded first, so a bad value fails before any write.
        let encoded = replacements
            .iter()
            .map(|(at, new)| {
                check_write(plugin, &at.key, new)?;
                // A slot in the phase `both` cannot exist.
                let phase = match &at.place {
                    ValuePlace::Field { phase, .. } => Some(SqlPhase::new(*phase)?),
                    ValuePlace::Setting => None,
                };
                Ok((*at, phase, encode(new)?))
            })
            .collect::<Result<Vec<_>, StoreError>>()?;
        // IMMEDIATE: the write lock is taken at once, not at the first write.
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        for (at, sql_phase, json) in encoded {
            let changed = match &at.place {
                ValuePlace::Setting => tx.execute(
                    "UPDATE plugin_settings SET value_json = ?3 WHERE plugin = ?1 AND key = ?2",
                    params![plugin, at.key, json],
                )?,
                ValuePlace::Field { item_id, date, .. } => tx.execute(
                    "UPDATE item_fields SET value_json = ?6
                     WHERE item_id = ?1 AND date IS ?2 AND plugin = ?3
                       AND key = ?4 AND phase = ?5",
                    params![item_id, date.map(SqlDate), plugin, at.key, sql_phase, json],
                )?,
            };
            if changed == 0 {
                // Dropping the transaction rolls the batch back.
                return Err(StoreError::InvalidPluginData(format!(
                    "{plugin}.{}: the value to replace is gone",
                    at.key
                )));
            }
        }
        if !replacements.is_empty() {
            // The barrier: older steps would write back the old shape.
            cut_history(&tx)?;
        }
        tx.commit()?;
        Ok(())
    }
}
