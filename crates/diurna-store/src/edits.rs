//! Batches of plugin-data changes: what a command returns, applied together.
//!
//! [`Store::apply_edits`] runs a list of [`StoreEdit`]s in one IMMEDIATE
//! transaction and one undo step. Each edit does what the store method of the
//! same name does (`set_field`, `set_setting`, `put_collection_entry`, ...),
//! with the same checks, in order, so a later edit sees the earlier ones: a
//! second entry with the same `unique` value is refused, a delete after a put
//! removes it. The first failure rolls the whole batch back and leaves no
//! step. [`Store::apply_edits_unlogged`] is the same batch without an undo
//! step, for a migration that must not be undone one step at a time (like
//! [`Store::replace_values`], D56). The host validates the edits against the
//! manifest first (the store does not know manifests). A failure names the
//! edit that failed ([`EditFailure::index`]); the command layer (D55) shows it
//! to the user as "edit n: ...", counting the command's own edits.

use std::fmt;

use diurna_core::{Date, Span};
use diurna_sdk::{Field, FieldValue, Phase};
use rusqlite::{Connection, TransactionBehavior};

use crate::actuals::{check_actual, set_actual_in};
use crate::collections::{check_entry, delete_entry_in, put_entry_in};
use crate::columns::SqlPhase;
use crate::fields::{check_write, clear_field_in, encode, set_field_in, NewPlanItem};
use crate::items::new_id;
use crate::plugin_state::{delete_setting, upsert_setting};
use crate::undo::cut_history;
use crate::{CollectionRules, NewItem, Store, StoreError};

/// One change of a batch, see [`Store::apply_edits`].
#[derive(Debug, Clone, PartialEq)]
pub enum StoreEdit {
    /// As [`Store::set_field`].
    SetField {
        /// The item.
        item_id: String,
        /// The day of the occurrence, or `None` for the series-level slot.
        date: Option<Date>,
        /// The plugin namespace.
        plugin: String,
        /// The field key.
        key: String,
        /// Plan or actual.
        phase: Phase,
        /// The value.
        value: FieldValue,
    },
    /// As [`Store::clear_field`]; clearing nothing is not an error.
    ClearField {
        /// The item.
        item_id: String,
        /// The day of the occurrence, or `None`.
        date: Option<Date>,
        /// The plugin namespace.
        plugin: String,
        /// The field key.
        key: String,
        /// Plan or actual.
        phase: Phase,
    },
    /// As [`Store::set_setting`].
    SetSetting {
        /// The plugin.
        plugin: String,
        /// The setting key.
        key: String,
        /// The value.
        value: FieldValue,
    },
    /// As [`Store::clear_setting`]; clearing nothing is not an error.
    ClearSetting {
        /// The plugin.
        plugin: String,
        /// The setting key.
        key: String,
    },
    /// As [`Store::put_collection_entry`].
    PutEntry {
        /// The owning plugin.
        plugin: String,
        /// The collection id.
        collection: String,
        /// Its `unique` fields and limit.
        rules: CollectionRules,
        /// The entry key; none generates one.
        key: Option<String>,
        /// The entry's fields.
        fields: Vec<Field>,
    },
    /// As [`Store::delete_collection_entry`], except that a missing entry is
    /// [`StoreError::EntryNotFound`]: the batch was prepared for an entry that
    /// is not there.
    DeleteEntry {
        /// The collection id.
        collection: String,
        /// The entry key.
        key: String,
    },
    /// As [`Store::create_item_with_plan`], without an actual.
    CreateItem {
        /// The item.
        item: NewItem,
        /// The plugin namespace of the plan values.
        plugin: String,
        /// The plan values.
        plan: Vec<Field>,
    },
    /// As [`Store::set_actual`].
    SetActual {
        /// The item.
        item_id: String,
        /// The day of the occurrence.
        date: Date,
        /// The actual span.
        span: Span,
    },
}

/// Why [`Store::apply_edits`] changed nothing: the edit that failed, if one
/// did, and why.
#[derive(Debug)]
pub struct EditFailure {
    /// The place of the edit in the batch, from 0; `None` if no edit is to
    /// blame: the transaction could not be opened or committed.
    pub index: Option<usize>,
    /// What the store reported.
    pub error: StoreError,
}

impl EditFailure {
    /// The failure of edit `index`.
    fn at(index: usize) -> impl Fn(StoreError) -> EditFailure {
        move |error| EditFailure {
            index: Some(index),
            error,
        }
    }

