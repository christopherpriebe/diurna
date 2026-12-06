//! The plugin commands: proposals, plugin fields and settings, the plugin
//! list and the state the frontend renders from.
//!
//! Like the rest of the [`api`](super), these are plain functions: they take
//! the [`Store`], the [`Clock`] and, for everything the plugin system owns,
//! the [`PluginHost`]. The frontend never calls a plugin; it reads what the
//! host computed (proposals, warnings, stats, occupancy; see
//! [`PluginsUpdateDto`]) and writes values through the validating functions
//! here.
//!
//! # Proposals
//!
//! [`list_proposals`] returns what is on offer. [`accept_proposal`] creates
//! the item (type, title, date and time from the proposal, `source` = the
//! proposal key, its plan fields under the proposing plugin) in one undo step,
//! takes the proposal out of the cache at once and returns the change.
//! [`dismiss_proposal`] records the dismissal so the proposal does not come
//! back (for a plugin that is switched off it only drops what a screen still
//! shows; see its docs). Accepting and editing take an optional `actual`
//! span, logged in the same undo step: a standing proposal becomes a real
//! item the first time the user logs an actual or edits it. [`edit_proposal`] is "editing a ghost
//! accepts it first": the item is created with the edit applied, which is the
//! same outcome as accepting and then editing, in one step that cannot fail
//! halfway. Each reports the change to the scheduler, since other plugins may
//! read the type (dismissing a ghost does not: only standing proposals are
//! visible to other plugins). Their results carry the host revision, see
//! [`PluginsUpdateDto`](super::dto::PluginsUpdateDto).
//!
//! # Locking
//!
//! The functions that write (proposals, fields, settings) take the locked
//! `&mut Store`, so the caller already holds the store lock; they take the
//! host mutex only for short stretches inside it (store, then host; see
//! [`plugin_host`](crate::plugin_host)). The read-only ones
//! ([`list_plugins`], [`list_proposals`], [`plugin_state`],
//! [`set_visible_window`]) take no store, so they never wait for a recompute.
//! [`re_enable_plugin`] takes the store: it runs a migration still pending. A proposal is removed from the cache after the store
//! write succeeded and under the same store lock, so a recompute (which holds
//! that lock for its whole run) can neither miss the change nor bring the
//! proposal back.
//!
//! # Fields and settings
//!
//! Writes are validated against the owning plugin's manifest with
//! `validate_field_write` and `validate_setting_write` before they reach the
//! store, and stored under the validated plugin namespace; the plugin's own
//! `validate` hook has the last word. `core-overhead`'s validator is what
//! refuses presets with blank or case-insensitively duplicate names (D27,
//! D38), so a malformed list is rejected instead of silently reading as no
//! presets.
//!
//! # Examples
//!
//! ```
//! use std::sync::Arc;
//! use diurna_api::{self as api, FixedClock};
//! use diurna_store::Store;
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let clock = FixedClock::new(1_791_706_830_000, 2 * 3600); // 2026-10-11 10:20:30
//! let mut store = Store::open_in_memory()?;
//! let host = api::builtin_host(&store, Arc::new(clock), None)?;
//! api::set_visible_window(&host, &clock, "2026-10-11", "2026-10-17")?;
//! host.run_pending(&store, &clock, true)?; // normally the driver thread does this
//!
//! let night = api::list_proposals(&host).remove(0);
//! assert_eq!(night.plugin, "core-sleep");
//! let accepted = api::accept_proposal(
//!     &mut store, &host, &clock, &night.plugin, &night.key, None,
//! )?;
//! assert_eq!(accepted.diff.removed[0].key, night.key);
//! # Ok(())
//! # }
//! ```

use diurna_core::{Date, Span};
use diurna_host::{
    check_refs, find_field, validate_field_clear, validate_field_write, validate_setting_clear,
    validate_setting_write, CachedProposal, Change, ProposalDiff, ProposalRef, RefScope, Reply,
    ValidatedWrite,
};
use diurna_sdk::{Field, FieldValue, Info, Mode, Owner, Phase, Problem};
use diurna_store::{NewItem, Store, StoredItem};

use super::clock::Clock;
use super::dto::{
    AcceptedDto, DismissedDto, FieldSlotDto, ItemEditDto, OccupancyDto, PluginData, PluginDto,
    PluginsUpdateDto, ProposalDiffDto, ProposalDto,
};
use super::error::{ApiError, ErrorCode, ProblemDto};
use super::parse::{date, opt_date};
use crate::plugin_host::{now_ms, PluginHost, Recomputed};

