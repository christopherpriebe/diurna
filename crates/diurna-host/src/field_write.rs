//! Checks on values written to items and settings, against the manifest of
//! the plugin that owns them.
//!
//! The store keeps values without knowing manifests (and keeps values of
//! fields a plugin stopped declaring). The app therefore calls
//! [`validate_field_write`] or [`validate_setting_write`] with the owning
//! plugin's [`Info`] before it hands a value to the store. Reads need no
//! check.
//!
//! A field is found the way the plugin declared it: among the fields of the
//! item's own type if the plugin owns that type, and among the fields of the
//! plugin's extensions that apply to the type (listed in `applies_to`, or
//! `"*"`). [`Info::validate`] guarantees that a key is declared once per type
//! (D21), so the first match is the only one.
//!
//! A value that holds a `ref` is also checked for the entry it points at:
//! [`check_refs`] looks the key up in the collection the field names, and the
//! app calls it after [`validate_field_write`] or [`validate_setting_write`]
//! (a ref to an entry that is deleted later is kept, see D54).
//!
//! The value a validated write hands back is normalised to the declared form
//! (choices in declared order, row cells in column order).
//!
//! # Example
//!
//! The validated write is what the app passes on to the store, so the
//! namespace it stores under is always the plugin it validated against:
//!
//! ```
//! use diurna_host::validate_field_write;
//! use diurna_sdk::prelude::*;
//!
//! let info = Info::new("running", "Running", "0.1.0").item_type(
//!     ItemType::new("run", "Run", "#e8590c")
//!         .field("distance", Kind::number().range(0.0, 100.0), Phase::Plan),
//! );
//!
//! // `Store::set_field(item, date, plugin, key, phase, value)` in `diurna-store`.
//! let set_field = |plugin: &str, key: &str, phase: Phase, value: &FieldValue| {
//!     assert_eq!((plugin, key, phase), ("running", "distance", Phase::Plan));
//!     assert_eq!(value, &FieldValue::Number(8.0));
//! };
//!
//! let value = FieldValue::Number(8.0);
//! let write = validate_field_write(&info, "running/run", "distance", Phase::Plan, &value)?;
//! set_field(write.plugin, write.key, write.phase, &write.value);
//! # Ok::<(), diurna_host::FieldWriteError>(())
//! ```

use std::borrow::Cow;

use diurna_sdk::{
    CellKind, CellValue, CollectionDef, Field, FieldDef, FieldError, FieldKind, FieldValue, Info,
    Owner, Phase,
};
use thiserror::Error;

use crate::{CalendarSource, Registry};

/// What [`FieldWriteError::UnknownField`] reports as the item type of a
/// setting, which belongs to no item.
const SETTINGS: &str = "settings";

/// A field write that passed [`validate_field_write`]: exactly what to hand
/// to the store's `set_field`, so a value cannot be validated against one
/// plugin and stored under another. `plugin` is the validated manifest's id,
/// and it is the `plugin` argument `set_field` must get.
///
/// `value` is the value to store: the one given, in the form the field
/// declares ([`FieldDef::normalise`]: choices in declared order, row cells in
/// column order). `owner` says which declaration the field is, for the
/// plugin's own `validate` hook.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidatedWrite<'a> {
    /// The owning plugin's id (`info.id`).
    pub plugin: &'a str,
    /// The field key.
    pub key: &'a str,
    /// The phase written, [`Phase::Plan`] or [`Phase::Actual`].
    pub phase: Phase,
    /// The value to store, which fits the field.
    pub value: Cow<'a, FieldValue>,
    /// Whose field it is: the item type or the extension.
    pub owner: Owner,
}

/// A field clear that passed [`validate_field_clear`]: what to hand to the
/// store's `clear_field`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValidatedClear<'a> {
    /// The owning plugin's id (`info.id`).
    pub plugin: &'a str,
    /// The field key.
    pub key: &'a str,
    /// The phase cleared, [`Phase::Plan`] or [`Phase::Actual`].
    pub phase: Phase,
}

/// A setting write that passed [`validate_setting_write`]; the settings
/// counterpart of [`ValidatedWrite`]. `plugin` is the `plugin` argument the
/// store's `set_setting` must get.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidatedSetting<'a> {
    /// The owning plugin's id (`info.id`).
    pub plugin: &'a str,
    /// The setting key.
    pub key: &'a str,
    /// The value to store, which fits the setting, in its declared form (see
    /// [`ValidatedWrite`]).
    pub value: Cow<'a, FieldValue>,
}

