//! The manifest a plugin returns from `describe`: the WIT `manifest`
//! interface, plus the builders that make writing one pleasant.
//!
//! The module is private; everything in it is re-exported from the crate root
//! and the [`prelude`](crate::prelude). It is split in five:
//!
//! - this file holds the data types ([`Info`], [`ItemType`], [`ExtensionDef`],
//!   [`CollectionDef`], ...) and their builder methods, which accept anything
//!   and never fail;
//! - `kinds` holds the field kinds ([`FieldDef`], [`FieldKind`], [`CellKind`],
//!   ...);
//! - `check` holds [`FieldDef::check`] and [`FieldError`]: does a value fit a
//!   field?
//! - `limits` holds the `MAX_*` constants of the contract;
//! - `validate` holds [`Info::validate`] and [`ManifestError`], the one place
//!   a manifest is checked.
//!
//! # Ids
//!
//! A plugin id (`"running"`) is a short name of ASCII letters, digits, `-` and
//! `_`. Item types and extensions are identified by `<plugin>/<local>`, for
//! example `"running/run"`. In the builders you give the local part only:
//! [`Info::item_type`] and [`Info::extension`] prefix the plugin id when they
//! add the definition, so the type built by `ItemType::new("run", ..)` ends up
//! as `running/run` in `Info::new("running", ..)`. A definition that already
//! contains a `/` is kept as it is, and [`Info::validate`] rejects it if the
//! prefix is another plugin's.
//!
//! # Example
//!
//! ```
//! use diurna_sdk::prelude::*;
//!
//! let info = Info::new("climbing", "Climbing", "0.1.0")
//!     .item_type(
//!         ItemType::new("session", "Session", "#7048e8")
//!             .default_minutes(90)
//!             .field("grade", Kind::choice(["5", "6a", "6b", "7a"]), Phase::Both)
//!             .field("height", Kind::number().unit("m").range(0.0, 500.0), Phase::Actual),
//!     )
//!     .history(["climbing/session"], 28, 0);
//!
//! info.validate()?;
//! assert_eq!(info.item_types[0].id, "climbing/session");
//! assert_eq!(info.item_types[0].fields[0].label, "Grade");
//! # Ok::<(), diurna_sdk::ManifestError>(())
//! ```

use serde::{Deserialize, Serialize};

mod check;
mod kinds;
mod limits;
mod validate;

pub use check::FieldError;
pub use kinds::{
    CellKind, ColumnDef, DurationPrecision, DurationSpec, FieldDef, FieldKind, Kind, NumberSpec,
    RowsSpec, TextSpec,
};
pub use limits::{
    MAX_COLLECTION_ENTRIES, MAX_COLUMNS, MAX_DETAILS, MAX_EDITS, MAX_EDITS_BYTES, MAX_ENTRIES,
    MAX_FIELD_STRING_BYTES, MAX_HELP_BYTES, MAX_HISTORY_RANGES, MAX_READINGS, MAX_ROWS,
    MAX_SEGMENTS, MAX_SEGMENT_MINUTES, MAX_SNAPSHOT_ENTRIES, MAX_VALUE_BYTES,
};
pub use validate::ManifestError;

/// How an item type is drawn in the calendar. WIT: `manifest.layer`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    /// A normal block that takes up time. The default.
    #[default]
    Block,
    /// Shaded behind the blocks, like sleep.
    Background,
    /// A point or thin marker that does not occupy time.
    Marker,
}

/// The phase of an item a field belongs to. WIT: `manifest.phase`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Set when planning only.
    Plan,
    /// Set when logging what happened only.
    Actual,
    /// Set in both phases.
    Both,
}

/// The `applies_to` and `type_ids` entry that stands for every item type.
pub const ALL_TYPES: &str = "*";

/// A kind of item a plugin provides. WIT: `manifest.item-type`.
///
/// Until it is added to an [`Info`] with [`Info::item_type`], `id` holds the
/// local part only.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemType {
    /// Local id before [`Info::item_type`], the full `<plugin>/<local>` after.
    pub id: String,
    /// Name shown to the user.
    pub label: String,
    /// CSS hex colour, `#rgb` or `#rrggbb`.
    pub color: String,
    /// How the type is drawn.
    pub layer: Layer,
    /// Length of a new item of this type, in minutes.
    pub default_minutes: u32,
    /// The type's own fields.
    pub fields: Vec<FieldDef>,
}