/// Every plugin with its manifest summary, health and last call time, in
/// registration order (built-ins first).
pub fn list_plugins(host: &PluginHost) -> Vec<PluginDto> {
    let registry = host.registry();
    registry
        .list()
        .into_iter()
        .filter_map(|status| {
            let info = registry.info(&status.id).ok()?;
            let builtin = host.is_builtin(&status.id);
            Some(PluginDto::new(info, status, builtin))
        })
        .collect()
}

/// Re-enables a degraded or paused plugin and recomputes everything. A
/// migration the plugin had not finished (it was paused when it came up, so it
/// was not asked) runs now, as when a plugin is switched on; a failure goes to
/// the plugin's log.
///
/// # Errors
///
/// `not_found` for an unknown plugin.
pub fn re_enable_plugin(
    store: &mut Store,
    host: &PluginHost,
    clock: &dyn Clock,
    plugin: &str,
) -> Result<(), ApiError> {
    host.re_enable(plugin, now_ms(clock))?;
    super::upgrade::upgrade_or_log(store, host, clock, plugin);
    super::refresh_preset_names(store, host);
    Ok(())
}

/// Tells the host which days are on screen (inclusive `YYYY-MM-DD` dates):
/// warnings and occupancy are computed for them on the next recompute.
///
/// # Errors
///
/// `invalid` for a malformed date or a window that ends before it starts.
pub fn set_visible_window(
    host: &PluginHost,
    clock: &dyn Clock,
    from: &str,
    to: &str,
) -> Result<(), ApiError> {
    let (from, to) = (date(from)?, date(to)?);
    if to < from {
        return Err(ApiError::invalid(format!(
            "the visible window ends ({to}) before it starts ({from})"
        )));
    }
    host.set_visible_window(from, to, now_ms(clock));
    Ok(())
}

/// The proposals on offer, ordered by plugin and key.
pub fn list_proposals(host: &PluginHost) -> Vec<ProposalDto> {
    dtos(host.proposals())
}

/// Accepts a proposal: creates the item it describes (see the module docs).
///
/// With `actual`, the span is logged on the new item in the same undo step.
///
/// # Errors
///
/// `not_found` if the proposal is not on offer; `invalid` if the store
/// rejects the item or the actual.
pub fn accept_proposal(
    store: &mut Store,
    host: &PluginHost,
    clock: &dyn Clock,
    plugin: &str,
    key: &str,
    actual: Option<Span>,
) -> Result<AcceptedDto, ApiError> {
    accept(
        store,
        host,
        clock,
        plugin,
        key,
        ItemEditDto::default(),
        actual,
    )
}

/// Edits a proposal, which accepts it first: the item is created with `edit`
/// applied (see the module docs).
///
/// # Errors
///
/// As [`accept_proposal`]; `invalid` also for a negative start or duration. An
/// edit cannot change the type: the item always has the proposal's.
pub fn edit_proposal(
    store: &mut Store,
    host: &PluginHost,
    clock: &dyn Clock,
    plugin: &str,
    key: &str,
    edit: ItemEditDto,
    actual: Option<Span>,
) -> Result<AcceptedDto, ApiError> {
    accept(store, host, clock, plugin, key, edit, actual)
}

/// The shared body of [`accept_proposal`] and [`edit_proposal`]: `edit` is
/// empty for a plain accept.
fn accept(
    store: &mut Store,
    host: &PluginHost,
    clock: &dyn Clock,
    plugin: &str,
    key: &str,
    edit: ItemEditDto,
    actual: Option<Span>,
) -> Result<AcceptedDto, ApiError> {
    super::tools::recording(store, |store| {
        let cached = on_offer(host, plugin, key)?;
        let p = &cached.proposal;
        // Entries a plan field refers to may have been deleted since the plan.
        let info = host.registry().info(&cached.plugin)?;
        for field in &p.plan {
            check_value_refs(
                host,
                store,
                &info,
                Some(&p.type_id),
                &field.key,
                &field.value,
                None,
            )?;
        }
        let item = NewItem {
            type_id: p.type_id.clone(),
            title: edit.title.unwrap_or_else(|| p.title.clone()),
            date: p.date,
            start_min: edit.start_min.unwrap_or(p.planned.start),
            dur_min: edit
                .dur_min
                .unwrap_or_else(|| p.planned.end.saturating_sub(p.planned.start)),
            recur: None,
            until: None,
            source: Some(p.key.clone()),
        };
        let item_id = store.create_item_with_plan(&item, &cached.plugin, &p.plan, actual)?;
        let (diff, revision) = host.remove_proposal(plugin, key);
        host.on_change(&Change::item([p.type_id.clone()]), now_ms(clock));
        Ok(AcceptedDto {
            item_id,
            diff: diff.into(),
            revision,
            undo_step: None,
        })
    })
}

