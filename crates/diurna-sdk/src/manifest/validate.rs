//! [`Info::validate`] and the [`ManifestError`] it reports.
//!
//! The builders in the parent module accept anything, so that writing a
//! manifest never fails halfway through a chain. All checking happens here, in
//! one pass the host runs when it loads a plugin.

use std::collections::HashSet;

use thiserror::Error;

use crate::commands::UPGRADE_COMMAND;

use super::{
    CellKind, ColumnDef, CommandTarget, DurationSpec, FieldDef, FieldKind, Hook, Info, NumberSpec,
    RowsSpec, ALL_TYPES, MAX_COLLECTION_ENTRIES, MAX_COLUMNS, MAX_HELP_BYTES, MAX_HISTORY_RANGES,
    MAX_ROWS,
};

/// Longest parse keyword, in bytes.
const MAX_KEYWORD_BYTES: usize = 32;

impl Info {
    /// Checks the manifest and returns the first problem found.
    ///
    /// The host runs this when it loads a plugin and refuses plugins that
    /// fail. The checks are:
    ///
    /// - the plugin id is a well-formed id, and the name and version are not
    ///   blank;
    /// - item type and extension ids are `<plugin>/<local>` in this plugin's
    ///   own namespace, and unique;
    /// - item type labels are not blank and colours are `#rgb` or `#rrggbb`;
    /// - field keys and labels are not blank, and keys are unique within their
    ///   owner (an item type, an extension, or the settings);
    /// - an extension's field keys also differ from the plugin's item type
    ///   field keys and from other extensions' field keys, because field
    ///   values are stored per item under (plugin, key) and each stored value
    ///   must belong to exactly one field definition. Item types may share
    ///   keys with each other;
    /// - choice and choices fields have distinct, non-blank options; number
    ///   fields have finite bounds with `min <= max` and a finite step above
    ///   zero; duration fields have `min <= max`;
    /// - rows fields have 1 to 16 columns with unique, non-blank keys and
    ///   scalar kinds only (the types make nesting impossible), `unique` names
    ///   existing columns, `max_rows` is at most 200, and a column's `default`
    ///   passes the column's check;
    /// - `help` and `placeholder` are at most 512 bytes;
    /// - a field `default` appears on settings only and passes
    ///   [`FieldDef::check`];
    /// - the history request has at most 8 ranges;
    /// - collections have ids in the plugin's namespace, a `title` and
    ///   `unique` keys that name their fields, and at most 10 000 entries;
    ///   `reads` are qualified ids; parse keywords are lower case ASCII letters and
    ///   digits (one word) of at most 32 bytes; commands have unique ids and
    ///   labels and keywords of the same kind;
    /// - the reserved command `upgrade` ([`UPGRADE_COMMAND`]) has the target
    ///   `none`;
    /// - the declared hooks are distinct and cover what the manifest uses:
    ///   extensions need `Timing`, commands need `Command`, parse keywords
    ///   need `Parse`;
    /// - `applies_to` entries are type ids (or `"*"` for all types), history
    ///   entries are type ids, and permissions are not blank. Type ids may
    ///   name other plugins' types.
    ///
    /// # Errors
    ///
    /// Returns the [`ManifestError`] for the first problem found, checking
    /// plugin metadata first, then item types, extensions, settings, the
    /// history request, permissions, collections (and `reads`), parse
    /// keywords and commands, and last the hooks.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let ok = Info::new("gym", "Gym", "0.1.0")
    ///     .item_type(ItemType::new("workout", "Workout", "#2f9e44"));
    /// assert!(ok.validate().is_ok());
    ///
    /// // A colour must be hex.
    /// let bad = Info::new("gym", "Gym", "0.1.0")
    ///     .item_type(ItemType::new("workout", "Workout", "green"));
    /// assert_eq!(
    ///     bad.validate(),
    ///     Err(ManifestError::InvalidColor {
    ///         type_id: "gym/workout".into(),
    ///         color: "green".into(),
    ///     })
    /// );
    /// ```
    pub fn validate(&self) -> Result<(), ManifestError> {
        check_ident("plugin id", &self.id)?;
        check_not_empty("plugin name", &self.name)?;
        check_not_empty("plugin version", &self.version)?;

        let type_field_keys = self.check_item_types()?;
        self.check_extensions(type_field_keys)?;
        check_fields("settings", &self.settings, true)?;

        self.check_history()?;
        for permission in &self.permissions {
            check_not_empty("permission", permission)?;
        }
        self.check_collections()?;
        self.check_commands()?;
        self.check_hooks()
    }

