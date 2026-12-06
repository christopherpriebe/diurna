//! The commands: what each one reads or writes, and what it prints.
//!
//! [`execute`] dispatches a parsed [`Command`] to the module that runs it:
//!
//! - `read`: `day`, `week`, `search` and `data-dir`, which only read, and `backup`,
//!   which reads the database and writes a copy of it elsewhere.
//! - `todos`: the `task` commands on the todo list.
//! - `add`: `add`, which reads a line as the app's quick-add does.
//! - `edit`, `retype`, `repeat` and `delete`: the commands that change
//!   an item (one-off or series).
//! - `undo`: `undo`.
//!
//! This file holds what several of them share: the [`Report`] every command
//! returns, the [`Context`] they run in, the JSON and text report builders,
//! date words, undo-step recording, picking an item by id prefix, and
//! starting the built-in plugins.

use std::path::Path;
use std::sync::Arc;

use diurna_api::dto::ItemDto;
use diurna_api::plugin_host::PluginHost;
use diurna_api::{self as api, ApiError, Clock, ErrorCode};
use diurna_core::quick::parse_date_word;
use diurna_core::Date;
use diurna_store::Store;

use crate::args::Command;
use crate::data;
use crate::error::CliError;
use crate::ids;
use crate::render;

mod add;
mod delete;
mod edit;
mod read;
mod repeat;
mod retype;
mod todos;
mod undo;

pub(crate) use edit::SERIES_WITH_DATE;

/// What a command did: the text for stdout, and the warnings for stderr.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Standard output, complete with its final newline.
    pub stdout: String,
    /// Standard error lines, without the `warning: ` prefix. Empty with
    /// `--json`: the warnings are in the object.
    pub warnings: Vec<String>,
    /// The undo step a text-mode write recorded, for the hint on a terminal's
    /// stderr (D126); `None` for a read, a write that changed nothing and
    /// every `--json` result (which carries `undo_step` itself).
    pub undo_step: Option<i64>,
}

impl Report {
    /// This report with the undo step the command recorded.
    fn with_undo_step(mut self, step: Option<i64>) -> Self {
        self.undo_step = step;
        self
    }
}

/// What a command needs besides its arguments.
pub struct Context<'a> {
    /// The data folder.
    pub dir: &'a Path,
    /// The clock ("today" and the time of day).
    pub clock: Arc<dyn Clock>,
    /// `--json`: print one JSON object.
    pub json: bool,
}

/// Runs `command` (not `Help` or `Version`, which print text that needs no
/// folder).
///
/// # Errors
///
/// Whatever the command fails with; see [`CliError`].
pub fn execute(command: &Command, ctx: &Context<'_>) -> Result<Report, CliError> {
    match command {
        Command::Help | Command::Version => Ok(Report::default()),
        Command::Day(word) => read::day(ctx, word.as_deref()),
        Command::Week(word) => read::week(ctx, word.as_deref()),
        Command::TaskList { all } => todos::task_list(ctx, *all),
        Command::TaskAdd(text) => todos::task_add(ctx, text),
        Command::TaskAddLines(lines) => todos::task_add_lines(ctx, lines),
        Command::TaskEdit { id, text, clear } => todos::task_edit(ctx, id, text, *clear),
        Command::TaskDelete(id) => todos::task_delete(ctx, id),
        Command::TaskMove { id, to } => todos::task_move(ctx, id, to),
        Command::TaskLink { id, item, date } => todos::task_link(ctx, id, item, date.as_deref()),
        Command::TaskUnlink(id) => todos::task_unlink(ctx, id),
        Command::Search(query) => read::search(ctx, query),
        Command::TaskDone(id) => todos::task_set_done(ctx, id, true),
        Command::TaskReopen(id) => todos::task_set_done(ctx, id, false),
        Command::Delete { id, date, series } => delete::delete(ctx, id, date.as_deref(), *series),
        Command::Edit { id, words, series } => edit::edit(ctx, id, words, *series, false),
        Command::EditFollowing { id, words } => edit::edit(ctx, id, words, false, true),
        Command::Type {
            id,
            ty,
            date,
            series,
            following,
        } => retype::retype(ctx, id, ty, date.as_deref(), *series, *following),
        Command::Repeat { id, rule, date } => repeat::repeat(ctx, id, *rule, date.as_deref()),
        Command::RepeatUntil { id, end } => repeat::repeat_until(ctx, id, end),
        Command::AddLines { dry_run, lines } => add::add_lines(ctx, lines, *dry_run),
        Command::Add { dry_run, line } => add::add(ctx, line, *dry_run),
        Command::Undo(step) => undo::undo(ctx, *step),
        Command::DataDir => read::data_dir(ctx),
        Command::Backup(path) => read::backup(ctx, path.as_deref()),
    }
}

/// One JSON object and a newline.
fn json_report(value: &serde_json::Value) -> Result<Report, CliError> {
    let mut stdout = serde_json::to_string(value)
        .map_err(|e| CliError::Internal(format!("cannot write JSON: {e}")))?;
    stdout.push('\n');
    Ok(Report {
        stdout,
        warnings: Vec::new(),
        undo_step: None,
    })
}

fn text_report(stdout: String, warnings: Vec<String>) -> Report {
    Report {
        stdout,
        warnings,
        undo_step: None,
    }
}