/// Dismisses a proposal: it leaves the cache now and does not come back.
///
/// A proposal of a plugin that is switched off is not on offer (switching a
/// plugin off takes its proposals away), but a screen that has not heard of it
/// yet may still show one. Dismissing that is not an error: the answer lists
/// it as `removed` so the screen drops it. Nothing is recorded, so the plugin
/// proposes it again when it is switched on.
///
/// # Errors
///
/// `not_found` if the plugin is unknown, or the proposal is not on offer and
/// the plugin is on.
pub fn dismiss_proposal(
    store: &mut Store,
    host: &PluginHost,
    clock: &dyn Clock,
    plugin: &str,
    key: &str,
) -> Result<DismissedDto, ApiError> {
    super::tools::recording(store, |store| {
        if !host.registry().status(plugin)?.enabled {
            // Switching off already took its proposals out of the cache, so there
            // is nothing to remove; the answer just tells the screen to drop it.
            let gone = ProposalDiff {
                removed: vec![ProposalRef {
                    plugin: plugin.to_owned(),
                    key: key.to_owned(),
                }],
                ..ProposalDiff::default()
            };
            return Ok(DismissedDto {
                diff: gone.into(),
                revision: host.revision(),
                undo_step: None,
            });
        }
        let cached = on_offer(host, plugin, key)?;
        let at = now_ms(clock);
        store.dismiss_proposal(plugin, key, i64::try_from(at).unwrap_or(i64::MAX))?;
        let (diff, revision) = host.remove_proposal(plugin, key);
        // Only standing proposals are visible to other plugins; a ghost's
        // dismissal needs no recompute (the cache is already right).
        if cached.proposal.mode == Mode::Standing {
            host.on_change(&Change::item([cached.proposal.type_id]), at);
        }
        Ok(DismissedDto {
            diff: diff.into(),
            revision,
            undo_step: None,
        })
    })
}

/// The proposal `(plugin, key)` if it is on offer.
fn on_offer(host: &PluginHost, plugin: &str, key: &str) -> Result<CachedProposal, ApiError> {
    host.proposal(plugin, key).ok_or_else(|| {
        ApiError::new(
            ErrorCode::NotFound,
            format!("plugin `{plugin}` has no proposal `{key}` on offer"),
        )
    })
}

/// The plugin field values of one occurrence of an item, per plugin, with a
/// day's value replacing the series-level one. With `day` `None`, only the
/// series-level values (no per-day overrides): the UI compares the two to
/// show which values a day overrides.
///
/// # Errors
///
/// `invalid` for a malformed date; `internal` if a stored value is corrupt.
pub fn plugin_fields(
    store: &Store,
    item_id: &str,
    day: Option<&str>,
) -> Result<Vec<PluginData>, ApiError> {
    match opt_date(day)? {
        Some(day) => Ok(store.fields_for(item_id, day)?),
        None => Ok(store.series_fields(item_id)?),
    }
}

/// The item with `item_id`, or `not_found`.
fn require_item(store: &Store, item_id: &str) -> Result<StoredItem, ApiError> {
    store
        .get_item(item_id)?
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, format!("no item with id `{item_id}`")))
}

/// The day and the phase of `slot`; a bad one is an `invalid` error. The
/// phase is never [`Phase::Both`].
fn parse_slot(slot: &FieldSlotDto) -> Result<(Option<Date>, Phase), ApiError> {
    Ok((
        opt_date(slot.date.as_deref())?,
        super::parse::phase(&slot.phase)?,
    ))
}

