//! DTOs of the plugin commands and of the `plugins:update` event.
//!
//! Plugin data uses the SDK's serde types as they are, so the wire shape is
//! the one plugins already speak: a [`Field`] is `{ key, value }` with the
//! value externally tagged by kind (`{ "number": 8 }`, `{ "text": "x" }`,
//! `{ "duration": 3600 }` in seconds, `{ "choice": "ok" }`,
//! `{ "flag": true }`, `{ "day": "2026-10-12" }`,
//! `{ "segments": [{ "label": "Shower", "minutes": 10 }] }`), a [`PluginData`]
//! is `{ plugin, plan, actual }`, [`Severity`] is `info`, `warn` or
//! `conflict`, and [`Mode`] is `ghost` or `standing`. The rest follows the
//! conventions of the parent module.
//!
//! [`PluginsUpdateDto`] is both the payload of the event the backend pushes
//! after each recompute and the result of the `plugin_state` command (the
//! whole current state, for a window that opens after the last event).

use diurna_core::{Date, Span};
use diurna_host::item_id::{self, ItemRef};
use diurna_host::plugin_files::{SkipReason, SkippedFile};
use diurna_host::{
    CachedProposal, DayWarning, Health, ItemOccupancy, ItemWarning, Level, LogLine,
    OccupancyAttachment, PluginStats, PluginStatus, PluginWarning, ProposalDiff, ProposalRef,
    StalePlugin, StaleTiming,
};
use diurna_sdk::{
    CollectionDef, CommandDef, Field, FieldDef, FieldRef, Hook, Info, Layer, Mode, Severity, Stat,
};
use serde::{Deserialize, Serialize};

pub use diurna_sdk::{FieldValue, PluginData};

/// Addresses the slot one plugin field value lives in: the item, the day (or
/// the series level), the plugin, the field key and the phase. The argument
/// of `set_plugin_field` and `clear_plugin_field`.
///
/// The date and the phase arrive as strings so that a bad one is an
/// `invalid` error (see the module overview of [`crate`]); the commands
/// parse them once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldSlotDto {
    /// The item or series.
    pub item_id: String,
    /// The occurrence a series' value is for; `null` for the series-level
    /// value (and for a one-off's own).
    pub date: Option<String>,
    /// The plugin that declares the field.
    pub plugin: String,
    /// The field's key.
    pub key: String,
    /// `"plan"` or `"actual"`.
    pub phase: String,
}

/// An item id as plugins see it, split so the frontend never parses the
/// scheme (stored id, `<id>@<date>` for a series occurrence,
/// `proposal:<plugin>:<key>` for a standing proposal).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemRefDto {
    /// The raw id, as it appears in plugin contexts.
    pub context_id: String,
    /// The stored item id; `null` for a standing proposal.
    pub item_id: Option<String>,
    /// The day of the occurrence, for an occurrence of a series.
    pub occurrence_date: Option<Date>,
    /// The proposal, for a standing proposal shown as an item.
    pub proposal: Option<ProposalRefDto>,
}

impl From<&str> for ItemRefDto {
    fn from(context_id: &str) -> Self {
        let (item_id, occurrence_date, proposal) = match item_id::parse(context_id) {
            ItemRef::Item { id } => (Some(id), None, None),
            ItemRef::Occurrence { item_id, date } => (Some(item_id), Some(date), None),
            ItemRef::Proposal { plugin, key } => (None, None, Some(ProposalRefDto { plugin, key })),
        };
        ItemRefDto {
            context_id: context_id.to_owned(),
            item_id,
            occurrence_date,
            proposal,
        }
    }
}

/// A proposal on offer (see `diurna_host::CachedProposal`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProposalDto {
    /// The proposing plugin's id.
    pub plugin: String,
    /// The proposal's key, unique within the plugin.
    pub key: String,
    /// The id the proposal has as an item in plugin contexts (the
    /// `context_id` of warnings and occupancy entries about it).
    pub context_id: String,
    /// The item type it would create (`<plugin>/<type>`).
    pub type_id: String,
    /// Title of the item it would create.
    pub title: String,
    /// Date of the item.
    pub date: Date,
    /// Planned time of the item, minutes from midnight of `date`.
    pub planned: Span,
    /// Plan-phase field values of the item, under the proposing plugin.
    pub plan: Vec<Field>,
    /// Why the plugin proposes it, shown to the user.
    pub reason: String,
    /// `ghost` (a suggestion to accept, edit or dismiss) or `standing`.
    pub mode: Mode,
    /// True if the plugin failed since, so this is its last good proposal.
    pub stale: bool,
}

