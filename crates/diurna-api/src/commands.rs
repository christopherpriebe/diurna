//! Plugin commands: `preview_command` and `run_command` (D55).
//!
//! A command is one pure `prepare` call of the plugin. The palette asks for a
//! **preview**, which builds the plugin's context (as its `plan` context plus
//! the selected item), calls `prepare`, checks the edits it returns against
//! the store as far as it can without writing, and answers with the summary,
//! the details and a **token**. **Run** applies the edits as one store
//! transaction and one undo step labelled with the command's label.
//!
//! # The token
//!
//! The token fingerprints what a preview saw: the plugin set (an epoch that
//! changes when a plugin is registered, replaced, removed or switched on or
//! off), the host's revision (which a recompute, or an accepted or dismissed
//! proposal, bumps: the plugins' output has changed), the store's change
//! counter (`total_changes` of the connection, which moves on every write,
//! undo included), SQLite's `data_version` (which moves when another process
//! commits, so a write from the command line invalidates a preview, D106) and
//! today's date. The minute of the day is not part of it.
//! `run_command` applies the remembered preview when the token it is given is
//! the current one and the preview is still held; otherwise it asks the plugin
//! again and applies that answer, and says so (`rerun`). The check and the
//! write are not one transaction: the store lock only keeps this process's
//! own writers apart, and since D127 the command line, another process, can
//! commit between them. What was planned can therefore be stale by the time it
//! is written; the store re-checks inside the write's transaction that the
//! items and entries the edits name exist, `unique` and the entry limit, and
//! refuses the whole command if they fail. A change by the other process that
//! violates none of those (an edited field, say) is overwritten by the edit
//! as planned, as any write after a read is.
//!
//! # Checks
//!
//! The runtime already validated the edits as a whole against the manifest
//! (`diurna_host::validate::prepared`: namespace, shape, limits). Then
//! `edit_plan` checks each edit like the matching app write, against the
//! store (the registration-time `upgrade` command shares it, D56): `ref`s name
//! entries that exist (judged against the value being replaced, D54, and
//! counting the entries earlier edits of the same command put or delete), the
//! plugin's `validate` hook is asked for every field and setting value and
//! every entry, and a created item goes through the checks of an accepted
//! proposal, with D52's night filing. The store then enforces `unique`, the
//! entry limit and the existence of items and entries inside the transaction.
//! Any failure refuses the whole command, naming the edit.
//!
//! The per-edit lookups of the runtime's pass (the target item, the validated
//! write) are repeated here instead of handed over: the validated forms borrow
//! from the plugin's `Info`, and a kept preview must be checked again anyway,
//! since the store may have changed since it was made.

use diurna_core::Date;
use diurna_host::{CommandContext, ContextBuilder, ContextError, Reply};
use diurna_sdk::{CommandDef, CommandTarget, Invocation, Prepared, UPGRADE_COMMAND};
use diurna_store::Store;

use super::clock::Clock;
use super::dto::{CommandPreviewDto, CommandRunDto, CommandTargetDto};
use super::edit_plan::{apply_edits, plan_edits};
use super::error::{ApiError, ErrorCode};
use super::parse::date;
use crate::plugin_host::{moment, now_ms, PluginHost, PreviewKey};

/// What a preview or run works on: the key to remember a preview under, the
/// invocation to send the plugin and the command's definition.
struct Prepare {
    key: PreviewKey,
    inv: Invocation,
    def: CommandDef,
}

/// The store's data fingerprint, see the module docs.
///
/// # Errors
///
/// `internal` if SQLite cannot report the data version.
fn token(store: &Store, host: &PluginHost, today: Date) -> Result<String, ApiError> {
    Ok(format!(
        "{}.{}.{}.{}.{today}",
        host.plugins_epoch(),
        host.revision(),
        store.change_counter(),
        store.data_version()?
    ))
}

/// What a command acts on, once checked against the command's declared
/// target.
struct Resolved {
    /// The stored id and the date of the occurrence, for a command on an item.
    item: Option<(String, Date)>,
    /// The day, for a command on a day.
    day: Option<Date>,
}

/// Checks `target` against what the command `def` acts on.
///
/// # Errors
///
/// `invalid` if the target lacks the item or the day the command needs, or
/// holds a date that is not one.
fn resolve_target(
    def: &CommandDef,
    target: Option<CommandTargetDto>,
) -> Result<Resolved, ApiError> {
    let missing =
        |what: &str| ApiError::invalid(format!("the command `{}` needs {what}", def.label));
    let target = target.unwrap_or(CommandTargetDto {
        item_id: None,
        date: None,
    });
    Ok(match def.target {
        CommandTarget::None => Resolved {
            item: None,
            day: None,
        },
        CommandTarget::Day => Resolved {
            item: None,
            day: Some(date(
                target.date.as_deref().ok_or_else(|| missing("a day"))?,
            )?),
        },
        CommandTarget::Item => {
            let id = target.item_id.ok_or_else(|| missing("an item"))?;
            let day = date(target.date.as_deref().ok_or_else(|| missing("an item"))?)?;
            Resolved {
                item: Some((id, day)),
                day: None,
            }
        }
    })
}