/// Writes a plugin field value on an item. The slot's `date` addresses one
/// occurrence of a series (`None` is the series-level value); its `phase` is
/// `"plan"` or `"actual"`. The value is checked against the plugin's manifest and the item
/// type, and stored under that plugin's namespace.
///
/// # Errors
///
/// `not_found` for an unknown item or plugin; `invalid` for a malformed date
/// or phase, a field the plugin does not declare for the item's type or
/// phase, a value that does not fit it, or an actual value on a series
/// without a `day` (an actual belongs to a day).
pub fn set_plugin_field(
    store: &mut Store,
    host: &PluginHost,
    clock: &dyn Clock,
    slot: &FieldSlotDto,
    value: FieldValue,
) -> Result<(), ApiError> {
    let (day, phase) = parse_slot(slot)?;
    let (item_id, plugin, key) = (
        slot.item_id.as_str(),
        slot.plugin.as_str(),
        slot.key.as_str(),
    );
    let item = require_item(store, item_id)?;
    let info = host.registry().info(plugin)?;
    let write = validate_field_write(&info, &item.type_id, key, phase, &value)?;
    // What the slot holds now: a reference it already has is left alone.
    let previous = stored_field(store, &item, day, write.plugin, key, phase)?;
    check_value_refs(
        host,
        store,
        &info,
        Some(&item.type_id),
        key,
        &write.value,
        previous.as_ref(),
    )?;
    ask_write_validator(host, clock, &write)?;
    store.set_field(
        item_id,
        day,
        write.plugin,
        write.key,
        write.phase,
        &write.value,
    )?;
    host.on_change(&Change::item([item.type_id]), now_ms(clock));
    Ok(())
}

/// Checks that the `ref`s in `value`, bound for the field `key` of `info` (of
/// the item type `type_id`, or a setting if `None`), name entries that exist
/// in an installed plugin's collection. `previous` is what the slot holds now:
/// a reference already in it is left alone, even if its entry is gone since
/// (D54). A field `info` does not declare is not this check's business.
///
/// # Errors
///
/// `invalid`, with the cell marked for a rows value, if an entry is missing
/// or its collection is not available.
pub(super) fn check_value_refs(
    host: &PluginHost,
    store: &Store,
    info: &Info,
    type_id: Option<&str>,
    key: &str,
    value: &FieldValue,
    previous: Option<&FieldValue>,
) -> Result<(), ApiError> {
    let Some((def, _)) = find_field(info, type_id, key) else {
        return Ok(());
    };
    let scope = RefScope::Registered(host.registry());
    check_refs(&def.kind, value, previous, scope, store)?;
    Ok(())
}

/// The value `plugin` stores in the slot `(item, day, key, phase)` a write
/// goes to, if any: a one-off's slot is its own day's.
pub(super) fn stored_field(
    store: &Store,
    item: &StoredItem,
    day: Option<diurna_core::Date>,
    plugin: &str,
    key: &str,
    phase: Phase,
) -> Result<Option<FieldValue>, ApiError> {
    let data = match (day, item.recur.is_none()) {
        (Some(day), _) => store.fields_for(&item.id, day)?,
        (None, true) => store.fields_for(&item.id, item.date)?,
        (None, false) => store.series_fields(&item.id)?,
    };
    let fields = data
        .into_iter()
        .filter(|d| d.plugin == plugin)
        .flat_map(|d| match phase {
            diurna_sdk::Phase::Actual => d.actual,
            _ => d.plan,
        });
    Ok(fields.into_iter().find(|f| f.key == key).map(|f| f.value))
}

/// Removes a plugin field value from an item: `day` addresses one occurrence
/// of a series (`None` is the series-level value), so clearing a day's value
/// brings the series value back. The field is checked against the plugin's
/// manifest and the item type like [`set_plugin_field`]. Clearing a value that
/// is not stored changes nothing (no recompute, no undo step); otherwise it is
/// one undo step.
///
/// # Errors
///
/// `not_found` for an unknown item or plugin; `invalid` for a malformed date
/// or phase, or a field the plugin does not declare for the item's type or
/// phase.
pub fn clear_plugin_field(
    store: &mut Store,
    host: &PluginHost,
    clock: &dyn Clock,
    slot: &FieldSlotDto,
) -> Result<(), ApiError> {
    let (day, phase) = parse_slot(slot)?;
    let (item_id, plugin, key) = (
        slot.item_id.as_str(),
        slot.plugin.as_str(),
        slot.key.as_str(),
    );
    let item = require_item(store, item_id)?;
    let info = host.registry().info(plugin)?;
    let clear = validate_field_clear(&info, &item.type_id, key, phase)?;
    // Clearing what is not stored changed nothing: no recompute (the store
    // left no undo step either).
    if store.clear_field(item_id, day, clear.plugin, clear.key, clear.phase)? {
        host.on_change(&Change::item([item.type_id]), now_ms(clock));
    }
    Ok(())
}