impl From<CachedProposal> for ProposalDto {
    fn from(c: CachedProposal) -> Self {
        let p = c.proposal;
        ProposalDto {
            context_id: item_id::proposal(&c.plugin, &p.key),
            plugin: c.plugin,
            key: p.key,
            type_id: p.type_id,
            title: p.title,
            date: p.date,
            planned: p.planned,
            plan: p.plan,
            reason: p.reason,
            mode: p.mode,
            stale: c.stale,
        }
    }
}

/// Identifies a proposal: the plugin and its key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposalRefDto {
    /// The proposing plugin's id.
    pub plugin: String,
    /// The proposal's key.
    pub key: String,
}

impl From<ProposalRef> for ProposalRefDto {
    fn from(r: ProposalRef) -> Self {
        ProposalRefDto {
            plugin: r.plugin,
            key: r.key,
        }
    }
}

/// What changed in the proposal cache, by key.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProposalDiffDto {
    /// Proposals that are new.
    pub added: Vec<ProposalDto>,
    /// Proposals whose content or stale flag changed; the new value.
    pub updated: Vec<ProposalDto>,
    /// Proposals that are gone: not proposed any more, dismissed or accepted.
    pub removed: Vec<ProposalRefDto>,
}

impl From<ProposalDiff> for ProposalDiffDto {
    fn from(d: ProposalDiff) -> Self {
        ProposalDiffDto {
            added: d.added.into_iter().map(Into::into).collect(),
            updated: d.updated.into_iter().map(Into::into).collect(),
            removed: d.removed.into_iter().map(Into::into).collect(),
        }
    }
}

/// The result of accepting a proposal (or editing one, which accepts it).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AcceptedDto {
    /// The id of the item the proposal became.
    pub item_id: String,
    /// The change to the proposals: the accepted one is `removed`.
    pub diff: ProposalDiffDto,
    /// The host revision this reflects; see [`PluginsUpdateDto::revision`].
    pub revision: u64,
    /// The undo step this change recorded, for an Undo button that reverts
    /// exactly it (`undo_step`); `null` if it recorded none (it had nothing to
    /// change). Read under the store lock, so never another change's step.
    pub undo_step: Option<i64>,
}

/// The result of dismissing a proposal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DismissedDto {
    /// The change to the proposals: the dismissed one is `removed`.
    pub diff: ProposalDiffDto,
    /// The host revision this reflects; see [`PluginsUpdateDto::revision`].
    pub revision: u64,
    /// The undo step this change recorded, for an Undo button that reverts
    /// exactly it (`undo_step`); `null` if it recorded none (it had nothing to
    /// change). Read under the store lock, so never another change's step.
    pub undo_step: Option<i64>,
}

/// The field of an item, and the row of a `rows` field, a warning points at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldRefDto {
    /// The key of a field the warning's plugin declares.
    pub key: String,
    /// The zero-based row of a `rows` field; `null` for the whole field.
    pub row: Option<u32>,
}

impl From<FieldRef> for FieldRefDto {
    fn from(f: FieldRef) -> Self {
        FieldRefDto {
            key: f.key,
            row: f.row,
        }
    }
}

/// A warning of a plugin's rule about an item.
///
/// Deserialised through `WarningWire`, the flat shape on the wire, so that
/// the IPC contract test can trace the type (`serde-reflection` cannot follow
/// `flatten`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "WarningWire")]
pub struct WarningDto {
    /// The plugin whose rule raised it.
    pub plugin: String,
    /// The item the warning is about.
    #[serde(flatten)]
    pub item: ItemRefDto,
    /// The field (and row) of the item it points at, shown under it; `null`
    /// for the item as a whole.
    pub field: Option<FieldRefDto>,
    /// How serious it is.
    pub severity: Severity,
    /// Shown to the user.
    pub message: String,
    /// True if the plugin's `check` failed and this is its last good output.
    pub stale: bool,
}