    /// Checks the history request: few ranges, each naming type ids or `"*"`.
    fn check_history(&self) -> Result<(), ManifestError> {
        if self.history.ranges.len() > MAX_HISTORY_RANGES {
            return Err(ManifestError::TooManyHistoryRanges {
                max: MAX_HISTORY_RANGES,
            });
        }
        for type_id in self.history.ranges.iter().flat_map(|r| &r.type_ids) {
            if type_id != ALL_TYPES {
                check_type_ref("history", type_id)?;
            }
        }
        Ok(())
    }

    /// Checks the plugin's collections and the collections it reads.
    fn check_collections(&self) -> Result<(), ManifestError> {
        let mut seen = HashSet::new();
        for collection in &self.collections {
            check_qualified("collection id", &self.id, &collection.id)?;
            check_unique(&mut seen, "collection", &collection.id)?;
            check_not_empty("collection label", &collection.label)?;
            check_fields(&collection.id, &collection.fields, false)?;
            let has_field = |key: &String| collection.fields.iter().any(|f| &f.key == key);
            let invalid = |reason: &'static str| ManifestError::InvalidCollection {
                id: collection.id.clone(),
                reason,
            };
            if !has_field(&collection.title) {
                return Err(invalid("title is not one of the fields"));
            }
            if !collection.unique.iter().all(has_field) {
                return Err(invalid("unique names a field that does not exist"));
            }
            if collection.max_entries == 0 || collection.max_entries > MAX_COLLECTION_ENTRIES {
                return Err(invalid("max_entries must be 1 to 10000"));
            }
        }
        for read in &self.reads {
            check_type_ref("reads", read)?;
        }
        Ok(())
    }

    /// Checks parse keywords and commands.
    fn check_commands(&self) -> Result<(), ManifestError> {
        for word in &self.parse_keywords {
            if !is_lower_word(word) || word.len() > MAX_KEYWORD_BYTES {
                return Err(ManifestError::InvalidKeyword(word.clone()));
            }
        }
        let mut seen = HashSet::new();
        for command in &self.commands {
            check_ident("command id", &command.id)?;
            check_unique(&mut seen, "command", &command.id)?;
            check_not_empty("command label", &command.label)?;
            if command.id == UPGRADE_COMMAND && command.target != CommandTarget::None {
                return Err(ManifestError::UpgradeCommandTarget);
            }
            if let Some(word) = command.keywords.iter().find(|w| !is_lower_word(w)) {
                return Err(ManifestError::InvalidKeyword(word.clone()));
            }
        }
        Ok(())
    }

    /// Checks that the hooks are distinct and cover the manifest's extensions,
    /// commands and parse keywords.
    fn check_hooks(&self) -> Result<(), ManifestError> {
        let mut seen = HashSet::new();
        for hook in &self.hooks {
            if !seen.insert(*hook) {
                return Err(ManifestError::DuplicateId {
                    what: "hook",
                    id: format!("{hook:?}"),
                });
            }
        }
        let needs = [
            (!self.extensions.is_empty(), Hook::Timing, "an extension"),
            (!self.commands.is_empty(), Hook::Command, "a command"),
            (
                !self.parse_keywords.is_empty(),
                Hook::Parse,
                "parse keywords",
            ),
        ];
        for (used, hook, because) in needs {
            if used && !self.hooks.contains(&hook) {
                return Err(ManifestError::MissingHook { hook, because });
            }
        }
        Ok(())
    }

    /// Checks every item type; returns the field keys they use, which the
    /// extensions must not repeat.
    fn check_item_types(&self) -> Result<HashSet<&str>, ManifestError> {
        let mut seen = HashSet::new();
        let mut field_keys = HashSet::new();
        for item_type in &self.item_types {
            check_qualified("item type id", &self.id, &item_type.id)?;
            check_unique(&mut seen, "item type", &item_type.id)?;
            check_not_empty("item type label", &item_type.label)?;
            if !is_hex_color(&item_type.color) {
                return Err(ManifestError::InvalidColor {
                    type_id: item_type.id.clone(),
                    color: item_type.color.clone(),
                });
            }
            check_fields(&item_type.id, &item_type.fields, false)?;
            field_keys.extend(item_type.fields.iter().map(|f| f.key.as_str()));
        }
        Ok(field_keys)
    }

    /// Checks every extension. `taken_keys` starts as the item types' field
    /// keys and grows with each extension's, so a repeat is caught wherever
    /// the two declarations sit in the manifest.
    ///
    /// D21: deliberately conservative; it can be relaxed later (e.g. for
    /// extensions that only target other plugins' types) without breaking
    /// shipped plugins.
    fn check_extensions<'a>(
        &'a self,
        mut taken_keys: HashSet<&'a str>,
    ) -> Result<(), ManifestError> {
        let mut seen = HashSet::new();
        for extension in &self.extensions {
            check_qualified("extension id", &self.id, &extension.id)?;
            check_unique(&mut seen, "extension", &extension.id)?;
            for target in &extension.applies_to {
                if target != ALL_TYPES {
                    check_type_ref("applies_to", target)?;
                }
            }
            check_fields(&extension.id, &extension.fields, false)?;
            for field in &extension.fields {
                if !taken_keys.insert(field.key.as_str()) {
                    return Err(ManifestError::DuplicateField {
                        owner: extension.id.clone(),
                        key: field.key.clone(),
                    });
                }
            }
        }
        Ok(())
    }
}