/// The stored settings of a plugin; settings never set are absent (the
/// plugin applies its own defaults).
///
/// # Errors
///
/// `not_found` for an unknown plugin.
pub fn plugin_settings(
    store: &Store,
    host: &PluginHost,
    plugin: &str,
) -> Result<Vec<Field>, ApiError> {
    host.registry().info(plugin)?;
    Ok(store.settings(plugin)?)
}

/// Writes a plugin setting, checked against the plugin's manifest and then by
/// the plugin's own `validate` hook (which is how `core-overhead` refuses
/// presets with blank or case-insensitively duplicate names).
///
/// # Errors
///
/// `not_found` for an unknown plugin; `invalid` for a setting the plugin does
/// not declare, a value that does not fit it, or one the plugin's validator
/// refuses (then with its problems).
pub fn set_plugin_setting(
    store: &mut Store,
    host: &PluginHost,
    clock: &dyn Clock,
    plugin: &str,
    key: &str,
    value: FieldValue,
) -> Result<(), ApiError> {
    let info = host.registry().info(plugin)?;
    let write = validate_setting_write(&info, key, &value)?;
    let previous = store
        .settings(write.plugin)?
        .into_iter()
        .find(|f| f.key == key)
        .map(|f| f.value);
    check_value_refs(
        host,
        store,
        &info,
        None,
        key,
        &write.value,
        previous.as_ref(),
    )?;
    ask_validator(
        host,
        clock,
        write.plugin,
        &Owner::Setting,
        write.key,
        &write.value,
    )?;
    store.set_setting(write.plugin, write.key, &write.value)?;
    host.on_change(&Change::settings(write.plugin), now_ms(clock));
    // Quick-add matches preset names without the store lock; refresh them
    // while this call still holds it.
    super::refresh_preset_names(store, host);
    Ok(())
}

/// Clears a plugin setting: the stored value goes and the setting is unset
/// again, so the plugin sees the default its manifest declares for it (or
/// none). One undo step. Clearing a setting that is not stored changes nothing
/// (no recompute, no undo step).
///
/// # Errors
///
/// `not_found` for an unknown plugin; `invalid` for a setting the plugin does
/// not declare.
pub fn clear_plugin_setting(
    store: &mut Store,
    host: &PluginHost,
    clock: &dyn Clock,
    plugin: &str,
    key: &str,
) -> Result<(), ApiError> {
    let info = host.registry().info(plugin)?;
    let clear = validate_setting_clear(&info, key)?;
    if store.clear_setting(clear.plugin, clear.key)? {
        host.on_change(&Change::settings(clear.plugin), now_ms(clock));
        super::refresh_preset_names(store, host);
    }
    Ok(())
}

/// Asks the plugin to validate `value` for its field `key` of `owner` (the
/// plugin's `validate` hook), after the host's own checks passed. A problem
/// refuses the write: the error names each one with its row and column.
/// A plugin that is off, paused or provides no `validate` hook is not asked;
/// one whose call fails refuses the write too, saying so, since its value
/// could not be checked.
pub(super) fn ask_validator(
    host: &PluginHost,
    clock: &dyn Clock,
    plugin: &str,
    owner: &Owner,
    key: &str,
    value: &FieldValue,
) -> Result<(), ApiError> {
    let field = Field::new(key, value.clone());
    match host
        .registry()
        .validate(plugin, now_ms(clock), owner, &field)?
    {
        Reply::Skipped => Ok(()),
        Reply::Done(problems) if problems.is_empty() => Ok(()),
        Reply::Done(problems) => Err(ApiError::invalid_with_problems(
            describe_problems(key, &problems),
            problems.iter().map(ProblemDto::from).collect(),
        )),
        Reply::Failed(error) => Err(ApiError::internal(format!(
            "plugin `{plugin}` could not check `{key}`: {error}"
        ))),
    }
}

/// [`ask_validator`] for a write that passed the host's checks: the plugin
/// that owns the field is asked about the field's key and value.
pub(super) fn ask_write_validator(
    host: &PluginHost,
    clock: &dyn Clock,
    write: &ValidatedWrite<'_>,
) -> Result<(), ApiError> {
    ask_validator(
        host,
        clock,
        write.plugin,
        &write.owner,
        write.key,
        &write.value,
    )
}