/// The wire shape of a [`WarningDto`]: its `item` flattened into the object.
#[derive(Deserialize)]
struct WarningWire {
    plugin: String,
    context_id: String,
    item_id: Option<String>,
    occurrence_date: Option<Date>,
    proposal: Option<ProposalRefDto>,
    field: Option<FieldRefDto>,
    severity: Severity,
    message: String,
    stale: bool,
}

impl From<WarningWire> for WarningDto {
    fn from(w: WarningWire) -> Self {
        WarningDto {
            plugin: w.plugin,
            item: ItemRefDto {
                context_id: w.context_id,
                item_id: w.item_id,
                occurrence_date: w.occurrence_date,
                proposal: w.proposal,
            },
            field: w.field,
            severity: w.severity,
            message: w.message,
            stale: w.stale,
        }
    }
}

impl From<ItemWarning> for WarningDto {
    fn from(w: ItemWarning) -> Self {
        WarningDto {
            plugin: w.plugin,
            item: w.item_id.as_str().into(),
            field: w.field.map(Into::into),
            severity: w.severity,
            message: w.message,
            stale: w.stale,
        }
    }
}

/// A warning of a plugin's rule about a day, shown in the day's header.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayWarningDto {
    /// The plugin whose rule raised it.
    pub plugin: String,
    /// The day, inside the visible window or the plugin's history ranges.
    pub day: Date,
    /// How serious it is.
    pub severity: Severity,
    /// Shown to the user.
    pub message: String,
    /// True if the plugin's `check` failed and this is its last good output.
    pub stale: bool,
}

impl From<DayWarning> for DayWarningDto {
    fn from(w: DayWarning) -> Self {
        DayWarningDto {
            plugin: w.plugin,
            day: w.day,
            severity: w.severity,
            message: w.message,
            stale: w.stale,
        }
    }
}

/// A warning of a plugin's rule about the plugin itself, shown in its block
/// in Settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginWarningDto {
    /// The plugin whose rule raised it (and that it is about).
    pub plugin: String,
    /// How serious it is.
    pub severity: Severity,
    /// Shown to the user.
    pub message: String,
    /// True if the plugin's `check` failed and this is its last good output.
    pub stale: bool,
}

impl From<PluginWarning> for PluginWarningDto {
    fn from(w: PluginWarning) -> Self {
        PluginWarningDto {
            plugin: w.plugin,
            severity: w.severity,
            message: w.message,
            stale: w.stale,
        }
    }
}

/// The stat lines of one plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginStatsDto {
    /// The plugin id.
    pub plugin: String,
    /// The lines, `{ label, value }`.
    pub stats: Vec<Stat>,
    /// True if `summarize` failed and these are its last good lines.
    pub stale: bool,
}

impl From<PluginStats> for PluginStatsDto {
    fn from(s: PluginStats) -> Self {
        PluginStatsDto {
            plugin: s.plugin,
            stats: s.stats,
            stale: s.stale,
        }
    }
}

/// A hook whose cached output can be stale (the hooks the host caches).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StaleHookDto {
    /// The `plan` hook.
    Plan,
    /// The `check` hook.
    Check,
    /// The `summarize` hook.
    Summarize,
}

impl StaleHookDto {
    /// The wire hook of `hook`; `None` for a hook whose output the host does
    /// not cache, which no [`StalePlugin`] lists. The `match` is exhaustive,
    /// so a new hook must be decided here.
    fn of(hook: Hook) -> Option<Self> {
        match hook {
            Hook::Plan => Some(StaleHookDto::Plan),
            Hook::Check => Some(StaleHookDto::Check),
            Hook::Summarize => Some(StaleHookDto::Summarize),
            Hook::Timing | Hook::Parse | Hook::Command | Hook::Validate | Hook::Upgrade => None,
        }
    }
}

/// A plugin whose output is not fresh.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StalePluginDto {
    /// The plugin id.
    pub plugin: String,
    /// The hooks whose output is stale.
    pub hooks: Vec<StaleHookDto>,
    /// The error of the first stale hook.
    pub error: Option<String>,
}

impl From<StalePlugin> for StalePluginDto {
    fn from(s: StalePlugin) -> Self {
        StalePluginDto {
            plugin: s.plugin,
            hooks: s.hooks.into_iter().filter_map(StaleHookDto::of).collect(),
            error: s.error,
        }
    }
}