/// A problem [`Info::validate`] found in a manifest.
///
/// The `what`, `context` and `owner` strings name the offending part of the
/// manifest for the message shown to the plugin's author; match on the
/// variant, not on those strings.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ManifestError {
    /// A required string is empty (or, for names and labels, blank).
    #[error("{what} must not be empty")]
    Empty {
        /// What was empty.
        what: &'static str,
    },
    /// An id has characters other than ASCII letters, digits, `-` and `_`, or
    /// (for qualified ids) is not of the form `<plugin>/<local>`.
    #[error("invalid {what} {id:?}")]
    InvalidId {
        /// Which kind of id.
        what: &'static str,
        /// The offending value.
        id: String,
    },
    /// A qualified id starts with another plugin's id.
    #[error("{id:?} is not in the namespace of plugin {plugin:?}")]
    ForeignId {
        /// The offending id.
        id: String,
        /// The plugin that declared it.
        plugin: String,
    },
    /// Two item types, extensions, collections, commands or hooks share an id.
    #[error("duplicate {what} id {id:?}")]
    DuplicateId {
        /// `"item type"`, `"extension"`, `"collection"`, `"command"` or
        /// `"hook"`.
        what: &'static str,
        /// The repeated id.
        id: String,
    },
    /// Two fields of one owner share a key, or an extension field repeats a
    /// key of the plugin's item types or of another extension.
    #[error("duplicate field key {key:?} in {owner}")]
    DuplicateField {
        /// The item type or extension id, or `"settings"`.
        owner: String,
        /// The repeated key.
        key: String,
    },
    /// A colour is not `#rgb` or `#rrggbb`.
    #[error("invalid colour {color:?} for item type {type_id}")]
    InvalidColor {
        /// The item type.
        type_id: String,
        /// The offending value.
        color: String,
    },
    /// An `applies_to`, history or `reads` entry is not a type id.
    #[error("invalid type id {value:?} in {context}")]
    InvalidTypeRef {
        /// `"applies_to"`, `"history"` or `"reads"`.
        context: &'static str,
        /// The offending value.
        value: String,
    },
    /// A choice field has no options, an empty option, or a repeated one.
    #[error("choice field {key:?} in {owner} needs distinct, non-empty options")]
    InvalidChoice {
        /// The owner of the field.
        owner: String,
        /// The field key.
        key: String,
    },
    /// A number field has `min` above `max`, or a non-finite bound.
    #[error("number field {key:?} in {owner} has an invalid range")]
    InvalidRange {
        /// The owner of the field.
        owner: String,
        /// The field key.
        key: String,
    },
    /// A number field has a step that is not finite and above zero.
    #[error("number field {key:?} in {owner} has an invalid step")]
    InvalidStep {
        /// The owner of the field.
        owner: String,
        /// The field key.
        key: String,
    },
    /// A rows field has no or too many columns, repeated or blank column keys,
    /// a `unique` entry that is not a column, or a `max_rows` out of range.
    #[error("rows field {key:?} in {owner}: {reason}")]
    InvalidRows {
        /// The owner of the field.
        owner: String,
        /// The field key.
        key: String,
        /// What is wrong.
        reason: &'static str,
    },
    /// A `default` is on a field that is not a setting, or does not fit.
    #[error("default of {key:?} in {owner}: {reason}")]
    InvalidDefault {
        /// The owner of the field.
        owner: String,
        /// The field key.
        key: String,
        /// What is wrong.
        reason: String,
    },
    /// A help text or placeholder is longer than
    /// [`MAX_HELP_BYTES`](crate::MAX_HELP_BYTES).
    #[error("help or placeholder of {key:?} in {owner} is longer than {max} bytes")]
    HelpTooLong {
        /// The owner of the field.
        owner: String,
        /// The field key.
        key: String,
        /// The limit.
        max: usize,
    },
    /// The history request has more ranges than allowed.
    #[error("the history request has more than {max} ranges")]
    TooManyHistoryRanges {
        /// The limit.
        max: usize,
    },
    /// A collection is not well-formed.
    #[error("collection {id}: {reason}")]
    InvalidCollection {
        /// The collection id.
        id: String,
        /// What is wrong.
        reason: &'static str,
    },
    /// A parse keyword is not one word of lower case ASCII letters and digits,
    /// or is too long, or a command keyword is not such a word.
    #[error("invalid keyword {0:?}")]
    InvalidKeyword(String),
    /// The reserved `upgrade` command acts on an item or a day; it must act on
    /// nothing in particular.
    #[error("the `upgrade` command must have the target `none`")]
    UpgradeCommandTarget,
    /// The manifest uses something that needs a hook it does not declare.
    #[error("{because} needs the {hook:?} hook, which the manifest does not declare")]
    MissingHook {
        /// The hook that is missing.
        hook: Hook,
        /// What needs it.
        because: &'static str,
    },
}