/// A setting clear that passed [`validate_setting_clear`]: what to hand to the
/// store's `clear_setting`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValidatedSettingClear<'a> {
    /// The owning plugin's id (`info.id`).
    pub plugin: &'a str,
    /// The setting key.
    pub key: &'a str,
}

/// Why a value may not be written. Returned by [`validate_field_write`] and
/// [`validate_setting_write`].
#[derive(Debug, Clone, PartialEq, Error)]
pub enum FieldWriteError {
    /// The plugin declares no such field for this item type (or no such
    /// setting).
    #[error("plugin `{plugin}` declares no field `{key}` for `{type_id}`")]
    UnknownField {
        /// The plugin that owns the value.
        plugin: String,
        /// The field key.
        key: String,
        /// The item type, or `settings` for a setting.
        type_id: String,
    },
    /// The field is declared for the other phase.
    #[error("field `{key}` is set in the {declared:?} phase, not {written:?}")]
    PhaseMismatch {
        /// The field key.
        key: String,
        /// The phase the field is declared for (never [`Phase::Both`]).
        declared: Phase,
        /// The phase the write targets.
        written: Phase,
    },
    /// A value is stored in the plan or the actual phase, never in both.
    #[error("a value is written to the plan or the actual phase, not both")]
    BothPhases,
    /// The value does not fit the field's kind or bounds.
    #[error("invalid value for `{key}`: {source}")]
    Invalid {
        /// The field key.
        key: String,
        /// What is wrong with the value.
        #[source]
        source: FieldError,
    },
    /// A `ref` value names an entry its collection does not have.
    #[error("{}", describe_missing(.collection, .key, *.row, .column.as_deref()))]
    MissingEntry {
        /// The collection the ref points into.
        collection: String,
        /// The key that is not there.
        key: String,
        /// The row of a rows value the ref is in.
        row: Option<u32>,
        /// The column of the cell the ref is in.
        column: Option<String>,
    },
    /// A `ref` points into a collection no installed plugin declares (its
    /// plugin was uninstalled, or it never existed).
    #[error("{collection} is not available: its plugin is not installed")]
    CollectionUnavailable {
        /// The collection the ref points into.
        collection: String,
    },
    /// The entries could not be read to check a `ref`.
    #[error("could not check the reference: {0}")]
    Unreadable(String),
}

/// The words of [`FieldWriteError::MissingEntry`].
fn describe_missing(collection: &str, key: &str, row: Option<u32>, column: Option<&str>) -> String {
    let place = match (row, column) {
        (Some(row), Some(column)) => format!(" in row {}, {column}", row + 1),
        (Some(row), None) => format!(" in row {}", row + 1),
        _ => String::new(),
    };
    format!("{collection} has no entry `{key}`{place}")
}

/// The field `key` that `plugin_info` declares for `type_id` and that may hold
/// a value in `phase`.
fn declared_field<'a>(
    plugin_info: &'a Info,
    type_id: &str,
    key: &str,
    phase: Phase,
) -> Result<(&'a FieldDef, Owner), FieldWriteError> {
    if phase == Phase::Both {
        return Err(FieldWriteError::BothPhases);
    }
    let own_type = plugin_info.item_types.iter().filter(|t| t.id == type_id);
    let extensions = plugin_info
        .extensions
        .iter()
        .filter(|e| e.applies_to_type(type_id));
    let own = own_type.flat_map(|t| {
        t.fields
            .iter()
            .map(move |f| (f, Owner::ItemType(t.id.clone())))
    });
    let ext = extensions.flat_map(|e| {
        e.fields
            .iter()
            .map(move |f| (f, Owner::Extension(e.id.clone())))
    });
    let (def, owner) = own
        .chain(ext)
        .find(|(f, _)| f.key == key)
        .ok_or_else(|| unknown_field(plugin_info, key, type_id))?;
    if def.phase != Phase::Both && def.phase != phase {
        return Err(FieldWriteError::PhaseMismatch {
            key: key.to_string(),
            declared: def.phase,
            written: phase,
        });
    }
    Ok((def, owner))
}