impl ItemType {
    /// Starts an item type on the [`Layer::Block`] layer with a default length
    /// of 60 minutes. `local_id` is the part after the `<plugin>/`; `color` is
    /// a CSS hex colour (`#rgb` or `#rrggbb`).
    pub fn new(
        local_id: impl Into<String>,
        label: impl Into<String>,
        color: impl Into<String>,
    ) -> Self {
        ItemType {
            id: local_id.into(),
            label: label.into(),
            color: color.into(),
            layer: Layer::default(),
            default_minutes: 60,
            fields: Vec::new(),
        }
    }

    /// Sets the layer.
    #[must_use]
    pub fn layer(mut self, layer: Layer) -> Self {
        self.layer = layer;
        self
    }

    /// Sets the length of a new item, in minutes.
    #[must_use]
    pub fn default_minutes(mut self, minutes: u32) -> Self {
        self.default_minutes = minutes;
        self
    }

    /// Adds a field, labelled after its key (see [`FieldDef::new`]).
    #[must_use]
    pub fn field(self, key: impl Into<String>, kind: impl Into<FieldKind>, phase: Phase) -> Self {
        self.field_def(FieldDef::new(key, kind, phase))
    }

    /// Adds a fully specified field, e.g. one with its own label.
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let run = ItemType::new("run", "Run", "#e8590c")
    ///     .field_def(FieldDef::new("hr", Kind::number(), Phase::Actual).label("Heart rate"));
    /// assert_eq!(run.fields[0].label, "Heart rate");
    /// ```
    #[must_use]
    pub fn field_def(mut self, def: FieldDef) -> Self {
        self.fields.push(def);
        self
    }
}

/// Fields and attached time a plugin adds to other plugins' item types.
/// WIT: `manifest.extension-def`.
///
/// Like [`ItemType`], `id` is local until added to an [`Info`] with
/// [`Info::extension`]. The time an extension attaches to an item comes from
/// [`Plugin::timing`](crate::Plugin::timing).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExtensionDef {
    /// Local id before [`Info::extension`], the full `<plugin>/<local>` after.
    pub id: String,
    /// Type ids the extension applies to, or `"*"` for all.
    pub applies_to: Vec<String>,
    /// The fields it adds.
    pub fields: Vec<FieldDef>,
}

impl ExtensionDef {
    /// Whether the extension applies to items of `type_id`: it lists the type
    /// or [`ALL_TYPES`].
    pub fn applies_to_type(&self, type_id: &str) -> bool {
        self.applies_to_all() || self.applies_to.iter().any(|t| t == type_id)
    }

    /// Whether the extension lists [`ALL_TYPES`].
    pub fn applies_to_all(&self) -> bool {
        self.applies_to.iter().any(|t| t == ALL_TYPES)
    }

    /// Starts an extension that applies to nothing yet; call
    /// [`applies_to`](ExtensionDef::applies_to).
    pub fn new(local_id: impl Into<String>) -> Self {
        ExtensionDef {
            id: local_id.into(),
            applies_to: Vec::new(),
            fields: Vec::new(),
        }
    }

    /// Adds the full type ids (or `"*"` for every type) the extension applies
    /// to. Calls accumulate.
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let steps = ExtensionDef::new("steps").applies_to(["core/event", "running/run"]);
    /// assert_eq!(steps.applies_to.len(), 2);
    /// ```
    #[must_use]
    pub fn applies_to(mut self, type_ids: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        self.applies_to.extend(owned_strings(type_ids));
        self
    }

    /// Adds a field, labelled after its key.
    #[must_use]
    pub fn field(self, key: impl Into<String>, kind: impl Into<FieldKind>, phase: Phase) -> Self {
        self.field_def(FieldDef::new(key, kind, phase))
    }

    /// Adds a fully specified field.
    #[must_use]
    pub fn field_def(mut self, def: FieldDef) -> Self {
        self.fields.push(def);
        self
    }
}