/// Whether `word` is non-empty and made of lower case ASCII letters and digits
/// only, as keywords must be (the host compares them with the words of the text
/// the user types).
fn is_lower_word(word: &str) -> bool {
    !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

/// Fails with [`ManifestError::Empty`] if `value` is empty or only blanks.
fn check_not_empty(what: &'static str, value: &str) -> Result<(), ManifestError> {
    if value.trim().is_empty() {
        Err(ManifestError::Empty { what })
    } else {
        Ok(())
    }
}

/// Records `id` in `seen`, failing if it was already there.
fn check_unique<'a>(
    seen: &mut HashSet<&'a str>,
    what: &'static str,
    id: &'a str,
) -> Result<(), ManifestError> {
    if seen.insert(id) {
        Ok(())
    } else {
        Err(ManifestError::DuplicateId {
            what,
            id: id.to_owned(),
        })
    }
}

/// Whether `id` is non-empty ASCII letters, digits, `-` and `_`.
fn is_ident(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Checks `id` is a non-empty plugin-style id: ASCII letters, digits, `-`, `_`.
fn check_ident(what: &'static str, id: &str) -> Result<(), ManifestError> {
    if id.is_empty() {
        Err(ManifestError::Empty { what })
    } else if is_ident(id) {
        Ok(())
    } else {
        Err(ManifestError::InvalidId {
            what,
            id: id.to_owned(),
        })
    }
}

/// Checks `id` is `<plugin>/<local>` with a well-formed local part.
fn check_qualified(what: &'static str, plugin: &str, id: &str) -> Result<(), ManifestError> {
    let invalid = || ManifestError::InvalidId {
        what,
        id: id.to_owned(),
    };
    let (prefix, local) = id.split_once('/').ok_or_else(invalid)?;
    if prefix != plugin {
        return Err(ManifestError::ForeignId {
            id: id.to_owned(),
            plugin: plugin.to_owned(),
        });
    }
    if local.is_empty() {
        return Err(ManifestError::Empty { what });
    }
    if is_ident(local) {
        Ok(())
    } else {
        Err(invalid())
    }
}

/// Checks `value` is `<plugin>/<local>` for any plugin.
fn check_type_ref(context: &'static str, value: &str) -> Result<(), ManifestError> {
    let well_formed = value
        .split_once('/')
        .is_some_and(|(plugin, local)| is_ident(plugin) && is_ident(local));
    if well_formed {
        Ok(())
    } else {
        Err(ManifestError::InvalidTypeRef {
            context,
            value: value.to_owned(),
        })
    }
}

/// Whether `color` is `#rgb` or `#rrggbb`.
fn is_hex_color(color: &str) -> bool {
    color
        .strip_prefix('#')
        .is_some_and(|hex| matches!(hex.len(), 3 | 6) && hex.chars().all(|c| c.is_ascii_hexdigit()))
}

/// Checks the fields of one owner: keys and labels present, keys unique, and
/// each kind's own constraints. `allow_default` is true for settings.
fn check_fields(
    owner: &str,
    fields: &[FieldDef],
    allow_default: bool,
) -> Result<(), ManifestError> {
    let mut seen = HashSet::new();
    for field in fields {
        check_not_empty("field key", &field.key)?;
        if !seen.insert(field.key.as_str()) {
            return Err(ManifestError::DuplicateField {
                owner: owner.to_owned(),
                key: field.key.clone(),
            });
        }
        check_not_empty("field label", &field.label)?;
        check_help(owner, &field.key, &field.help, &field.placeholder)?;
        check_kind(owner, field)?;
        check_default(owner, field, allow_default)?;
    }
    Ok(())
}

/// Checks help text and placeholder (of a field or column) are at most
/// [`MAX_HELP_BYTES`] bytes.
fn check_help(
    owner: &str,
    key: &str,
    help: &Option<String>,
    placeholder: &Option<String>,
) -> Result<(), ManifestError> {
    let too_long = [help, placeholder]
        .into_iter()
        .flatten()
        .any(|text| text.len() > MAX_HELP_BYTES);
    if too_long {
        return Err(ManifestError::HelpTooLong {
            owner: owner.to_owned(),
            key: key.to_owned(),
            max: MAX_HELP_BYTES,
        });
    }
    Ok(())
}

/// Checks the field's `default`: allowed on settings only (`allow`), and it
/// must pass [`FieldDef::check`].
fn check_default(owner: &str, field: &FieldDef, allow: bool) -> Result<(), ManifestError> {
    let Some(default) = &field.default else {
        return Ok(());
    };
    let invalid = |reason: String| ManifestError::InvalidDefault {
        owner: owner.to_owned(),
        key: field.key.clone(),
        reason,
    };
    if !allow {
        return Err(invalid("only settings can have a default".into()));
    }
    field.check(default).map_err(|e| invalid(e.to_string()))
}

/// Checks the constraints of a field's own kind (options, number and duration
/// ranges, ref target, rows spec).
fn check_kind(owner: &str, field: &FieldDef) -> Result<(), ManifestError> {
    let key = &field.key;
    let range = || ManifestError::InvalidRange {
        owner: owner.to_owned(),
        key: key.clone(),
    };
    let choice = || ManifestError::InvalidChoice {
        owner: owner.to_owned(),
        key: key.clone(),
    };
    match &field.kind {
        FieldKind::Choice(options) | FieldKind::Choices(options) => {
            if !has_valid_options(options) {
                return Err(choice());
            }
        }
        FieldKind::Number(spec) => check_number_spec(owner, key, spec)?,
        FieldKind::Duration(spec) => {
            if !has_valid_range(spec) {
                return Err(range());
            }
        }
        FieldKind::Ref(collection) => {
            check_not_empty("ref collection", collection)?;
        }
        FieldKind::Rows(spec) => check_rows_spec(owner, key, spec)?,
        FieldKind::Text(_)
        | FieldKind::Flag
        | FieldKind::Day
        | FieldKind::Time
        | FieldKind::Segments => {}
    }
    Ok(())
}

/// Whether the options of a choice are non-empty, non-blank and distinct.
fn has_valid_options(options: &[String]) -> bool {
    let distinct: HashSet<&str> = options.iter().map(String::as_str).collect();
    !options.is_empty()
        && distinct.len() == options.len()
        && options.iter().all(|o| !o.trim().is_empty())
}

/// Checks a number spec's bounds are finite and ordered, and its step is
/// finite and above zero. A column's number uses this too, with the column
/// key as `key`.
fn check_number_spec(owner: &str, key: &str, spec: &NumberSpec) -> Result<(), ManifestError> {
    let finite = spec.min.is_none_or(f64::is_finite) && spec.max.is_none_or(f64::is_finite);
    let ordered = match (spec.min, spec.max) {
        (Some(min), Some(max)) => min <= max,
        _ => true,
    };
    if !finite || !ordered {
        return Err(ManifestError::InvalidRange {
            owner: owner.to_owned(),
            key: key.to_owned(),
        });
    }
    if spec
        .step
        .is_some_and(|step| !step.is_finite() || step <= 0.0)
    {
        return Err(ManifestError::InvalidStep {
            owner: owner.to_owned(),
            key: key.to_owned(),
        });
    }
    Ok(())
}

/// Whether a duration spec's `min` is at most its `max`.
fn has_valid_range(spec: &DurationSpec) -> bool {
    !matches!((spec.min, spec.max), (Some(min), Some(max)) if min > max)
}

/// Checks a rows spec: 1 to [`MAX_COLUMNS`] columns, a sane `max_rows`, each
/// column well-formed, and `unique` naming existing columns.
fn check_rows_spec(owner: &str, key: &str, spec: &RowsSpec) -> Result<(), ManifestError> {
    let invalid = |reason: &'static str| ManifestError::InvalidRows {
        owner: owner.to_owned(),
        key: key.to_owned(),
        reason,
    };
    if spec.columns.is_empty() || spec.columns.len() > MAX_COLUMNS {
        return Err(invalid("needs 1 to 16 columns"));
    }
    if spec
        .max_rows
        .is_some_and(|m| m == 0 || m as usize > MAX_ROWS)
    {
        return Err(invalid("max_rows must be 1 to 200"));
    }
    let mut seen = HashSet::new();
    for column in &spec.columns {
        check_not_empty("column key", &column.key)?;
        check_not_empty("column label", &column.label)?;
        if !seen.insert(column.key.as_str()) {
            return Err(invalid("two columns have the same key"));
        }
        check_help(owner, &column.key, &column.help, &column.placeholder)?;
        check_column_kind(owner, key, column)?;
    }
    if !spec.unique.iter().all(|u| seen.contains(u.as_str())) {
        return Err(invalid("unique names a column that does not exist"));
    }
    Ok(())
}