/// The command `command` of plugin `plugin` with its target resolved, and the
/// invocation for it.
fn build(
    store: &Store,
    host: &PluginHost,
    clock: &dyn Clock,
    plugin: &str,
    command: &str,
    target: Option<CommandTargetDto>,
) -> Result<Prepare, ApiError> {
    let def = host
        .registry()
        .info(plugin)?
        .commands
        .into_iter()
        .find(|c| c.id == command)
        .ok_or_else(|| {
            ApiError::new(
                ErrorCode::NotFound,
                format!("plugin `{plugin}` has no command `{command}`"),
            )
        })?;
    let Resolved { item, day } = resolve_target(&def, target)?;
    let builder = ContextBuilder::new(host.registry(), store);
    let built = if command == UPGRADE_COMMAND {
        // A palette re-run of the migration reaches the old sessions too (D56).
        builder
            .migration_context(moment(clock)?, &host.offered(), plugin)
            .map(|context| CommandContext {
                context,
                item: None,
            })
    } else {
        builder.command_context(
            moment(clock)?,
            &host.offered(),
            plugin,
            item.as_ref().map(|(id, day)| (id.as_str(), *day)),
        )
    }
    .map_err(|e| match e {
        ContextError::NoSuchItem { .. } => ApiError::new(ErrorCode::NotFound, e.to_string()),
        other => ApiError::internal(other.to_string()),
    })?;
    let key = PreviewKey {
        plugin: plugin.to_owned(),
        command: command.to_owned(),
        date: item
            .as_ref()
            .map(|(_, day)| day)
            .or(day.as_ref())
            .map(Date::to_string),
        item_id: item.map(|(id, _)| id),
    };
    Ok(Prepare {
        key,
        inv: Invocation {
            command: command.to_owned(),
            item: built.item,
            day,
            ctx: built.context,
        },
        def,
    })
}

/// Asks the plugin to prepare the command. A refusal of the plugin is
/// `invalid` with its message; a failed call or invalid edits are `internal`
/// (the plugin's fault, in its log); a plugin that is off or paused is
/// `invalid`. The reserved `upgrade` command is a migration call and runs
/// under the migration budget (D38, D56), whose failure does not count
/// towards pausing the plugin.
fn prepare(
    host: &PluginHost,
    clock: &dyn Clock,
    plugin: &str,
    work: &Prepare,
) -> Result<Prepared, ApiError> {
    let registry = host.registry();
    let reply = if work.inv.command == UPGRADE_COMMAND {
        registry.prepare_migration(plugin, now_ms(clock), &work.inv)?
    } else {
        registry.prepare(plugin, now_ms(clock), &work.inv)?
    };
    match reply {
        Reply::Done(Ok(prepared)) => Ok(prepared),
        Reply::Done(Err(message)) => Err(ApiError::invalid(message)),
        Reply::Skipped => Err(ApiError::invalid(format!(
            "plugin `{plugin}` is off, paused or has no commands"
        ))),
        Reply::Failed(error) => Err(ApiError::internal(format!(
            "plugin `{plugin}` could not run `{}`: {error}",
            work.def.label
        ))),
    }
}

/// What the command `command` of `plugin` would do, for the palette. Nothing
/// is written. See the module docs for the token.
///
/// The edits are checked against the store as far as can be done without
/// writing, so a command that cannot run is refused here.
///
/// # Errors
///
/// `not_found` for an unknown plugin, command, item or day; `invalid` if the
/// target does not fit the command, the plugin declines (its message), or an
/// edit is refused; `internal` if the plugin's call fails or returns edits
/// outside its namespace.
pub fn preview_command(
    store: &Store,
    host: &PluginHost,
    clock: &dyn Clock,
    plugin: &str,
    command: &str,
    target: Option<CommandTargetDto>,
) -> Result<CommandPreviewDto, ApiError> {
    let work = build(store, host, clock, plugin, command, target)?;
    let prepared = prepare(host, clock, plugin, &work)?;
    plan_edits(
        store,
        host,
        clock,
        plugin,
        &work.inv,
        &prepared,
        command == UPGRADE_COMMAND,
    )?;
    let token = token(store, host, clock.today()?)?;
    let dto = CommandPreviewDto {
        summary: prepared.summary.clone(),
        details: prepared.details.clone(),
        edits: prepared.edits.len(),
        token: token.clone(),
    };
    host.remember_preview(work.key, token, prepared);
    Ok(dto)
}

/// Runs the command: applies its edits as one undo step labelled with the
/// command's label, and reports the change to the scheduler. If `token_seen`
/// is not the current token or no preview is held, the plugin is asked again
/// and what it answers now is applied (`rerun`, see the module docs).
///
/// # Errors
///
/// As [`preview_command`]; also `invalid` for an edit the store refuses (a
/// repeated `unique` value, a full collection) and `not_found` for an item or
/// entry that is gone. The error names the edit (`edit n: ...`) when one is to
/// blame. Nothing is written then.
pub fn run_command(
    store: &mut Store,
    host: &PluginHost,
    clock: &dyn Clock,
    plugin: &str,
    command: &str,
    target: Option<CommandTargetDto>,
    token_seen: &str,
) -> Result<CommandRunDto, ApiError> {
    super::tools::recording(store, |store| {
        let work = build(store, host, clock, plugin, command, target)?;
        let current = token(store, host, clock.today()?)?;
        // The kept preview, if the data is as it was when it was made.
        let held = (token_seen == current)
            .then(|| host.recall_preview(&work.key, &current))
            .flatten();
        let rerun = held.is_none();
        let prepared = match held {
            Some(prepared) => prepared,
            None => prepare(host, clock, plugin, &work)?,
        };
        let planned = plan_edits(
            store,
            host,
            clock,
            plugin,
            &work.inv,
            &prepared,
            command == UPGRADE_COMMAND,
        )?;
        let edits = planned.edits.len();
        apply_edits(store, host, &work.def.label, &planned)?;
        planned.report(store, host, plugin, now_ms(clock));
        Ok(CommandRunDto {
            summary: prepared.summary,
            details: prepared.details,
            edits,
            rerun,
            undo_step: None,
        })
    })
}