// Declares `Hook` together with `ALL`, `name` and `interface` from one table,
// so a variant cannot exist without being listed in `ALL`, `name` or
// `interface`. The attributes and docs before `pub enum` go on the enum; each
// row is `Variant => ("name", "wit-interface")`, with its own docs.
macro_rules! hooks {
    (
        $(#[$enum_meta:meta])*
        pub enum Hook {
            $(
                $(#[$meta:meta])*
                $variant:ident => ($name:literal, $interface:literal)
            ),+ $(,)?
        }
    ) => {
        $(#[$enum_meta])*
        pub enum Hook {
            $(
                $(#[$meta])*
                $variant,
            )+
        }

        impl Hook {
            /// Every hook, in declaration order. `hook as usize` indexes it.
            pub const ALL: &'static [Hook] = &[$(Hook::$variant),+];

            /// The hook's name as the manifest, the plugin's log and `cargo xtask
            /// validate` spell it; the same as its serde name.
            pub const fn name(self) -> &'static str {
                match self {
                    $(Hook::$variant => $name,)+
                }
            }

            /// The name of the WIT interface that provides the hook.
            pub const fn interface(self) -> &'static str {
                match self {
                    $(Hook::$variant => $interface,)+
                }
            }
        }
    };
}

hooks! {
    /// A hook a plugin provides. WIT: `manifest.hook`.
    ///
    /// The host schedules, logs and tracks health by the same type. A plugin
    /// declares its hooks with [`Plugin::HOOKS`](crate::Plugin::HOOKS) and the
    /// SDK copies the list into [`Info::hooks`].
    /// [`testing::assert_hooks_match`](crate::testing::assert_hooks_match)
    /// checks that the list agrees with the methods the plugin overrides.
    ///
    /// Each hook needs the WIT interface of [`interface`](Hook::interface) to
    /// be exported: timing is `extension`, plan is `planner`, check is `rules`,
    /// summarize is `stats`, parse is `parser`, command is `commands`,
    /// validate is `validator` and upgrade is `migrate`. The serde name of a
    /// variant is [`name`](Hook::name).
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Hook {
        /// [`Plugin::timing`](crate::Plugin::timing): attached time.
        Timing => ("timing", "extension"),
        /// [`Plugin::plan`](crate::Plugin::plan): proposals.
        Plan => ("plan", "planner"),
        /// [`Plugin::check`](crate::Plugin::check): warnings.
        Check => ("check", "rules"),
        /// [`Plugin::summarize`](crate::Plugin::summarize): stats.
        Summarize => ("summarize", "stats"),
        /// [`Plugin::parse`](crate::Plugin::parse): quick-add readings.
        Parse => ("parse", "parser"),
        /// [`Plugin::prepare`](crate::Plugin::prepare): command edits.
        Command => ("command", "commands"),
        /// [`Plugin::validate`](crate::Plugin::validate): value problems.
        Validate => ("validate", "validator"),
        /// [`Plugin::upgrade`](crate::Plugin::upgrade): stored-value migration.
        Upgrade => ("upgrade", "migrate"),
    }
}

impl Hook {
    /// Timing, plan, check and summarize: the four original hooks. A shorthand
    /// for [`Plugin::HOOKS`](crate::Plugin::HOOKS) in the many plugins and test
    /// plugins that implement exactly these.
    pub const CLASSIC: &'static [Hook] = &[Hook::Timing, Hook::Plan, Hook::Check, Hook::Summarize];
}

/// Items of some types in a window around today. WIT: `manifest.history-range`.
///
/// `"*"` among the type ids means every type.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryRange {
    /// Full type ids to include, or `"*"`.
    pub type_ids: Vec<String>,
    /// How many days before today.
    pub days_back: u32,
    /// How many days after today.
    pub days_ahead: u32,
}

impl HistoryRange {
    /// Whether the range includes items of `type_id`: it lists the type or
    /// [`ALL_TYPES`].
    pub fn covers(&self, type_id: &str) -> bool {
        self.covers_all() || self.type_ids.iter().any(|t| t == type_id)
    }

    /// Whether the range lists [`ALL_TYPES`].
    pub fn covers_all(&self) -> bool {
        self.type_ids.iter().any(|t| t == ALL_TYPES)
    }

    /// Builds a range over the given type ids.
    pub fn new(
        type_ids: impl IntoIterator<Item = impl AsRef<str>>,
        days_back: u32,
        days_ahead: u32,
    ) -> Self {
        HistoryRange {
            type_ids: owned_strings(type_ids),
            days_back,
            days_ahead,
        }
    }
}

/// Which items the host passes to `plan` and `summarize`: the union of up to
/// [`MAX_HISTORY_RANGES`] ranges. WIT: `manifest.history-request`.
///
/// Set it with [`Info::history`] (one range, replacing everything) or
/// [`Info::history_range`] (appends).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryRequest {
    /// The ranges.
    pub ranges: Vec<HistoryRange>,
}