    /// A failure of the transaction itself.
    fn of_transaction(error: impl Into<StoreError>) -> EditFailure {
        EditFailure {
            index: None,
            error: error.into(),
        }
    }
}

/// `edit n: <error>` (counted from 1), or just the error if no edit is to
/// blame.
impl fmt::Display for EditFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.index {
            Some(index) => write!(f, "edit {}: {}", index + 1, self.error),
            None => self.error.fmt(f),
        }
    }
}

impl std::error::Error for EditFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.error)
    }
}

/// What [`Store::apply_edits`] did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EditsApplied {
    /// The ids of the items the batch created, in order.
    pub created: Vec<String>,
}

/// An edit checked and encoded before the step opens, holding what the step
/// writes.
enum Step<'a> {
    SetField {
        item_id: &'a str,
        date: Option<Date>,
        plugin: &'a str,
        key: &'a str,
        phase: SqlPhase,
        json: String,
    },
    ClearField {
        item_id: &'a str,
        date: Option<Date>,
        plugin: &'a str,
        key: &'a str,
        phase: SqlPhase,
    },
    SetSetting {
        plugin: &'a str,
        key: &'a str,
        json: String,
    },
    ClearSetting {
        plugin: &'a str,
        key: &'a str,
    },
    PutEntry {
        plugin: &'a str,
        collection: &'a str,
        rules: &'a CollectionRules,
        key: String,
        fields: &'a [Field],
        json: String,
    },
    DeleteEntry {
        collection: &'a str,
        key: &'a str,
    },
    CreateItem(NewPlanItem<'a>),
    SetActual {
        item_id: &'a str,
        date: Date,
        span: Span,
    },
}

impl Store {
    /// Applies `edits` in order as one transaction and one undo step called
    /// `label`; see the module docs. A batch that changed nothing leaves no
    /// step.
    ///
    /// # Errors
    ///
    /// An [`EditFailure`] naming the edit and carrying what the matching
    /// single operation reports (for instance [`StoreError::ItemNotFound`],
    /// [`StoreError::NotUnique`], [`StoreError::CollectionFull`],
    /// [`StoreError::EntryNotFound`], [`StoreError::InvalidActual`]), or, with
    /// no edit named, the database error that stopped the transaction from
    /// opening or committing. Nothing is written then.
    pub fn apply_edits(
        &mut self,
        label: &str,
        edits: &[StoreEdit],
    ) -> Result<EditsApplied, EditFailure> {
        let steps = prepare_all(edits)?;
        let tx = self
            .begin_step(label)
            .map_err(EditFailure::of_transaction)?;
        let applied = write_all(&tx, &steps)?;
        tx.commit().map_err(EditFailure::of_transaction)?;
        Ok(applied)
    }

    /// [`apply_edits`](Store::apply_edits) without an undo step: one IMMEDIATE
    /// transaction, the same checks and the same all-or-nothing failure, but
    /// nothing of it can be undone. It is an **undo barrier** (D67): a
    /// non-empty batch drops the undo history recorded so far in the same
    /// transaction, since older steps could write back the shape the batch
    /// migrated away from. An empty batch, and one that fails, leave the
    /// history alone. For migrations at registration (D56).
    ///
    /// # Errors
    ///
    /// As [`apply_edits`](Store::apply_edits).
    pub fn apply_edits_unlogged(
        &mut self,
        edits: &[StoreEdit],
    ) -> Result<EditsApplied, EditFailure> {
        let steps = prepare_all(edits)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(EditFailure::of_transaction)?;
        let applied = write_all(&tx, &steps)?;
        if !steps.is_empty() {
            cut_history(&tx).map_err(EditFailure::of_transaction)?;
        }
        tx.commit().map_err(EditFailure::of_transaction)?;
        Ok(applied)
    }
}

/// Checks and encodes every edit before anything is written.
fn prepare_all(edits: &[StoreEdit]) -> Result<Vec<Step<'_>>, EditFailure> {
    edits
        .iter()
        .enumerate()
        .map(|(n, edit)| prepare(edit).map_err(EditFailure::at(n)))
        .collect()
}