/// An extension whose attachments came from its cache.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaleTimingDto {
    /// The plugin id.
    pub plugin: String,
    /// The extension id.
    pub extension: String,
    /// Why the output is stale.
    pub error: Option<String>,
}

impl From<StaleTiming> for StaleTimingDto {
    fn from(s: StaleTiming) -> Self {
        StaleTimingDto {
            plugin: s.plugin,
            extension: s.extension,
            error: s.error,
        }
    }
}

/// One piece of time an extension attached to an item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentDto {
    /// The plugin that attached it.
    pub plugin: String,
    /// The extension id (`<plugin>/<local>`).
    pub extension: String,
    /// What the time is for.
    pub label: String,
    /// The time, minutes from midnight of the item's date (negative before
    /// it, past 1440 after midnight).
    pub span: Span,
    /// True if the extension failed and this comes from its cache.
    pub stale: bool,
}

impl From<OccupancyAttachment> for AttachmentDto {
    fn from(a: OccupancyAttachment) -> Self {
        AttachmentDto {
            plugin: a.plugin,
            extension: a.extension,
            label: a.label,
            span: a.span,
            stale: a.stale,
        }
    }
}

/// The occupied time of one item: its plan plus what extensions attached.
/// The UI draws overhead from `attachments` and never from field values.
///
/// Deserialised through `ItemOccupancyWire`, like [`WarningDto`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "ItemOccupancyWire")]
pub struct ItemOccupancyDto {
    /// The item.
    #[serde(flatten)]
    pub item: ItemRefDto,
    /// The item's date; spans are in its frame.
    pub date: Date,
    /// The plan the attachments were computed against. If the item has been
    /// moved or resized since, adjust the attachments to the new plan until
    /// the next update (D24: those ending at or before the old start follow
    /// the start, those starting at or after the old end follow the end).
    pub planned: Span,
    /// The logged actual `occupied` was computed with, if any. When it is
    /// apart from the plan, the attachments below were moved with it (the
    /// plan is free again). A frontend whose occurrence has a different
    /// actual than this one is looking at an entry that is out of date.
    pub actual: Option<Span>,
    /// The hull of the plan and every attachment, plus the logged actual:
    /// an actual that overlaps or touches the plan joins it, one apart from
    /// the plan replaces it (and takes the attachments with it).
    pub occupied: Span,
    /// The attachments behind `occupied`.
    pub attachments: Vec<AttachmentDto>,
}

/// The wire shape of an [`ItemOccupancyDto`]: its `item` flattened into the
/// object.
#[derive(Deserialize)]
struct ItemOccupancyWire {
    context_id: String,
    item_id: Option<String>,
    occurrence_date: Option<Date>,
    proposal: Option<ProposalRefDto>,
    date: Date,
    planned: Span,
    actual: Option<Span>,
    occupied: Span,
    attachments: Vec<AttachmentDto>,
}

impl From<ItemOccupancyWire> for ItemOccupancyDto {
    fn from(o: ItemOccupancyWire) -> Self {
        ItemOccupancyDto {
            item: ItemRefDto {
                context_id: o.context_id,
                item_id: o.item_id,
                occurrence_date: o.occurrence_date,
                proposal: o.proposal,
            },
            date: o.date,
            planned: o.planned,
            actual: o.actual,
            occupied: o.occupied,
            attachments: o.attachments,
        }
    }
}

impl From<ItemOccupancy> for ItemOccupancyDto {
    fn from(o: ItemOccupancy) -> Self {
        ItemOccupancyDto {
            item: o.item_id.as_str().into(),
            date: o.date,
            planned: o.planned,
            actual: o.actual,
            occupied: o.occupied,
            attachments: o.attachments.into_iter().map(Into::into).collect(),
        }
    }
}

/// The occupancy of every item of a window of days. It carries its own
/// `from` and `to`: the UI matches them against the window on screen. A run
/// that started before the window changed commits the old window, and the
/// next run replaces it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OccupancyDto {
    /// First day of the window (inclusive).
    pub from: Date,
    /// Last day of the window (inclusive).
    pub to: Date,
    /// One entry per item in the window, proposals included (ghosts too,
    /// timed for this only, D39).
    pub items: Vec<ItemOccupancyDto>,
}

impl OccupancyDto {
    /// The DTO of the occupancy a recompute read for the inclusive window
    /// `(from, to)`.
    pub fn new((from, to): (Date, Date), items: Vec<ItemOccupancy>) -> Self {
        OccupancyDto {
            from,
            to,
            items: items.into_iter().map(Into::into).collect(),
        }
    }
}