/// A collection a plugin owns. WIT: `manifest.collection-def`.
///
/// Like [`ItemType`], `id` is local until added to an [`Info`] with
/// [`Info::collection`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CollectionDef {
    /// Local id before [`Info::collection`], the full `<plugin>/<local>` after.
    pub id: String,
    /// Name shown to the user.
    pub label: String,
    /// The entry fields; their phase is ignored.
    pub fields: Vec<FieldDef>,
    /// Key of the field shown in pickers and `ref` cells.
    pub title: String,
    /// Field keys that identify an entry, e.g. a level id.
    pub unique: Vec<String>,
    /// Most entries; at most [`MAX_COLLECTION_ENTRIES`].
    pub max_entries: u32,
}

impl CollectionDef {
    /// Starts a collection whose entries are titled by the field `title`.
    /// `max_entries` starts at 1000.
    pub fn new(
        local_id: impl Into<String>,
        label: impl Into<String>,
        title: impl Into<String>,
    ) -> Self {
        CollectionDef {
            id: local_id.into(),
            label: label.into(),
            fields: Vec::new(),
            title: title.into(),
            unique: Vec::new(),
            max_entries: 1000,
        }
    }

    /// Adds a field, labelled after its key.
    #[must_use]
    pub fn field(self, key: impl Into<String>, kind: impl Into<FieldKind>) -> Self {
        self.field_def(FieldDef::setting(key, kind))
    }

    /// Adds a fully specified field.
    #[must_use]
    pub fn field_def(mut self, def: FieldDef) -> Self {
        self.fields.push(def);
        self
    }

    /// Requires the values of these fields to identify an entry. Calls
    /// accumulate.
    #[must_use]
    pub fn unique(mut self, keys: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        self.unique.extend(owned_strings(keys));
        self
    }

    /// Sets the entry limit.
    #[must_use]
    pub fn max_entries(mut self, max_entries: u32) -> Self {
        self.max_entries = max_entries;
        self
    }
}

/// What a command acts on. WIT: `manifest.command-target`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandTarget {
    /// Nothing in particular.
    None,
    /// The selected item.
    Item,
    /// The selected day.
    Day,
}

/// A command a plugin adds to the palette. WIT: `manifest.command-def`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandDef {
    /// The command's id, unique within the plugin.
    pub id: String,
    /// Name shown in the palette.
    pub label: String,
    /// Lower case words that find the command.
    pub keywords: Vec<String>,
    /// What it acts on.
    pub target: CommandTarget,
}

impl CommandDef {
    /// A command without keywords, acting on nothing in particular.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        CommandDef {
            id: id.into(),
            label: label.into(),
            keywords: Vec::new(),
            target: CommandTarget::None,
        }
    }

    /// Adds search keywords (lower case).
    #[must_use]
    pub fn keywords(mut self, words: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        self.keywords.extend(owned_strings(words));
        self
    }

    /// Sets what the command acts on.
    #[must_use]
    pub fn target(mut self, target: CommandTarget) -> Self {
        self.target = target;
        self
    }
}

/// A plugin's manifest, returned by [`Plugin::describe`](crate::Plugin::describe).
/// WIT: `manifest.info`.
///
/// Build one with [`Info::new`] and the chained methods, then check it with
/// [`Info::validate`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Info {
    /// Plugin id, e.g. `"running"`.
    pub id: String,
    /// Name shown to the user.
    pub name: String,
    /// The plugin's own version, usually `env!("CARGO_PKG_VERSION")`; not the
    /// contract version ([`CONTRACT_VERSION`](crate::CONTRACT_VERSION)).
    pub version: String,
    /// Item types the plugin provides, with full ids.
    pub item_types: Vec<ItemType>,
    /// Extensions the plugin provides, with full ids.
    pub extensions: Vec<ExtensionDef>,
    /// The plugin's settings.
    pub settings: Vec<FieldDef>,
    /// Which items `plan` and `summarize` get.
    pub history: HistoryRequest,
    /// Capabilities the plugin asks for, e.g. `"net:www.strava.com"`.
    pub permissions: Vec<String>,
    /// The hooks the plugin provides. Filled from
    /// [`Plugin::HOOKS`](crate::Plugin::HOOKS) by [`Plugin::manifest`](crate::Plugin::manifest).
    pub hooks: Vec<Hook>,
    /// Collections the plugin owns, with full ids.
    pub collections: Vec<CollectionDef>,
    /// Ids of other plugins' collections the plugin reads.
    pub reads: Vec<String>,
    /// Lower case words that make the host call `parse` for quick-add text.
    pub parse_keywords: Vec<String>,
    /// Commands the plugin adds to the palette.
    pub commands: Vec<CommandDef>,
}