/// Writes every step in order inside the open transaction `conn`.
fn write_all(conn: &Connection, steps: &[Step<'_>]) -> Result<EditsApplied, EditFailure> {
    let mut applied = EditsApplied::default();
    for (n, step) in steps.iter().enumerate() {
        write_step(conn, step, &mut applied).map_err(EditFailure::at(n))?;
    }
    Ok(applied)
}

/// Writes one prepared step inside the open transaction; the id of a created
/// item is added to `applied`.
fn write_step(
    tx: &Connection,
    step: &Step<'_>,
    applied: &mut EditsApplied,
) -> Result<(), StoreError> {
    match step {
        Step::SetField {
            item_id,
            date,
            plugin,
            key,
            phase,
            json,
        } => set_field_in(tx, item_id, *date, plugin, key, *phase, json),
        Step::ClearField {
            item_id,
            date,
            plugin,
            key,
            phase,
        } => clear_field_in(tx, item_id, *date, plugin, key, *phase).map(|_| ()),
        Step::SetSetting { plugin, key, json } => upsert_setting(tx, plugin, key, json),
        Step::ClearSetting { plugin, key } => delete_setting(tx, plugin, key).map(|_| ()),
        Step::PutEntry {
            plugin,
            collection,
            rules,
            key,
            fields,
            json,
        } => put_entry_in(tx, plugin, collection, rules, key, fields, json).map(|_| ()),
        Step::DeleteEntry { collection, key } => {
            if delete_entry_in(tx, collection, key)? {
                Ok(())
            } else {
                Err(StoreError::EntryNotFound {
                    collection: (*collection).to_owned(),
                    key: (*key).to_owned(),
                })
            }
        }
        Step::CreateItem(new) => new.insert(tx).map(|id| applied.created.push(id)),
        Step::SetActual {
            item_id,
            date,
            span,
        } => set_actual_in(tx, item_id, *date, *span),
    }
}

/// Checks and encodes one edit, as the single operation does before opening
/// its step.
fn prepare(edit: &StoreEdit) -> Result<Step<'_>, StoreError> {
    Ok(match edit {
        StoreEdit::SetField {
            item_id,
            date,
            plugin,
            key,
            phase,
            value,
        } => {
            check_write(plugin, key, value)?;
            Step::SetField {
                item_id,
                date: *date,
                plugin,
                key,
                phase: SqlPhase::new(*phase)?,
                json: encode(value)?,
            }
        }
        StoreEdit::ClearField {
            item_id,
            date,
            plugin,
            key,
            phase,
        } => Step::ClearField {
            item_id,
            date: *date,
            plugin,
            key,
            phase: SqlPhase::new(*phase)?,
        },
        StoreEdit::SetSetting { plugin, key, value } => {
            check_write(plugin, key, value)?;
            Step::SetSetting {
                plugin,
                key,
                json: encode(value)?,
            }
        }
        StoreEdit::ClearSetting { plugin, key } => Step::ClearSetting { plugin, key },
        StoreEdit::PutEntry {
            plugin,
            collection,
            rules,
            key,
            fields,
        } => {
            let json = check_entry(plugin, collection, key.as_deref(), fields)?;
            Step::PutEntry {
                plugin,
                collection,
                rules,
                key: key.clone().unwrap_or_else(new_id),
                fields,
                json,
            }
        }
        StoreEdit::DeleteEntry { collection, key } => Step::DeleteEntry { collection, key },
        StoreEdit::CreateItem { item, plugin, plan } => {
            Step::CreateItem(NewPlanItem::checked(item, plugin, plan, None)?)
        }
        StoreEdit::SetActual {
            item_id,
            date,
            span,
        } => {
            check_actual(*span)?;
            Step::SetActual {
                item_id,
                date: *date,
                span: *span,
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_of_the_transaction_names_no_edit() {
        let mut store = Store::open_in_memory().unwrap();
        // A transaction already open on the connection: the step cannot begin.
        store.conn.execute_batch("BEGIN").unwrap();
        let edit = StoreEdit::ClearSetting {
            plugin: "sample".into(),
            key: "k".into(),
        };
        let failure = store.apply_edits("Go", &[edit]).unwrap_err();
        assert_eq!(failure.index, None);
        assert!(
            matches!(failure.error, StoreError::Sqlite(_)),
            "{failure:?}"
        );
        assert!(!failure.to_string().starts_with("edit "), "{failure}");
    }

    #[test]
    fn a_failure_of_an_edit_is_named_from_one() {
        let failure = EditFailure::at(2)(StoreError::ItemNotFound("x".into()));
        assert_eq!(failure.to_string(), format!("edit 3: {}", failure.error));
    }
}