/// How a plugin is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthState {
    /// The last calls succeeded.
    Healthy,
    /// Recent calls failed; outputs are served stale until a call succeeds.
    Degraded,
    /// Too many failures in a row; not called until re-enabled.
    Paused,
}

/// A plugin's health.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthDto {
    /// Healthy, degraded or paused. Anything but healthy means the plugin's
    /// proposals, warnings and stats are shown stale.
    pub state: HealthState,
    /// The latest error, if not healthy.
    pub error: Option<String>,
    /// Failures in a row (0 when healthy).
    pub consecutive_failures: u32,
}

impl From<Health> for HealthDto {
    fn from(h: Health) -> Self {
        let state = match &h {
            Health::Healthy => HealthState::Healthy,
            Health::Degraded { .. } => HealthState::Degraded,
            Health::Paused { .. } => HealthState::Paused,
        };
        HealthDto {
            state,
            error: h.error().map(str::to_owned),
            consecutive_failures: h.consecutive_failures(),
        }
    }
}

/// An item type a plugin provides.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemTypeInfoDto {
    /// The full id, `<plugin>/<type>`.
    pub id: String,
    /// Name shown to the user.
    pub label: String,
    /// CSS hex colour.
    pub color: String,
    /// `block`, `background` or `marker`.
    pub layer: Layer,
    /// Length of a new item of this type, in minutes.
    pub default_minutes: u32,
    /// The type's own fields, with kind (bounds, options) and phase.
    pub fields: Vec<FieldDef>,
}

/// An extension a plugin provides.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExtensionInfoDto {
    /// The full id, `<plugin>/<extension>`.
    pub id: String,
    /// The item type ids it applies to, or `"*"`.
    pub applies_to: Vec<String>,
    /// The fields it adds, with kind and phase.
    pub fields: Vec<FieldDef>,
}

/// What a plugin adds to the app.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProvidesDto {
    /// The item types.
    pub item_types: Vec<ItemTypeInfoDto>,
    /// The extensions.
    pub extensions: Vec<ExtensionInfoDto>,
    /// The settings, as the manifest declares them (the SDK's field
    /// definitions: `key`, `label`, `kind`, `phase`). Settings never set are
    /// absent from `plugin_settings`; the plugin applies its own defaults.
    pub settings: Vec<FieldDef>,
    /// The collections it owns, as the manifest declares them (`id`, `label`,
    /// `fields`, `title`, `unique`, `max_entries`). Their entries come from
    /// `list_collection_entries`.
    pub collections: Vec<CollectionDef>,
    /// The commands it adds to the palette (`id`, `label`, `keywords`,
    /// `target`: `none`, `item` or `day`).
    pub commands: Vec<CommandDef>,
}

/// A plugin as listed in Settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginDto {
    /// The plugin id.
    pub id: String,
    /// Name shown to the user.
    pub name: String,
    /// The plugin's version.
    pub version: String,
    /// True for the plugins linked into the app.
    pub builtin: bool,
    /// What it adds to the app.
    pub provides: ProvidesDto,
    /// The hooks its manifest declares (`timing`, `plan`, `check`,
    /// `summarize`, `parse`, `command`, `validate`, `upgrade`): what it
    /// implements besides adding item types.
    pub hooks: Vec<Hook>,
    /// The item type ids its history request reads (what `plan` and
    /// `summarize` get to see).
    pub reads: Vec<String>,
    /// The ids of the other plugins' collections it reads (shown under
    /// "Reads"), whether or not their owner is installed.
    pub reads_collections: Vec<String>,
    /// The capabilities it asks for beyond logging.
    pub permissions: Vec<String>,
    /// How it is doing.
    pub health: HealthDto,
    /// False while the user has switched it off: it is not called and
    /// contributes nothing (its `health` is what it was when it was switched
    /// off).
    pub enabled: bool,
    /// How long its most recent call took, in microseconds; `null` until it
    /// has been called.
    pub call_micros: Option<u64>,
}