/// Asks the plugin to validate each of the `fields` of an entry of the
/// collection `owner` (the `validate` hook, once per field, in order) and
/// returns every problem found with the `field` it is about. A plugin that is
/// off, paused or provides no `validate` hook is not asked.
///
/// # Errors
///
/// `internal` if the plugin's call fails, since its values could not be checked.
pub(super) fn ask_validator_problems(
    host: &PluginHost,
    clock: &dyn Clock,
    plugin: &str,
    owner: &Owner,
    fields: &[Field],
) -> Result<Vec<ProblemDto>, ApiError> {
    let mut found = Vec::new();
    for field in fields {
        match host
            .registry()
            .validate(plugin, now_ms(clock), owner, field)?
        {
            Reply::Skipped => {}
            Reply::Done(problems) => found.extend(problems.iter().map(|p| ProblemDto {
                field: Some(field.key.clone()),
                ..ProblemDto::from(p)
            })),
            Reply::Failed(error) => {
                return Err(ApiError::internal(format!(
                    "plugin `{plugin}` could not check `{}`: {error}",
                    field.key
                )))
            }
        }
    }
    Ok(found)
}

/// The problems of a value in words: `key: message` for the value as a whole,
/// `key, row 2, column: message` for a cell (rows counted from 1 here).
fn describe_problems(key: &str, problems: &[Problem]) -> String {
    problems
        .iter()
        .map(|p| match (p.row, &p.column) {
            (Some(row), Some(column)) => {
                format!("{key}, row {}, {column}: {}", row + 1, p.message)
            }
            (Some(row), None) => format!("{key}, row {}: {}", row + 1, p.message),
            (None, Some(column)) => format!("{key}, {column}: {}", p.message),
            (None, None) => format!("{key}: {}", p.message),
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// Converts every element with its `From` impl (the DTO lists of an update).
pub(super) fn dtos<T, D: From<T>>(items: Vec<T>) -> Vec<D> {
    items.into_iter().map(Into::into).collect()
}

/// The plugins an update lists as `planned`: those whose proposals were
/// recomputed and those whose stats were, in that order, once each.
fn planned_or_summarized(mut planned: Vec<String>, summarized: Vec<String>) -> Vec<String> {
    for id in summarized {
        if !planned.contains(&id) {
            planned.push(id);
        }
    }
    planned
}

/// The event payload for a finished recompute (see [`PluginsUpdateDto`]).
pub fn plugins_update(host: &PluginHost, done: Recomputed) -> PluginsUpdateDto {
    let Recomputed {
        result,
        revision,
        stale,
    } = done;
    PluginsUpdateDto {
        revision,
        proposals: result.proposals.into(),
        planned: planned_or_summarized(result.planned, result.summarized),
        checked: result.checked,
        warnings: dtos(result.warnings),
        day_warnings: dtos(result.day_warnings),
        plugin_warnings: dtos(result.plugin_warnings),
        stats: dtos(result.stats),
        stale: dtos(stale),
        stale_timing: dtos(result.stale_timing),
        occupancy: result
            .occupancy_window
            .map(|window| OccupancyDto::new(window, result.occupancy)),
        plugins: list_plugins(host),
    }
}

/// Everything the frontend would have if it had seen every update so far, in
/// the shape of one: all proposals as `added`, every plugin `planned` and
/// `checked`. For a window that opens after the last event.
pub fn plugin_state(host: &PluginHost) -> PluginsUpdateDto {
    let (proposals, snapshot, revision) = host.state();
    let plugins = list_plugins(host);
    let ids: Vec<String> = plugins.iter().map(|p| p.id.clone()).collect();
    PluginsUpdateDto {
        revision,
        proposals: ProposalDiffDto {
            added: dtos(proposals),
            ..ProposalDiffDto::default()
        },
        planned: ids.clone(),
        checked: ids,
        warnings: dtos(snapshot.warnings),
        day_warnings: dtos(snapshot.day_warnings),
        plugin_warnings: dtos(snapshot.plugin_warnings),
        stats: dtos(snapshot.stats),
        stale: dtos(snapshot.stale),
        stale_timing: dtos(snapshot.stale_timing),
        occupancy: snapshot
            .occupancy
            .map(|(window, items)| OccupancyDto::new(window, items)),
        plugins,
    }
}
