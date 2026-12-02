//! Inputs and outputs of the command hook: the WIT `commands` interface.
//!
//! A command is one pure step, [`Plugin::prepare`](crate::Plugin::prepare):
//! the host calls it for the palette preview and again for the run, and applies
//! the returned [`Edit`]s in one store step (one undo step labelled with the
//! command). Edits are limited to the plugin's own namespace.

use diurna_core::{Date, Span};
use serde::{Deserialize, Serialize};

use crate::hooks::{Context, Proposal};
use crate::manifest::Phase;
use crate::types::{Field, Item};

/// The id of the reserved migration command. A plugin command with this id
/// and target [`CommandTarget::None`](crate::CommandTarget::None) is the
/// plugin's migration step: the app runs it at registration, once per plugin
/// version, in rounds until it declines (see the architecture doc, "The
/// `upgrade` command"). [`Info::validate`](crate::Info::validate) refuses it
/// with any other target.
///
/// Rules for the command:
///
/// - **Any `Err` from `prepare`, like an empty edit list, means "done for this
///   version"**: the app stops the rounds and records the version. Return `Err`
///   only when there is nothing left to migrate (conventionally with a message
///   such as "Nothing to link"); a plugin that fails for another reason should
///   fail the call (panic or a trap), which leaves the version unrecorded.
/// - It must be idempotent: after a round's edits, the next round finds less to
///   do, and eventually nothing.
/// - Its edits may only put entries and set or clear fields and settings; the
///   app refuses creating items, logging actuals and deleting entries. A
///   field edit on an occurrence of a recurring series whose value that day
///   only inherits is written to the series itself.
/// - Its context reaches back to the earliest stored item of the plugin's own
///   types.
///
/// ```
/// use diurna_sdk::prelude::*;
/// use diurna_sdk::UPGRADE_COMMAND;
///
/// let info = Info::new("gym", "Gym", "0.1.0")
///     .hooks([Hook::Command])
///     .command(CommandDef::new(UPGRADE_COMMAND, "Migrate your data"));
/// assert!(info.validate().is_ok());
/// ```
pub const UPGRADE_COMMAND: &str = "upgrade";

/// A command being run. WIT: `commands.invocation`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Invocation {
    /// The id of the command, as declared in the manifest.
    pub command: String,
    /// The selected item, for commands that act on one.
    pub item: Option<Item>,
    /// The selected day, for commands that act on one.
    pub day: Option<Date>,
    /// The usual context.
    pub ctx: Context,
}

/// Sets a field of an item. WIT: `commands.field-edit`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FieldEdit {
    /// The item.
    pub item_id: String,
    /// The phase the field is set in.
    pub phase: Phase,
    /// The field and its new value.
    pub field: Field,
}

/// Clears a field of an item. WIT: `commands.field-clear`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldClear {
    /// The item.
    pub item_id: String,
    /// The phase the field is cleared in.
    pub phase: Phase,
    /// The field key.
    pub key: String,
}

/// Adds or replaces an entry of a collection. WIT: `commands.entry-put`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EntryPut {
    /// The collection id.
    pub collection: String,
    /// The entry key; none lets the host generate one.
    pub key: Option<String>,
    /// The entry's fields.
    pub fields: Vec<Field>,
}

/// Removes an entry of a collection. WIT: `commands.entry-delete`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryDelete {
    /// The collection id.
    pub collection: String,
    /// The entry key.
    pub key: String,
}

/// Logs what actually happened for an item. WIT: `commands.actual-edit`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActualEdit {
    /// The item.
    pub item_id: String,
    /// The actual time.
    pub actual: Span,
}

/// One change a command asks the host to make. WIT: `commands.edit`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Edit {
    /// Sets a field of an item.
    SetField(FieldEdit),
    /// Clears a field of an item.
    ClearField(FieldClear),
    /// Sets one of the plugin's settings.
    SetSetting(Field),
    /// Clears a setting, by key.
    ClearSetting(String),
    /// Adds or replaces a collection entry.
    PutEntry(EntryPut),
    /// Removes a collection entry.
    DeleteEntry(EntryDelete),
    /// Creates an item from a proposal.
    CreateItem(Proposal),
    /// Logs an item's actual time.
    LogActual(ActualEdit),
}

/// What a command will do. WIT: `commands.prepared`.
///
/// ```
/// use diurna_sdk::prelude::*;
///
/// let prepared = Prepared::new("Clear the weekly increase")
///     .detail("The setting returns to its default")
///     .edit(Edit::ClearSetting("weekly_increase".into()));
/// assert_eq!(prepared.details.len(), 1);
/// assert_eq!(prepared.edits, [Edit::ClearSetting("weekly_increase".into())]);
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Prepared {
    /// One line for the palette preview.
    pub summary: String,
    /// More lines for the details of the preview.
    pub details: Vec<String>,
    /// The changes to apply.
    pub edits: Vec<Edit>,
}

impl Prepared {
    /// A preview with a summary and no details or edits yet.
    pub fn new(summary: impl Into<String>) -> Self {
        Prepared {
            summary: summary.into(),
            details: Vec::new(),
            edits: Vec::new(),
        }
    }

    /// Adds a detail line.
    #[must_use]
    pub fn detail(mut self, line: impl Into<String>) -> Self {
        self.details.push(line.into());
        self
    }

    /// Adds an edit.
    #[must_use]
    pub fn edit(mut self, edit: Edit) -> Self {
        self.edits.push(edit);
        self
    }

    /// The size of the edits in bytes of their JSON form, which the host
    /// bounds by [`MAX_EDITS_BYTES`](crate::MAX_EDITS_BYTES); `usize::MAX` if
    /// they cannot be encoded.
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let small = Prepared::new("Clear").edit(Edit::ClearSetting("k".into()));
    /// assert!(small.edits_size() < 100);
    /// ```
    pub fn edits_size(&self) -> usize {
        serde_json::to_vec(&self.edits).map_or(usize::MAX, |bytes| bytes.len())
    }
}