/// Checks one column of a rows spec: its kind's constraints, and that its
/// `default` fits it. `key` is the rows field's key, used in the errors.
fn check_column_kind(owner: &str, key: &str, column: &ColumnDef) -> Result<(), ManifestError> {
    let bad = |reason: &'static str| ManifestError::InvalidRows {
        owner: owner.to_owned(),
        key: key.to_owned(),
        reason,
    };
    match &column.kind {
        CellKind::Choice(options) | CellKind::Choices(options) => {
            if !has_valid_options(options) {
                return Err(bad("a column has invalid options"));
            }
        }
        CellKind::Number(spec) => {
            check_number_spec(owner, &column.key, spec)
                .map_err(|_| bad("a column has an invalid number range or step"))?;
        }
        CellKind::Duration(spec) => {
            if !has_valid_range(spec) {
                return Err(bad("a column has an invalid duration range"));
            }
        }
        CellKind::Ref(collection) => check_not_empty("ref collection", collection)?,
        CellKind::Text(_)
        | CellKind::Flag
        | CellKind::Day
        | CellKind::Time
        | CellKind::Segments => {}
    }
    if let Some(default) = &column.default {
        column
            .check(default)
            .map_err(|_| bad("a column default does not fit the column"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sdk_hex_colors() {
        for ok in ["#e8590c", "#E8590C", "#fff"] {
            assert!(is_hex_color(ok), "{ok}");
        }
        for bad in ["e8590c", "#e8590", "#ggg", "#", "", "red", "#e8590c00"] {
            assert!(!is_hex_color(bad), "{bad}");
        }
    }
}