/// The declaration of the field `key` of the plugin described by
/// `plugin_info`, and whose field it is: for an item field, those of the item
/// type `type_id` (the plugin's own type, or an extension that applies to it);
/// with `type_id` `None`, a setting. Phase is not looked at. For code that
/// walks what a plugin has stored (the field migration at registration).
pub fn find_field<'a>(
    plugin_info: &'a Info,
    type_id: Option<&str>,
    key: &str,
) -> Option<(&'a FieldDef, Owner)> {
    let Some(type_id) = type_id else {
        return plugin_info
            .settings
            .iter()
            .find(|s| s.key == key)
            .map(|s| (s, Owner::Setting));
    };
    // Plan is as good as any phase: a field of phase `both` or `plan` matches
    // it, and so a field of phase `actual` is found through the other arm.
    declared_field(plugin_info, type_id, key, Phase::Plan)
        .or_else(|_| declared_field(plugin_info, type_id, key, Phase::Actual))
        .ok()
}

/// Checks that `plugin_info`'s plugin may store `value` under `key` in `phase`
/// on an item of type `type_id`.
///
/// The field must be declared by the plugin for that type (see the module
/// docs), its declared phase must be [`Phase::Both`] or equal `phase`, and
/// [`FieldDef::check`] must accept the value. `phase` is where the value is
/// written and so must be [`Phase::Plan`] or [`Phase::Actual`].
///
/// # Errors
///
/// A [`FieldWriteError`] for the first problem found:
/// [`FieldWriteError::BothPhases`] if `phase` is [`Phase::Both`],
/// [`FieldWriteError::UnknownField`] if the plugin declares no such field for
/// the type, [`FieldWriteError::PhaseMismatch`] if it is declared for the
/// other phase, and [`FieldWriteError::Invalid`] if the value does not fit.
///
/// On success the [`ValidatedWrite`] carries the namespace to store under.
///
/// # Examples
///
/// ```
/// use diurna_host::{validate_field_write, FieldWriteError};
/// use diurna_sdk::prelude::*;
///
/// let info = Info::new("running", "Running", "0.1.0").item_type(
///     ItemType::new("run", "Run", "#e8590c")
///         .field("distance", Kind::number().range(0.0, 100.0), Phase::Plan),
/// );
/// let eight = FieldValue::Number(8.0);
///
/// let ok = validate_field_write(&info, "running/run", "distance", Phase::Plan, &eight)?;
/// assert_eq!((ok.plugin, ok.key), ("running", "distance"));
/// assert!(matches!(
///     validate_field_write(&info, "running/run", "distance", Phase::Actual, &eight),
///     Err(FieldWriteError::PhaseMismatch { .. })
/// ));
/// assert!(matches!(
///     validate_field_write(&info, "core/event", "distance", Phase::Plan, &eight),
///     Err(FieldWriteError::UnknownField { .. })
/// ));
/// # Ok::<(), FieldWriteError>(())
/// ```
pub fn validate_field_write<'a>(
    plugin_info: &'a Info,
    type_id: &str,
    key: &'a str,
    phase: Phase,
    value: &'a FieldValue,
) -> Result<ValidatedWrite<'a>, FieldWriteError> {
    let (def, owner) = declared_field(plugin_info, type_id, key, phase)?;
    check_value(def, value)?;
    Ok(ValidatedWrite {
        plugin: &plugin_info.id,
        key,
        phase,
        value: normalised(def, value),
        owner,
    })
}

/// Checks that `plugin_info`'s plugin may clear the value of `key` in `phase`
/// on an item of type `type_id`: the field must be declared for the type and
/// its declared phase must be [`Phase::Both`] or equal `phase`. There is no
/// value to check.
///
/// # Errors
///
/// [`FieldWriteError::BothPhases`], [`FieldWriteError::UnknownField`] or
/// [`FieldWriteError::PhaseMismatch`], as for [`validate_field_write`].
///
/// # Examples
///
/// ```
/// use diurna_host::{validate_field_clear, FieldWriteError};
/// use diurna_sdk::prelude::*;
///
/// let info = Info::new("running", "Running", "0.1.0").item_type(
///     ItemType::new("run", "Run", "#e8590c")
///         .field("distance", Kind::number(), Phase::Plan),
/// );
/// let ok = validate_field_clear(&info, "running/run", "distance", Phase::Plan)?;
/// assert_eq!((ok.plugin, ok.key), ("running", "distance"));
/// assert!(matches!(
///     validate_field_clear(&info, "running/run", "distance", Phase::Actual),
///     Err(FieldWriteError::PhaseMismatch { .. })
/// ));
/// # Ok::<(), FieldWriteError>(())
/// ```
pub fn validate_field_clear<'a>(
    plugin_info: &'a Info,
    type_id: &str,
    key: &'a str,
    phase: Phase,
) -> Result<ValidatedClear<'a>, FieldWriteError> {
    declared_field(plugin_info, type_id, key, phase)?;
    Ok(ValidatedClear {
        plugin: &plugin_info.id,
        key,
        phase,
    })
}

