//! The checking and planning of the edits a command returns, shared by
//! `run_command` and the registration-time `upgrade` command (D55, D56).
//!
//! [`plan_edits`] checks every edit like the matching app write, against the
//! store and the earlier edits of the same command: `ref`s must name entries
//! that exist, the plugin's `validate` hook is asked about every value, a
//! created item gets the checks of an accepted proposal and D52's night
//! filing. It needs no token and no preview cache; the caller says how the
//! planned [`StoreEdit`]s are applied ([`apply_edits`] as one undo step, or
//! [`apply_edits_unlogged`] for a migration) and then reports what they
//! touched ([`Planned::report`]).

use std::collections::{BTreeSet, HashSet};

use diurna_core::placement::file_night;
use diurna_core::Date;
use diurna_host::item_id::{self, ItemRef};
use diurna_host::{
    check_refs_with, find_field, validate_field_clear, validate_field_write,
    validate_setting_clear, validate_setting_write, Change, CollectionOwner, FieldWriteError,
    RefScope, ValidatedWrite,
};
use diurna_sdk::{
    ActualEdit, CollectionDef, Edit, EntryDelete, EntryPut, Field, FieldClear, FieldEdit,
    FieldKind, FieldValue, Info, Invocation, Item, Owner, Phase, Prepared, Proposal,
};
use diurna_store::{CollectionRules, EditFailure, NewItem, Store, StoreEdit, StoreError};

use super::clock::Clock;
use super::collections::{entry_error, registered};
use super::error::{ApiError, ErrorCode, ProblemDto};
use super::nights::is_night_type;
use super::plugins::{ask_validator, ask_validator_problems, stored_field};
use crate::plugin_host::PluginHost;

/// Applies the planned edits as one undo step called `label`. A refusal inside
/// the transaction is an API error naming the command's edit; a repeated
/// `unique` value marks the field like the collection editor does.
pub(super) fn apply_edits(
    store: &mut Store,
    host: &PluginHost,
    label: &str,
    planned: &Planned,
) -> Result<(), ApiError> {
    store
        .apply_edits(label, &planned.edits)
        .map(|_| ())
        .map_err(|failure| edit_error(host, planned, failure))
}

/// Applies the planned edits as one transaction with no undo step (a
/// migration, D56); errors as [`apply_edits`].
pub(super) fn apply_edits_unlogged(
    store: &mut Store,
    host: &PluginHost,
    planned: &Planned,
) -> Result<(), ApiError> {
    store
        .apply_edits_unlogged(&planned.edits)
        .map(|_| ())
        .map_err(|failure| edit_error(host, planned, failure))
}

/// The API error for a failed batch, naming the edit of the command that is
/// to blame.
fn edit_error(
    host: &PluginHost,
    planned: &Planned,
    EditFailure { index, error }: EditFailure,
) -> ApiError {
    let error = match error {
        StoreError::NotUnique { ref collection, .. } => match registered(host, collection) {
            Ok(owner) => entry_error(&owner.def, error),
            Err(_) => error.into(),
        },
        other => other.into(),
    };
    at_edit(index.map(|n| planned.prepared_index(n)), error)
}

/// The edits of a command as the store applies them, and what they touch.
#[derive(Default)]
pub(super) struct Planned {
    /// The store's edits, in order.
    pub(super) edits: Vec<StoreEdit>,
    /// For each of [`edits`](Planned::edits), the place (from 0) of the
    /// command's edit it came from. They differ where several edits of the
    /// command give one store edit (occurrences that inherit one series
    /// value), and errors must name the command's edit, not the store's.
    origin: Vec<usize>,
    /// Item types whose items changed or were created.
    types: BTreeSet<String>,
    /// Whether a setting changed.
    settings: bool,
    /// Collections whose entries changed.
    collections: BTreeSet<String>,
}

impl Planned {
    /// The place, from 0, in the command's edits of the store edit `n`.
    fn prepared_index(&self, n: usize) -> usize {
        self.origin.get(n).copied().unwrap_or(n)
    }