impl Info {
    /// Starts a manifest with no types, extensions, settings, history,
    /// permissions or hooks. `id` must be ASCII letters, digits, `-` and `_`.
    pub fn new(id: impl Into<String>, name: impl Into<String>, version: impl Into<String>) -> Self {
        Info {
            id: id.into(),
            name: name.into(),
            version: version.into(),
            item_types: Vec::new(),
            extensions: Vec::new(),
            settings: Vec::new(),
            history: HistoryRequest::default(),
            permissions: Vec::new(),
            hooks: Vec::new(),
            collections: Vec::new(),
            reads: Vec::new(),
            parse_keywords: Vec::new(),
            commands: Vec::new(),
        }
    }

    /// Adds an item type, prefixing its id with this plugin's id
    /// (`"run"` becomes `"running/run"`). An id that already contains a `/`
    /// is kept as it is; [`Info::validate`] rejects it unless the prefix is
    /// this plugin's own id.
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let info = Info::new("gym", "Gym", "0.1.0")
    ///     .item_type(ItemType::new("workout", "Workout", "#2f9e44"));
    /// assert_eq!(info.item_types[0].id, "gym/workout");
    /// ```
    #[must_use]
    pub fn item_type(mut self, mut item_type: ItemType) -> Self {
        item_type.id = qualify(&self.id, &item_type.id);
        self.item_types.push(item_type);
        self
    }

    /// Adds an extension, prefixing its id with this plugin's id in the same
    /// way as [`Info::item_type`].
    #[must_use]
    pub fn extension(mut self, mut extension: ExtensionDef) -> Self {
        extension.id = qualify(&self.id, &extension.id);
        self.extensions.push(extension);
        self
    }

    /// Adds a collection, prefixing its id with this plugin's id in the same
    /// way as [`Info::item_type`].
    #[must_use]
    pub fn collection(mut self, mut collection: CollectionDef) -> Self {
        collection.id = qualify(&self.id, &collection.id);
        self.collections.push(collection);
        self
    }

    /// Adds a setting; see [`FieldDef::setting`]. The values reach the plugin
    /// as [`Context::settings`](crate::Context::settings).
    #[must_use]
    pub fn setting(mut self, def: FieldDef) -> Self {
        self.settings.push(def);
        self
    }

    /// Sets which items `plan` and `summarize` get: the given full type ids
    /// (or `"*"`), from `days_back` days before today to `days_ahead` days
    /// after it. Replaces any earlier request; use
    /// [`history_range`](Info::history_range) to add more ranges.
    #[must_use]
    pub fn history(
        mut self,
        type_ids: impl IntoIterator<Item = impl AsRef<str>>,
        days_back: u32,
        days_ahead: u32,
    ) -> Self {
        self.history = HistoryRequest {
            ranges: vec![HistoryRange::new(type_ids, days_back, days_ahead)],
        };
        self
    }

    /// Adds one more range to the history request.
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let info = Info::new("gym", "Gym", "0.1.0")
    ///     .history(["gym/workout"], 28, 0)
    ///     .history_range(["core-sleep/night"], 7, 0);
    /// assert_eq!(info.history.ranges.len(), 2);
    /// ```
    #[must_use]
    pub fn history_range(
        mut self,
        type_ids: impl IntoIterator<Item = impl AsRef<str>>,
        days_back: u32,
        days_ahead: u32,
    ) -> Self {
        self.history
            .ranges
            .push(HistoryRange::new(type_ids, days_back, days_ahead));
        self
    }

    /// Asks for a permission, e.g. `"net:www.strava.com"`.
    #[must_use]
    pub fn permission(mut self, permission: impl Into<String>) -> Self {
        self.permissions.push(permission.into());
        self
    }

    /// Declares the hooks the plugin provides. Normally set through
    /// [`Plugin::HOOKS`](crate::Plugin::HOOKS) instead.
    #[must_use]
    pub fn hooks(mut self, hooks: impl IntoIterator<Item = Hook>) -> Self {
        self.hooks = hooks.into_iter().collect();
        self
    }