/// The date a word names: `yesterday` here, the rest as the quick-add parser
/// reads them. `None` is today.
pub fn date_of(word: Option<&str>, today: Date) -> Result<Date, CliError> {
    let Some(word) = word else {
        return Ok(today);
    };
    let lower = word.to_lowercase();
    if lower == "yesterday" {
        return today
            .add_days(-1)
            .map_err(|e| CliError::Usage(format!("cannot read {word} as a date: {e}")));
    }
    parse_date_word(&lower, today).ok_or_else(|| {
        CliError::Usage(format!(
            "cannot read {word} as a date (try today, tomorrow, yesterday, a weekday, M/D or YYYY-MM-DD)"
        ))
    })
}

fn today(ctx: &Context<'_>) -> Result<Date, CliError> {
    Ok(ctx.clock.today()?)
}

/// Runs `change` and returns its result with the undo step it recorded: the
/// step the store committed on this connection
/// ([`Store::committed_step`]), else `None` (a change that recorded
/// nothing offers no undo). `api::recording` does this for the results that
/// carry a step; the calls that return nothing need it here. It is not "the
/// newest step in the file": as a guest the CLI writes beside the running app
/// (D127), whose commit can land between the change and a later read.
fn recording<T>(
    store: &mut Store,
    change: impl FnOnce(&mut Store) -> Result<T, ApiError>,
) -> Result<(T, Option<i64>), CliError> {
    store.forget_committed_step();
    let result = change(store)?;
    Ok((result, store.committed_step()))
}

/// The one item whose id starts with `prefix` (normalized by
/// [`ids::normalize`]); `given` is what the user typed, for the messages.
fn pick_item(store: &Store, given: &str, prefix: &str) -> Result<ItemDto, CliError> {
    let mut found: Vec<ItemDto> = api::items_with_id_prefix(store, prefix)?;
    let matches = found
        .iter()
        .map(|i| {
            (
                i.id.clone(),
                format!("{} ({})", i.title, render::date_short(i.date)),
            )
        })
        .collect();
    let id = ids::pick(given, "item", matches)?;
    found
        .iter()
        .position(|i| i.id == id)
        .map(|at| found.swap_remove(at))
        .ok_or_else(|| CliError::Internal(format!("the item {id} vanished")))
}

/// The `not_an_occurrence` error for a one-off asked about another day than
/// its own.
fn wrong_day(item: &ItemDto, day: Date) -> CliError {
    CliError::Api(ApiError::new(
        ErrorCode::NotAnOccurrence,
        format!(
            "{} is on {}, not on {day}",
            item.title,
            render::date_long(item.date)
        ),
    ))
}

/// The built-in plugins over `store`, as the app starts them but without
/// loading the plugins folder (D105). `upgrade` runs the plugins' upgrade of
/// stored values, which writes, so a read-only caller does not.
fn host_for(ctx: &Context<'_>, store: &mut Store, upgrade: bool) -> Result<PluginHost, CliError> {
    let host = api::builtin_host(
        store,
        Arc::clone(&ctx.clock),
        Some(data::plugins_dir(ctx.dir)),
    )
    .map_err(|e| CliError::Internal(format!("cannot start the built-in plugins: {e}")))?;
    if upgrade {
        api::upgrade_registered(store, &host, ctx.clock.as_ref());
    }
    api::refresh_preset_names(store, &host);
    Ok(host)
}

/// The built-in plugins over a store open for writing. The only writer
/// upgrades the plugins' stored values, as the app does at start; a guest of
/// the running app (D127) leaves that to it and refuses instead when the app is
/// a different build, since what it reads (the line of `add` and `edit`, the
/// types `type` resolves) would go through plugins that upgrade the data
/// differently. `action` names the command in that refusal.
fn host_for_writer(
    ctx: &Context<'_>,
    writable: &mut data::Writable,
    action: &'static str,
) -> Result<PluginHost, CliError> {
    let guest = writable.is_guest();
    let host = host_for(ctx, &mut writable.store, !guest)?;
    if guest {
        data::require_same_build(ctx.dir, &writable.store, &host, action)?;
    }
    Ok(host)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_connections() -> (tempfile::TempDir, Store, Store) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("diurna.sqlite");
        let mine = Store::open(&path).unwrap();
        let theirs = Store::open(&path).unwrap();
        (dir, mine, theirs)
    }

    #[test]
    fn recording_names_this_connections_step_when_the_app_commits_after_it() {
        let (_dir, mut mine, mut theirs) = two_connections();
        let mut my_step = None;
        let ((), step) = recording(&mut mine, |store| {
            store.add_todo("Mine")?;
            my_step = store.next_undo()?.map(|s| s.id);
            // The running app commits between the change and the read of its
            // step (D127: the CLI writes beside it).
            theirs.add_todo("Theirs")?;
            Ok(())
        })
        .unwrap();
        let their_step = theirs.next_undo().unwrap().unwrap().id;
        assert_ne!(my_step, Some(their_step));
        assert_eq!(step, my_step);
    }

    #[test]
    fn recording_gives_no_step_for_a_change_that_recorded_none_even_if_the_app_committed() {
        let (_dir, mut mine, mut theirs) = two_connections();
        mine.add_todo("Earlier").unwrap();
        let ((), step) = recording(&mut mine, |_| {
            theirs.add_todo("Theirs")?;
            Ok(())
        })
        .unwrap();
        assert_eq!(step, None);
    }
}