    /// Tells the host what the applied edits touched (item types, collections,
    /// settings of `plugin`), at `at_ms`.
    pub(super) fn report(self, store: &Store, host: &PluginHost, plugin: &str, at_ms: u64) {
        if !self.types.is_empty() {
            host.on_change(&Change::item(self.types), at_ms);
        }
        for collection in self.collections {
            host.on_change(&Change::collection(collection), at_ms);
        }
        if self.settings {
            host.on_change(&Change::settings(plugin), at_ms);
            super::refresh_preset_names(store, host);
        }
    }
}

/// Prefixes an error with the number of the edit it is about (`n` from 0), if
/// one is.
fn at_edit(n: Option<usize>, mut error: ApiError) -> ApiError {
    if let Some(n) = n {
        error.message = format!("edit {}: {}", n + 1, error.message);
    }
    error
}

/// The entries earlier edits of one command put or deleted, which `ref`s of
/// later edits are judged against.
#[derive(Default)]
struct Pending {
    /// `(collection, key)` of the entries put and not deleted since.
    put: HashSet<(String, String)>,
    /// `(collection, key)` of the entries deleted and not put since.
    deleted: HashSet<(String, String)>,
}

impl Pending {
    /// Notes that an edit puts the entry `key` of `collection`.
    fn put(&mut self, collection: &str, key: &str) {
        let at = (collection.to_owned(), key.to_owned());
        self.deleted.remove(&at);
        self.put.insert(at);
    }

    /// Notes that an edit deletes the entry `key` of `collection`.
    fn delete(&mut self, collection: &str, key: &str) {
        let at = (collection.to_owned(), key.to_owned());
        self.put.remove(&at);
        self.deleted.insert(at);
    }
}

/// An item an edit is about.
struct Target {
    /// The stored id.
    id: String,
    /// The day of the occurrence of a series.
    day: Option<Date>,
    /// The date of the item (of the occurrence).
    item_date: Date,
    /// The id of the item's type.
    type_id: String,
}

/// The item `context_id` of the invocation, as the store addresses it. The
/// runtime has checked that it is there and is no proposal; this only looks it
/// up again.
fn target_of(inv: &Invocation, context_id: &str) -> Result<Target, ApiError> {
    let item: &Item = inv
        .item
        .iter()
        .chain(&inv.ctx.items)
        .find(|i| i.id == context_id)
        .ok_or_else(|| {
            ApiError::invalid(format!("the item `{context_id}` is not in the context"))
        })?;
    let (id, day) = match item_id::parse(context_id) {
        ItemRef::Item { id } => (id, None),
        ItemRef::Occurrence { item_id, date } => (item_id, Some(date)),
        ItemRef::Proposal { .. } => {
            return Err(ApiError::invalid("a proposal is not an item".to_owned()))
        }
    };
    Ok(Target {
        id,
        day,
        item_date: item.date,
        type_id: item.type_id.clone(),
    })
}

/// Checks the `ref`s of values against the store and the earlier edits of the
/// command.
struct Refs<'a> {
    store: &'a Store,
    host: &'a PluginHost,
    pending: &'a Pending,
}