    /// Whether the manifest declares `hook`. The host calls only declared
    /// hooks.
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let info = Info::new("gym", "Gym", "0.1.0").hooks([Hook::Plan]);
    /// assert!(info.provides(Hook::Plan));
    /// assert!(!info.provides(Hook::Check));
    /// ```
    pub fn provides(&self, hook: Hook) -> bool {
        self.hooks.contains(&hook)
    }

    /// Asks to read another plugin's collection, by full id.
    #[must_use]
    pub fn reads(mut self, collection_id: impl Into<String>) -> Self {
        self.reads.push(collection_id.into());
        self
    }

    /// Adds quick-add keywords (lower case) for the `parse` hook.
    #[must_use]
    pub fn parse_keywords(mut self, words: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        self.parse_keywords.extend(owned_strings(words));
        self
    }

    /// Adds a palette command.
    #[must_use]
    pub fn command(mut self, command: CommandDef) -> Self {
        self.commands.push(command);
        self
    }
}

/// Prefixes `id` with `plugin/` unless it already is qualified.
fn qualify(plugin: &str, id: &str) -> String {
    if id.contains('/') {
        id.to_owned()
    } else {
        format!("{plugin}/{id}")
    }
}

/// Turns a field key into a label: separators become spaces and the first
/// letter is capitalised.
pub(crate) fn default_label(key: &str) -> String {
    let spaced = key.replace(['_', '-'], " ");
    let mut chars = spaced.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Copies the strings of any iterable of string-likes, so the builders can
/// accept `["a", "b"]`, a `Vec<String>`, and so on.
pub(crate) fn owned_strings(items: impl IntoIterator<Item = impl AsRef<str>>) -> Vec<String> {
    items.into_iter().map(|s| s.as_ref().to_owned()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hook_names_round_trip_through_all() {
        assert_eq!(Hook::ALL.len(), 8);
        for (index, &hook) in Hook::ALL.iter().enumerate() {
            assert_eq!(hook as usize, index, "ALL is in declaration order");
            // serde spells a hook the way `name` does.
            let json = serde_json::to_string(&hook).expect("serialises");
            assert_eq!(json, format!("\"{}\"", hook.name()));
            let back: Hook = serde_json::from_str(&json).expect("deserialises");
            assert_eq!(back, hook);
        }
        let mut names: Vec<_> = Hook::ALL.iter().map(|h| h.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), Hook::ALL.len(), "names are distinct");
        let mut interfaces: Vec<_> = Hook::ALL.iter().map(|h| h.interface()).collect();
        interfaces.sort_unstable();
        interfaces.dedup();
        assert_eq!(interfaces.len(), Hook::ALL.len(), "interfaces are distinct");
        assert_eq!(Hook::Timing.interface(), "extension");
        assert_eq!(Hook::Upgrade.interface(), "migrate");
    }

    #[test]
    fn all_types_wildcard_matches_any_type() {
        let some = ExtensionDef::new("e").applies_to(["p/a"]);
        assert!(some.applies_to_type("p/a"));
        assert!(!some.applies_to_type("p/b"));
        assert!(!some.applies_to_all());
        let all = ExtensionDef::new("e").applies_to([ALL_TYPES]);
        assert!(all.applies_to_type("anything/at-all"));
        assert!(all.applies_to_all());
        assert!(!ExtensionDef::new("e").applies_to_type("p/a"));

        let range = HistoryRange::new(["p/a"], 1, 1);
        assert!(range.covers("p/a") && !range.covers("p/b") && !range.covers_all());
        let range = HistoryRange::new(["p/a", ALL_TYPES], 1, 1);
        assert!(range.covers("anything/at-all") && range.covers_all());
        assert!(!HistoryRange::default().covers("p/a"));
    }

    #[test]
    fn sdk_default_label_is_the_key_in_sentence_case() {
        assert_eq!(default_label("distance"), "Distance");
        assert_eq!(default_label("weekly_increase"), "Weekly increase");
        assert_eq!(default_label("long-run-day"), "Long run day");
        assert_eq!(default_label(""), "");
    }

    #[test]
    fn sdk_qualify_keeps_already_qualified_ids() {
        assert_eq!(qualify("running", "run"), "running/run");
        assert_eq!(qualify("running", "other/run"), "other/run");
    }
}
