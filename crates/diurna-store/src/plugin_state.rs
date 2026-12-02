//! Per-plugin state that belongs to no item: settings and dismissed
//! proposals.
//!
//! - **Settings** (`plugin_settings`) hold the values of the settings a
//!   plugin declares in its manifest, as the same JSON of [`FieldValue`] that
//!   item fields use. The store does not know manifests; the host validates a
//!   value against the setting's field-def first
//!   (`diurna_host::validate_setting_write`). Values of settings a newer
//!   plugin version no longer declares are kept.
//! - **Dismissed proposals** (`dismissed_proposals`) remember `(plugin, key)`
//!   of a ghost the user dismissed, so the proposal does not come back.

use std::collections::HashSet;

use diurna_sdk::{Field, FieldValue};
use rusqlite::{params, Connection};

use crate::fields::{check_names, check_write, decode, encode};
use crate::{Store, StoreError};

/// Writes a setting inside an open step; an unchanged value logs nothing.
pub(crate) fn upsert_setting(
    conn: &Connection,
    plugin: &str,
    key: &str,
    json: &str,
) -> Result<(), StoreError> {
    conn.execute(
        "INSERT INTO plugin_settings (plugin, key, value_json) VALUES (?1, ?2, ?3)
         ON CONFLICT (plugin, key) DO UPDATE SET value_json = excluded.value_json
             WHERE value_json IS NOT excluded.value_json",
        params![plugin, key, json],
    )?;
    Ok(())
}

/// Deletes a setting inside an open step; returns whether there was one.
pub(crate) fn delete_setting(
    conn: &Connection,
    plugin: &str,
    key: &str,
) -> Result<bool, StoreError> {
    let removed = conn.execute(
        "DELETE FROM plugin_settings WHERE plugin = ?1 AND key = ?2",
        params![plugin, key],
    )?;
    Ok(removed > 0)
}

impl Store {
    /// Sets a plugin's setting, replacing any previous value. Setting the
    /// value that is already stored changes nothing and leaves no undo step.
    ///
    /// This is one undo step, labelled `Change setting`.
    ///
    /// # Errors
    ///
    /// [`StoreError::InvalidPluginData`] for an empty `plugin` or `key` or a
    /// number that is NaN or infinite; [`StoreError::Sqlite`] on database
    /// failure.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_sdk::{Field, FieldValue};
    /// use diurna_store::Store;
    ///
    /// let mut store = Store::open_in_memory()?;
    /// store.set_setting("running", "weekly_km", &FieldValue::Number(40.0))?;
    /// assert_eq!(
    ///     store.settings("running")?,
    ///     [Field::new("weekly_km", FieldValue::Number(40.0))]
    /// );
    /// # Ok::<(), diurna_store::StoreError>(())
    /// ```
    pub fn set_setting(
        &mut self,
        plugin: &str,
        key: &str,
        value: &FieldValue,
    ) -> Result<(), StoreError> {
        check_write(plugin, key, value)?;
        let json = encode(value)?;
        let tx = self.begin_step("Change setting")?;
        upsert_setting(&tx, plugin, key, &json)?;
        tx.commit()?;
        Ok(())
    }

    /// Deletes a plugin's setting and returns whether there was one. Clearing
    /// a missing setting is not an error and leaves no undo step.
    ///
    /// This is one undo step, labelled `Reset setting`.
    ///
    /// # Errors
    ///
    /// [`StoreError::Sqlite`] on database failure.
    pub fn clear_setting(&mut self, plugin: &str, key: &str) -> Result<bool, StoreError> {
        let tx = self.begin_step("Reset setting")?;
        let removed = delete_setting(&tx, plugin, key)?;
        tx.commit()?;
        Ok(removed)
    }

    /// The stored settings of a plugin, ordered by key. Settings that were
    /// never set (or were cleared) are absent; the plugin's defaults are the
    /// host's business.
    ///
    /// # Errors
    ///
    /// [`StoreError::MalformedValue`] if a stored value is not a field value;
    /// [`StoreError::Sqlite`] on database failure.
    pub fn settings(&self, plugin: &str) -> Result<Vec<Field>, StoreError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT key, value_json FROM plugin_settings WHERE plugin = ?1 ORDER BY key",
        )?;
        let rows = stmt
            .query_map([plugin], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(|(key, json)| {
                let value = decode("plugin_settings", &format!("{plugin}.{key}"), &json)?;
                Ok(Field { key, value })
            })
            .collect()
    }

    /// Records that the user dismissed the proposal `key` of `plugin` at
    /// `at_ms` (epoch milliseconds, passed in because the store has no
    /// clock). Dismissing a proposal that is already dismissed changes
    /// nothing: the first time stays.
    ///
    /// This is one undo step, labelled `Dismiss proposal`.
    ///
    /// # Errors
    ///
    /// [`StoreError::InvalidPluginData`] for an empty `plugin` or `key`;
    /// [`StoreError::Sqlite`] on database failure.
    pub fn dismiss_proposal(
        &mut self,
        plugin: &str,
        key: &str,
        at_ms: i64,
    ) -> Result<(), StoreError> {
        check_names(plugin, key)?;
        let tx = self.begin_step("Dismiss proposal")?;
        tx.execute(
            "INSERT OR IGNORE INTO dismissed_proposals (plugin, key, dismissed_at)
             VALUES (?1, ?2, ?3)",
            params![plugin, key, at_ms],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Forgets a dismissal, so the proposal may show again, and returns
    /// whether it was dismissed. Not being dismissed is not an error and
    /// leaves no undo step.
    ///
    /// This is one undo step, labelled `Restore proposal`.
    ///
    /// # Errors
    ///
    /// [`StoreError::Sqlite`] on database failure.
    pub fn undismiss(&mut self, plugin: &str, key: &str) -> Result<bool, StoreError> {
        let tx = self.begin_step("Restore proposal")?;
        let removed = tx.execute(
            "DELETE FROM dismissed_proposals WHERE plugin = ?1 AND key = ?2",
            params![plugin, key],
        )?;
        tx.commit()?;
        Ok(removed > 0)
    }

    /// The keys of the proposals of `plugin` dismissed at or after `since_ms`
    /// (epoch milliseconds, the time given to
    /// [`dismiss_proposal`](Store::dismiss_proposal)), newest first, at most
    /// `limit`. Dismissals made in the same millisecond come in reverse key order.
    ///
    /// # Errors
    ///
    /// [`StoreError::Sqlite`] on database failure.
    pub fn dismissed_since(
        &self,
        plugin: &str,
        since_ms: i64,
        limit: usize,
    ) -> Result<Vec<String>, StoreError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT key FROM dismissed_proposals
             WHERE plugin = ?1 AND dismissed_at >= ?2
             ORDER BY dismissed_at DESC, key DESC LIMIT ?3",
        )?;
        let keys = stmt
            .query_map(
                params![plugin, since_ms, i64::try_from(limit).unwrap_or(i64::MAX)],
                |r| r.get(0),
            )?
            .collect::<Result<Vec<String>, _>>()?;
        Ok(keys)
    }

    /// The keys of the proposals of `plugin` the user dismissed.
    ///
    /// # Errors
    ///
    /// [`StoreError::Sqlite`] on database failure.
    pub fn dismissed(&self, plugin: &str) -> Result<HashSet<String>, StoreError> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT key FROM dismissed_proposals WHERE plugin = ?1")?;
        let keys = stmt
            .query_map([plugin], |r| r.get(0))?
            .collect::<Result<HashSet<String>, _>>()?;
        Ok(keys)
    }
}