impl Refs<'_> {
    /// Checks the `ref`s of `value`, bound for a field of kind `kind`.
    /// `previous` is what it replaces (D54).
    fn check(
        &self,
        kind: &FieldKind,
        value: &FieldValue,
        previous: Option<&FieldValue>,
    ) -> Result<(), FieldWriteError> {
        let exists = |collection: &str, entry: &str| {
            let at = (collection.to_owned(), entry.to_owned());
            if self.pending.deleted.contains(&at) {
                return Ok(false);
            }
            if self.pending.put.contains(&at) {
                return Ok(true);
            }
            self.store
                .collection_entry_exists(collection, entry)
                .map_err(|e| e.to_string())
        };
        check_refs_with(
            kind,
            value,
            previous,
            RefScope::Registered(self.host.registry()),
            &exists,
        )
    }

    /// Checks the `ref`s of `value` for the field `key` of the plugin `info`:
    /// of the item type `type_id`, or a setting if `None`.
    fn field(
        &self,
        info: &Info,
        type_id: Option<&str>,
        key: &str,
        value: &FieldValue,
        previous: Option<&FieldValue>,
    ) -> Result<(), ApiError> {
        match find_field(info, type_id, key) {
            Some((def, _)) => Ok(self.check(&def.kind, value, previous)?),
            None => Ok(()),
        }
    }

    /// Checks the `ref`s of an entry field of the collection `def`; a problem
    /// names the field.
    fn entry_field(
        &self,
        def: &CollectionDef,
        key: &str,
        value: &FieldValue,
        previous: Option<&FieldValue>,
    ) -> Result<(), ApiError> {
        let Some(declared) = def.fields.iter().find(|d| d.key == key) else {
            return Ok(());
        };
        self.check(&declared.kind, value, previous).map_err(|e| {
            let message = e.to_string();
            ApiError::invalid_with_problems(
                message.clone(),
                vec![ProblemDto {
                    row: None,
                    column: None,
                    field: Some(key.to_owned()),
                    message,
                }],
            )
        })
    }
}

/// Checks every edit against the store and turns them into the store's edits;
/// an error names the edit it is about.
///
/// `upgrade` is true for the plugin's `upgrade` command (D56): it may only put
/// entries and write fields and settings (creating an item, logging an actual
/// and deleting an entry are refused), and a field edit on an occurrence of a
/// series whose value that day only inherits from the series is written to
/// the series itself (once per series), not as an override of the day.
pub(super) fn plan_edits(
    store: &Store,
    host: &PluginHost,
    clock: &dyn Clock,
    plugin: &str,
    inv: &Invocation,
    prepared: &Prepared,
    upgrade: bool,
) -> Result<Planned, ApiError> {
    let mut planner = Planner {
        store,
        host,
        clock,
        plugin,
        inv,
        upgrade,
        info: host.registry().info(plugin)?,
        planned: Planned::default(),
        pending: Pending::default(),
    };
    for (n, edit) in prepared.edits.iter().enumerate() {
        let before = planner.planned.edits.len();
        planner.edit(edit).map_err(|e| at_edit(Some(n), e))?;
        // An edit may add no store edit (it repeats an earlier one).
        if planner.planned.edits.len() > before {
            planner.planned.origin.push(n);
        }
    }
    Ok(planner.planned)
}

/// The state of [`plan_edits`]: what it checks against and what it has planned
/// so far. One method per kind of edit, each checking like the matching app
/// write.
struct Planner<'a> {
    store: &'a Store,
    host: &'a PluginHost,
    clock: &'a dyn Clock,
    plugin: &'a str,
    inv: &'a Invocation,
    /// Planning the `upgrade` command, see [`plan_edits`].
    upgrade: bool,
    info: Info,
    planned: Planned,
    pending: Pending,
}