impl PluginDto {
    /// The list entry of a plugin from its manifest and status.
    pub fn new(info: Info, status: PluginStatus, builtin: bool) -> Self {
        let reads = history_types(&info);
        PluginDto {
            id: info.id,
            name: info.name,
            version: info.version,
            builtin,
            provides: ProvidesDto {
                item_types: info
                    .item_types
                    .into_iter()
                    .map(|t| ItemTypeInfoDto {
                        id: t.id,
                        label: t.label,
                        color: t.color,
                        layer: t.layer,
                        default_minutes: t.default_minutes,
                        fields: t.fields,
                    })
                    .collect(),
                extensions: info
                    .extensions
                    .into_iter()
                    .map(|e| ExtensionInfoDto {
                        id: e.id,
                        applies_to: e.applies_to,
                        fields: e.fields,
                    })
                    .collect(),
                settings: info.settings,
                collections: info.collections,
                commands: info.commands,
            },
            hooks: info.hooks,
            reads,
            reads_collections: info.reads,
            permissions: info.permissions,
            health: status.health.into(),
            enabled: status.enabled,
            call_micros: status
                .last_call
                .map(|d| u64::try_from(d.as_micros()).unwrap_or(u64::MAX)),
        }
    }
}

/// One line of a plugin's log: something it logged, or a call of it that
/// failed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogLineDto {
    /// Position in the order lines reached the log (across all plugins);
    /// gaps mean older lines were dropped.
    pub seq: u64,
    /// `debug`, `info`, `warn` or `error`.
    pub level: Level,
    /// The message.
    pub message: String,
    /// When it happened, epoch milliseconds; `null` if not known.
    pub at_ms: Option<u64>,
    /// For a failed call, the hook (`timing`, `plan`, `check`, `summarize`);
    /// `null` for a line the plugin logged itself.
    pub hook: Option<String>,
    /// True on the failure that paused the plugin.
    pub paused: bool,
}

impl From<LogLine> for LogLineDto {
    fn from(line: LogLine) -> Self {
        LogLineDto {
            seq: line.seq,
            level: line.level,
            message: line.message,
            at_ms: line.at_ms,
            hook: line.hook,
            paused: line.paused,
        }
    }
}

/// The result of installing a plugin from a file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstalledPluginDto {
    /// The plugin as listed now (it is running).
    pub plugin: PluginDto,
    /// The version it replaced, if that plugin was installed before.
    pub replaced: Option<String>,
}

/// Why a file of the plugins folder is not running.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnloadedKind {
    /// It failed validation, could not be read, or its plugin clashes with a
    /// built-in or another plugin.
    Broken,
    /// Another file provides the same plugin id and was loaded instead.
    Duplicate,
}

/// The files of the plugins folder that are not running, with the folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnloadedListDto {
    /// The plugins folder, for telling the user where to delete a file; `null`
    /// if the app has none.
    pub folder: Option<String>,
    /// The files, by file name.
    pub files: Vec<UnloadedPluginDto>,
}

/// A file in the plugins folder that is not running.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnloadedPluginDto {
    /// The file name in the plugins folder.
    pub file: String,
    /// `broken` or `duplicate`.
    pub kind: UnloadedKind,
    /// The plugin id the file claims: for a duplicate, the id both files
    /// claim; for a broken file whose component was valid but refused (a
    /// built-in's id, a clash), its id; `null` if the file is not a plugin.
    pub id: Option<String>,
    /// Why it is not running, for the user.
    pub reason: String,
}

impl From<SkippedFile> for UnloadedPluginDto {
    fn from(skipped: SkippedFile) -> Self {
        match skipped.reason {
            SkipReason::Invalid(reason) => UnloadedPluginDto {
                file: skipped.file,
                kind: UnloadedKind::Broken,
                id: None,
                reason,
            },
            SkipReason::Refused { id, reason } => UnloadedPluginDto {
                file: skipped.file,
                kind: UnloadedKind::Broken,
                id: Some(id),
                reason,
            },
            SkipReason::Duplicate { id, kept } => UnloadedPluginDto {
                reason: format!("It provides `{id}` like {kept}, which is loaded instead."),
                file: skipped.file,
                kind: UnloadedKind::Duplicate,
                id: Some(id),
            },
        }
    }
}