/// Checks that the plugin may store `value` as its setting `key`: the setting
/// must be declared in the manifest's `settings` and [`FieldDef::check`] must
/// accept the value. A setting's phase is irrelevant.
///
/// # Errors
///
/// [`FieldWriteError::UnknownField`] (with `type_id` `settings`) if the
/// manifest declares no such setting, or [`FieldWriteError::Invalid`] if the
/// value does not fit it.
///
/// On success the [`ValidatedSetting`] carries the namespace to store under.
///
/// # Examples
///
/// ```
/// use diurna_host::validate_setting_write;
/// use diurna_sdk::prelude::*;
///
/// let info = Info::new("running", "Running", "0.1.0")
///     .setting(FieldDef::setting("weekly_km", Kind::number().range(0.0, 300.0)));
/// let forty = FieldValue::Number(40.0);
/// let ok = validate_setting_write(&info, "weekly_km", &forty)?;
/// assert_eq!((ok.plugin, ok.key), ("running", "weekly_km"));
/// assert!(validate_setting_write(&info, "weekly_km", &FieldValue::Number(-1.0)).is_err());
/// assert!(validate_setting_write(&info, "other", &FieldValue::Number(1.0)).is_err());
/// # Ok::<(), diurna_host::FieldWriteError>(())
/// ```
pub fn validate_setting_write<'a>(
    plugin_info: &'a Info,
    key: &'a str,
    value: &'a FieldValue,
) -> Result<ValidatedSetting<'a>, FieldWriteError> {
    let def = plugin_info
        .settings
        .iter()
        .find(|s| s.key == key)
        .ok_or_else(|| unknown_field(plugin_info, key, SETTINGS))?;
    check_value(def, value)?;
    Ok(ValidatedSetting {
        plugin: &plugin_info.id,
        key,
        value: normalised(def, value),
    })
}

/// Checks that the plugin may clear its setting `key` (back to the default
/// its manifest declares, or to unset): the setting must be declared. There is
/// no value to check.
///
/// # Errors
///
/// [`FieldWriteError::UnknownField`] (with `type_id` `settings`) if the
/// manifest declares no such setting.
///
/// # Examples
///
/// ```
/// use diurna_host::validate_setting_clear;
/// use diurna_sdk::prelude::*;
///
/// let info = Info::new("running", "Running", "0.1.0")
///     .setting(FieldDef::setting("weekly_km", Kind::number()));
/// let ok = validate_setting_clear(&info, "weekly_km")?;
/// assert_eq!((ok.plugin, ok.key), ("running", "weekly_km"));
/// assert!(validate_setting_clear(&info, "other").is_err());
/// # Ok::<(), diurna_host::FieldWriteError>(())
/// ```
pub fn validate_setting_clear<'a>(
    plugin_info: &'a Info,
    key: &'a str,
) -> Result<ValidatedSettingClear<'a>, FieldWriteError> {
    if !plugin_info.settings.iter().any(|s| s.key == key) {
        return Err(unknown_field(plugin_info, key, SETTINGS));
    }
    Ok(ValidatedSettingClear {
        plugin: &plugin_info.id,
        key,
    })
}

/// `value` in the form `def` declares: borrowed if it already is, otherwise a
/// normalised copy.
fn normalised<'a>(def: &FieldDef, value: &'a FieldValue) -> Cow<'a, FieldValue> {
    let mut copy = value.clone();
    def.normalise(&mut copy);
    if copy == *value {
        Cow::Borrowed(value)
    } else {
        Cow::Owned(copy)
    }
}

/// The error for a key `plugin_info` declares nowhere for `type_id`.
fn unknown_field(plugin_info: &Info, key: &str, type_id: &str) -> FieldWriteError {
    FieldWriteError::UnknownField {
        plugin: plugin_info.id.clone(),
        key: key.to_string(),
        type_id: type_id.to_string(),
    }
}

/// Checks `value` against `def`, naming the field if it does not fit.
fn check_value(def: &FieldDef, value: &FieldValue) -> Result<(), FieldWriteError> {
    def.check(value).map_err(|source| FieldWriteError::Invalid {
        key: def.key.clone(),
        source,
    })
}