impl Planner<'_> {
    /// Checks one edit and plans it.
    fn edit(&mut self, edit: &Edit) -> Result<(), ApiError> {
        if self.upgrade {
            let refused = match edit {
                Edit::CreateItem(_) => Some("create items"),
                Edit::LogActual(_) => Some("log actual times"),
                Edit::DeleteEntry(_) => Some("delete entries"),
                _ => None,
            };
            if let Some(what) = refused {
                return Err(ApiError::invalid(format!(
                    "the upgrade command can't {what}: it may only put entries and write fields and settings"
                )));
            }
        }
        match edit {
            Edit::SetField(set) => self.set_field(set),
            Edit::ClearField(clear) => self.clear_field(clear),
            Edit::SetSetting(field) => self.set_setting(field),
            Edit::ClearSetting(key) => self.clear_setting(key),
            Edit::PutEntry(put) => self.put_entry(put),
            Edit::DeleteEntry(delete) => self.delete_entry(delete),
            Edit::CreateItem(proposal) => self.create_item(proposal),
            Edit::LogActual(log) => self.log_actual(log),
        }
    }

    /// The `ref` checker over the entries earlier edits left.
    fn refs(&self) -> Refs<'_> {
        Refs {
            store: self.store,
            host: self.host,
            pending: &self.pending,
        }
    }

    /// Checks the `ref`s of a value, then asks the plugin's `validate` hook
    /// about it (`owner` is what the value belongs to). `type_id` is the item
    /// type of a field, `None` for a setting.
    fn check_value(
        &self,
        owner: &Owner,
        type_id: Option<&str>,
        field: (&str, &FieldValue),
        previous: Option<&FieldValue>,
    ) -> Result<(), ApiError> {
        let (key, value) = field;
        self.refs()
            .field(&self.info, type_id, key, value, previous)?;
        ask_validator(self.host, self.clock, self.plugin, owner, key, value)
    }

    /// The day whose slot a field write goes to: the occurrence's day, or
    /// `None` for the series-level value.
    ///
    /// For the `upgrade` command (D56) a value that the occurrence only
    /// inherits from its series is written to the series: an override per
    /// occurrence would leave the occurrences beyond the context's window in
    /// the old form.
    fn slot_day(
        &self,
        t: &Target,
        recurring: bool,
        write: &ValidatedWrite<'_>,
    ) -> Result<Option<Date>, ApiError> {
        let Some(at) = t.day.filter(|_| self.upgrade && recurring) else {
            return Ok(t.day);
        };
        let own = self
            .store
            .day_fields(&t.id, at)?
            .iter()
            .filter(|d| d.plugin == write.plugin)
            .flat_map(|d| match write.phase {
                Phase::Actual => &d.actual,
                _ => &d.plan,
            })
            .any(|f| f.key == write.key);
        Ok(own.then_some(at))
    }

    fn set_field(&mut self, set: &FieldEdit) -> Result<(), ApiError> {
        let t = target_of(self.inv, &set.item_id)?;
        let write = validate_field_write(
            &self.info,
            &t.type_id,
            &set.field.key,
            set.phase,
            &set.field.value,
        )?;
        let stored = self
            .store
            .get_item(&t.id)?
            .ok_or_else(|| ApiError::new(ErrorCode::NotFound, format!("no item `{}`", t.id)))?;
        let day = self.slot_day(&t, stored.recur.is_some(), &write)?;
        let previous = stored_field(
            self.store,
            &stored,
            day,
            write.plugin,
            write.key,
            write.phase,
        )?;
        self.check_value(
            &write.owner,
            Some(&t.type_id),
            (write.key, &write.value),
            previous.as_ref(),
        )?;
        self.planned.types.insert(t.type_id);
        let planned = StoreEdit::SetField {
            item_id: t.id,
            date: day,
            plugin: write.plugin.to_owned(),
            key: write.key.to_owned(),
            phase: write.phase,
            value: write.value.into_owned(),
        };
        // Several occurrences that inherit one series value give one edit.
        if !self.planned.edits.contains(&planned) {
            self.planned.edits.push(planned);
        }
        Ok(())
    }

    fn clear_field(&mut self, clear: &FieldClear) -> Result<(), ApiError> {
        let t = target_of(self.inv, &clear.item_id)?;
        let ok = validate_field_clear(&self.info, &t.type_id, &clear.key, clear.phase)?;
        self.planned.types.insert(t.type_id);
        self.planned.edits.push(StoreEdit::ClearField {
            item_id: t.id,
            date: t.day,
            plugin: ok.plugin.to_owned(),
            key: ok.key.to_owned(),
            phase: ok.phase,
        });
        Ok(())
    }

    fn set_setting(&mut self, field: &Field) -> Result<(), ApiError> {
        let write = validate_setting_write(&self.info, &field.key, &field.value)?;
        let previous = self
            .store
            .settings(self.plugin)?
            .into_iter()
            .find(|f| f.key == field.key)
            .map(|f| f.value);
        self.check_value(
            &Owner::Setting,
            None,
            (write.key, &write.value),
            previous.as_ref(),
        )?;
        self.planned.settings = true;
        self.planned.edits.push(StoreEdit::SetSetting {
            plugin: write.plugin.to_owned(),
            key: write.key.to_owned(),
            value: write.value.into_owned(),
        });
        Ok(())
    }

    fn clear_setting(&mut self, key: &str) -> Result<(), ApiError> {
        let ok = validate_setting_clear(&self.info, key)?;
        self.planned.settings = true;
        self.planned.edits.push(StoreEdit::ClearSetting {
            plugin: ok.plugin.to_owned(),
            key: ok.key.to_owned(),
        });
        Ok(())
    }

    fn put_entry(&mut self, put: &EntryPut) -> Result<(), ApiError> {
        let CollectionOwner { def, .. } = registered(self.host, &put.collection)?;
        let previous = put
            .key
            .as_deref()
            .map(|k| self.store.get_collection_entry(&put.collection, k))
            .transpose()?
            .flatten();
        for field in &put.fields {
            let before = previous
                .as_ref()
                .and_then(|e| e.fields.iter().find(|f| f.key == field.key))
                .map(|f| &f.value);
            self.refs()
                .entry_field(&def, &field.key, &field.value, before)?;
        }
        let problems = ask_validator_problems(
            self.host,
            self.clock,
            self.plugin,
            &Owner::Collection(def.id.clone()),
            &put.fields,
        )?;
        if let Some(first) = problems.first() {
            return Err(ApiError::invalid_with_problems(
                first.message.clone(),
                problems,
            ));
        }
        if let Some(key) = &put.key {
            self.pending.put(&put.collection, key);
        }
        self.planned.collections.insert(put.collection.clone());
        self.planned.edits.push(StoreEdit::PutEntry {
            plugin: self.plugin.to_owned(),
            collection: put.collection.clone(),
            rules: CollectionRules::new(def.unique.iter().cloned(), def.max_entries),
            key: put.key.clone(),
            fields: put.fields.clone(),
        });
        Ok(())
    }

    fn delete_entry(&mut self, delete: &EntryDelete) -> Result<(), ApiError> {
        registered(self.host, &delete.collection)?;
        self.pending.delete(&delete.collection, &delete.key);
        self.planned.collections.insert(delete.collection.clone());
        self.planned.edits.push(StoreEdit::DeleteEntry {
            collection: delete.collection.clone(),
            key: delete.key.clone(),
        });
        Ok(())
    }

    /// A new item gets the checks of an accepted proposal (each plan field as
    /// a field write) and D52's night filing. Its `ref`s are all new.
    fn create_item(&mut self, p: &Proposal) -> Result<(), ApiError> {
        for field in &p.plan {
            let write = validate_field_write(
                &self.info,
                &p.type_id,
                &field.key,
                Phase::Plan,
                &field.value,
            )?;
            self.check_value(
                &write.owner,
                Some(&p.type_id),
                (write.key, &write.value),
                None,
            )?;
        }
        let (day, start) = if is_night_type(self.host, &p.type_id) {
            file_night(p.date, p.planned.start)?
        } else {
            (p.date, p.planned.start)
        };
        self.planned.types.insert(p.type_id.clone());
        self.planned.edits.push(StoreEdit::CreateItem {
            item: NewItem {
                type_id: p.type_id.clone(),
                title: p.title.clone(),
                date: day,
                start_min: start,
                dur_min: p.planned.end.saturating_sub(p.planned.start),
                recur: None,
                until: None,
                source: (!p.key.is_empty()).then(|| p.key.clone()),
            },
            plugin: self.plugin.to_owned(),
            plan: p.plan.clone(),
        });
        Ok(())
    }

    fn log_actual(&mut self, log: &ActualEdit) -> Result<(), ApiError> {
        let t = target_of(self.inv, &log.item_id)?;
        self.planned.edits.push(StoreEdit::SetActual {
            item_id: t.id,
            date: t.day.unwrap_or(t.item_date),
            span: log.actual,
        });
        self.planned.types.insert(t.type_id);
        Ok(())
    }
}