/// What the backend pushes after each recompute (event `plugins:update`),
/// and what `plugin_state` returns for the whole current state.
///
/// The UI merges it into what it holds:
///
/// - `revision`: **ignore the update if it is older than the last revision
///   the UI applied** (from an update, `plugin_state`, or the result of
///   `accept_proposal`, `edit_proposal` or `dismiss_proposal`). An event can
///   arrive after the response of a command that happened after it was
///   computed, and applying its proposal diff would bring back a proposal
///   that was just accepted. When an update is dropped this way, fetch
///   `plugin_state` to catch up on the warnings, stats and occupancy it
///   carried.
/// - `proposals`: apply the diff to the proposals it holds.
/// - `warnings`, `day_warnings`, `plugin_warnings`: replace the warnings of
///   every plugin in `checked` with the ones listed here (also when none are
///   listed), keep the others'. A warning about an item may point at one of
///   its fields (and a row of it); one about a day shows in the day's header;
///   one about a plugin in its block in Settings.
/// - `stats`: the same for the plugins in `planned`, which lists every plugin
///   whose proposals or stats were recomputed (a window change recomputes
///   only the stats providers').
/// - `stale`: replace; it is the complete list of plugins with stale output
///   (the host merges runs that did only part of the work).
/// - `stale_timing`: replace.
/// - `occupancy`: replace all occupancy if set; `null` means this run did not
///   read a window and the UI keeps what it has.
/// - `plugins`: replace the plugin list.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PluginsUpdateDto {
    /// Increases with every change the host makes to the proposals, warnings,
    /// stats and so on; see above for how the UI uses it.
    pub revision: u64,
    /// What changed in the proposal cache.
    pub proposals: ProposalDiffDto,
    /// The plugins whose proposals or stats were recomputed.
    pub planned: Vec<String>,
    /// The plugins whose warnings were recomputed.
    pub checked: Vec<String>,
    /// The warnings about items, of the `checked` plugins.
    pub warnings: Vec<WarningDto>,
    /// The warnings about days, of the `checked` plugins.
    pub day_warnings: Vec<DayWarningDto>,
    /// The warnings about the plugins themselves, of the `checked` plugins.
    pub plugin_warnings: Vec<PluginWarningDto>,
    /// The stats of the `planned` plugins.
    pub stats: Vec<PluginStatsDto>,
    /// All plugins with stale output, and which hooks.
    pub stale: Vec<StalePluginDto>,
    /// Extensions whose attachments came from the cache.
    pub stale_timing: Vec<StaleTimingDto>,
    /// The occupied time of the visible window, if this run read it.
    pub occupancy: Option<OccupancyDto>,
    /// Every plugin with its current health.
    pub plugins: Vec<PluginDto>,
}

/// The type ids a plugin's history request reads, once each, over all its
/// ranges.
fn history_types(info: &diurna_sdk::Info) -> Vec<String> {
    let mut types: Vec<String> = Vec::new();
    for type_id in info.history.ranges.iter().flat_map(|r| &r.type_ids) {
        if !types.contains(type_id) {
            types.push(type_id.clone());
        }
    }
    types
}

/// What a command is invoked on, as the UI sends it. A command that acts on
/// an item needs `item_id` (the stored id) and the `date` of the occurrence; one
/// that acts on a day needs `date`; one that acts on nothing takes no target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandTargetDto {
    /// The stored id of the item.
    #[serde(default)]
    pub item_id: Option<String>,
    /// The date (`YYYY-MM-DD`) of the occurrence or day.
    #[serde(default)]
    pub date: Option<String>,
}

/// What `preview_command` answers: what the command would do, and the token to
/// give `run_command` to apply exactly this.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandPreviewDto {
    /// One line for the palette.
    pub summary: String,
    /// More lines.
    pub details: Vec<String>,
    /// How many changes it would make.
    pub edits: usize,
    /// Fingerprints the data the preview saw (see D55); opaque.
    pub token: String,
}

/// What `run_command` did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandRunDto {
    /// What was done, as the plugin described it.
    pub summary: String,
    /// More lines.
    pub details: Vec<String>,
    /// How many changes were made, as one undo step.
    pub edits: usize,
    /// True if the plugin was asked again at run (the preview's token was
    /// stale or the preview was no longer held); the answer may be the same as
    /// the preview's.
    pub rerun: bool,
    /// The undo step this change recorded, for an Undo button that reverts
    /// exactly it (`undo_step`); `null` if it recorded none (it had nothing to
    /// change). Read under the store lock, so never another change's step.
    pub undo_step: Option<i64>,
}