/// A problem with one field of a collection entry, from [`check_entry_fields`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryProblem {
    /// The field key the problem is about.
    pub field: String,
    /// What is wrong, as a sentence.
    pub message: String,
}

impl EntryProblem {
    /// A problem with `field`.
    fn new(field: &str, message: impl Into<String>) -> Self {
        EntryProblem {
            field: field.to_owned(),
            message: message.into(),
        }
    }
}

/// Checks the `fields` of an entry of the collection `def` against its
/// declaration and returns them in declared form (choices in declared order,
/// row cells in column order):
///
/// - each field is one the collection declares, given once, and
///   [`FieldDef::check`] accepts its value;
/// - the `title` field is there and, if text, not blank.
///
/// `ref`s are not looked at here ([`check_refs`] does that against the
/// store), nor `unique` or the entry limit (the store, in its transaction),
/// nor the plugin's own validator. This is the one place the user's collection
/// editor and a command's `put-entry` edit (D55) get the same answer.
///
/// # Errors
///
/// Every problem found, together, so a form can mark them all.
pub fn check_entry_fields(
    def: &CollectionDef,
    fields: Vec<Field>,
) -> Result<Vec<Field>, Vec<EntryProblem>> {
    let mut problems = Vec::new();
    let mut checked: Vec<Field> = Vec::new();
    for mut field in fields {
        let Some(declared) = def.fields.iter().find(|d| d.key == field.key) else {
            problems.push(EntryProblem::new(
                &field.key,
                format!("`{}` has no field `{}`.", def.id, field.key),
            ));
            continue;
        };
        if checked.iter().any(|f| f.key == field.key) {
            problems.push(EntryProblem::new(&field.key, "Given twice."));
            continue;
        }
        if let Err(e) = declared.check(&field.value) {
            problems.push(EntryProblem::new(&field.key, e.to_string()));
            continue;
        }
        declared.normalise(&mut field.value);
        checked.push(field);
    }
    let titled = checked
        .iter()
        .find(|f| f.key == def.title)
        .is_some_and(|f| !matches!(&f.value, FieldValue::Text(t) if t.trim().is_empty()));
    if !titled && !problems.iter().any(|p| p.field == def.title) {
        problems.push(EntryProblem::new(&def.title, "Required."));
    }
    if problems.is_empty() {
        Ok(checked)
    } else {
        Err(problems)
    }
}

/// Which collections [`check_refs`] looks into.
#[derive(Clone, Copy)]
pub enum RefScope<'a> {
    /// Every collection must be one an installed plugin declares (the
    /// registry knows it): entries kept in the store for a plugin that was
    /// uninstalled do not count.
    Registered(&'a Registry),
    /// Only the collections this plugin owns are checked; refs into any other
    /// collection pass (an upgrade of stored values, which checks what the
    /// plugin itself can vouch for).
    Own(&'a Info),
}

impl RefScope<'_> {
    /// Whether refs into `collection` are checked at all.
    ///
    /// # Errors
    ///
    /// [`FieldWriteError::CollectionUnavailable`] if the scope is
    /// [`RefScope::Registered`] and no installed plugin declares `collection`.
    fn covers(self, collection: &str) -> Result<bool, FieldWriteError> {
        match self {
            RefScope::Registered(registry) if registry.collection(collection).is_none() => {
                Err(FieldWriteError::CollectionUnavailable {
                    collection: collection.to_owned(),
                })
            }
            RefScope::Registered(_) => Ok(true),
            RefScope::Own(info) => Ok(info.collections.iter().any(|c| c.id == collection)),
        }
    }
}

/// Checks that the `ref`s in `value` name entries that exist: the field kind
/// `kind` says which collection each one points into (a `ref` field, or the
/// `ref` columns of a rows field), `scope` says which collections count and
/// `source` whether the entry is there. Values that hold no ref are not
/// looked at. The first missing entry is reported with its row and column.
///
/// `previous` is the value being replaced, if any. A ref that is already in
/// it (the same key in the same field, or in the same column of a rows value,
/// whatever the row) is left alone, so a reference whose entry was deleted
/// stays until the user changes that reference (D54): editing another cell, or
/// another field of an entry, still works.
///
/// This checks the entries, not whether the plugin may refer to the
/// collection: the registry refuses a manifest whose refs point somewhere the
/// plugin neither owns nor reads.
///
/// # Errors
///
/// [`FieldWriteError::MissingEntry`], [`FieldWriteError::CollectionUnavailable`]
/// or, if the entries could not be read, [`FieldWriteError::Unreadable`].
///
/// # Examples
///
/// ```
/// use diurna_host::{check_refs, RefScope};
/// use diurna_sdk::prelude::*;
/// use diurna_store::{CollectionRules, Store};
///
/// let mut store = Store::open_in_memory()?;
/// let rules = CollectionRules::new(Vec::<String>::new(), 100);
/// let fields = [Field::new("name", FieldValue::Text("Bloodbath".into()))];
/// let level = store.put_collection_entry("gd", "gd/levels", &rules, None, &fields)?;
///
/// let info = Info::new("gd", "GD", "0.1.0")
///     .collection(CollectionDef::new("levels", "Levels", "name").field("name", Kind::text()));
/// let kind = Kind::reference("gd/levels");
/// let scope = RefScope::Own(&info);
/// assert!(check_refs(&kind, &FieldValue::Ref(level.key), None, scope, &store).is_ok());
/// let gone = FieldValue::Ref("gone".into());
/// assert!(check_refs(&kind, &gone, None, scope, &store).is_err());
/// // A value that already held the missing key keeps it.
/// assert!(check_refs(&kind, &gone, Some(&gone), scope, &store).is_ok());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn check_refs(
    kind: &FieldKind,
    value: &FieldValue,
    previous: Option<&FieldValue>,
    scope: RefScope<'_>,
    source: &dyn CalendarSource,
) -> Result<(), FieldWriteError> {
    check_refs_with(kind, value, previous, scope, &|collection, key| {
        source
            .entry_exists(collection, key)
            .map_err(|e| e.to_string())
    })
}

/// [`check_refs`] with the lookup of an entry given as a function of the
/// collection id and the key, for a caller that knows of entries the source
/// does not have yet (the earlier edits of one command) or no longer has. An
/// `Err` from `exists` is the reason it could not tell.
///
/// # Errors
///
/// As [`check_refs`].
pub fn check_refs_with(
    kind: &FieldKind,
    value: &FieldValue,
    previous: Option<&FieldValue>,
    scope: RefScope<'_>,
    exists: &dyn Fn(&str, &str) -> Result<bool, String>,
) -> Result<(), FieldWriteError> {
    let held: Vec<RefUse<'_>> = previous.map_or_else(Vec::new, |old| refs_in(kind, old));
    for r in refs_in(kind, value) {
        let unchanged = held
            .iter()
            .any(|h| h.collection == r.collection && h.column == r.column && h.key == r.key);
        if unchanged || !scope.covers(r.collection)? {
            continue;
        }
        match exists(r.collection, r.key) {
            Ok(true) => {}
            Ok(false) => {
                return Err(FieldWriteError::MissingEntry {
                    collection: r.collection.to_owned(),
                    key: r.key.to_owned(),
                    row: r.row,
                    column: r.column.map(str::to_owned),
                })
            }
            Err(e) => return Err(FieldWriteError::Unreadable(e)),
        }
    }
    Ok(())
}

/// One reference found in a value: the entry `key` of `collection`, and where
/// in the value it sits.
pub(crate) struct RefUse<'a> {
    pub(crate) collection: &'a str,
    pub(crate) key: &'a str,
    pub(crate) row: Option<u32>,
    pub(crate) column: Option<&'a str>,
}

/// The references `value` holds, in order, as its field `kind` declares them:
/// a `ref` field's own, and the `ref` cells of a rows field.
pub(crate) fn refs_in<'a>(kind: &'a FieldKind, value: &'a FieldValue) -> Vec<RefUse<'a>> {
    match (kind, value) {
        (FieldKind::Ref(collection), FieldValue::Ref(key)) => vec![RefUse {
            collection,
            key,
            row: None,
            column: None,
        }],
        (FieldKind::Rows(spec), FieldValue::Rows(rows)) => {
            let mut found = Vec::new();
            for (index, row) in rows.iter().enumerate() {
                for column in &spec.columns {
                    if let (CellKind::Ref(collection), Some(CellValue::Ref(key))) =
                        (&column.kind, row.get(&column.key))
                    {
                        found.push(RefUse {
                            collection,
                            key,
                            row: Some(u32::try_from(index).unwrap_or(u32::MAX)),
                            column: Some(&column.key),
                        });
                    }
                }
            }
            found
        }
        _ => Vec::new(),
    }
}
