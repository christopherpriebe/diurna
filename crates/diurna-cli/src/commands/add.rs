//! `add`: reads a line as the app's quick-add does and adds it (or, with
//! `--dry-run`, only says what it would add).

use diurna_api::dto::{QuickReadingDto, SlashCommandDto};
use diurna_api::plugin_host::PluginHost;
use diurna_api::{self as api, Clock};
use diurna_core::slash;
use diurna_store::Store;
use serde_json::json;

use crate::data;
use crate::error::CliError;
use crate::input::Numbered;
use crate::render;

use super::{host_for, host_for_writer, json_report, text_report, Context, Report};

/// The refusal for a line whose first word is a slash command the command
/// line does not have, if it is one: a reserved name (D118) is refused as
/// reserved, any other as a command of a plugin that is not loaded. `commands`
/// are the commands of the built-in plugins.
fn refused_slash(line: &str, commands: &[SlashCommandDto]) -> Option<String> {
    let first = line.split_whitespace().next()?;
    let name = first.strip_prefix('/')?.to_lowercase();
    let name = name.strip_suffix(',').unwrap_or(&name);
    // A lone `/` is plain text, as in the app.
    if name.is_empty() {
        return None;
    }
    let known = commands
        .iter()
        .any(|c| c.name == name || c.aliases.iter().any(|a| a == name));
    if known {
        return None;
    }
    // A reserved name is no plugin's, so it is not a missing plugin command (D118).
    if slash::RESERVED_LATER.contains(&name) {
        return Some(format!(
            "/{name} is reserved for a later command and does nothing yet"
        ));
    }
    Some(format!(
        "/{name} is not a command of the built-in plugins; the command line does not load the plugins folder"
    ))
}

/// Reads `line` as the app's quick-add does and returns its best reading.
fn read_line(
    store: &Store,
    host: &PluginHost,
    clock: &dyn Clock,
    line: &str,
) -> Result<QuickReadingDto, CliError> {
    if let Some(refusal) = refused_slash(line, &api::slash_commands(host)) {
        return Err(CliError::Refused(refusal));
    }
    let today = clock.today()?;
    let mut readings = api::parse_readings(store, host, clock, line, &today.to_string())?;
    if readings.is_empty() {
        return Err(CliError::Api(api::ApiError::invalid(format!(
            "nothing to add from `{line}`"
        ))));
    }
    Ok(readings.swap_remove(0))
}

pub(super) fn add(ctx: &Context<'_>, line: &str, dry_run: bool) -> Result<Report, CliError> {
    if dry_run {
        // Read-only on the database that is there; with none, nothing at all.
        let mut store = if data::database_exists(ctx.dir) {
            data::open_read(ctx.dir)?
        } else {
            Store::open_in_memory()?
        };
        let host = host_for(ctx, &mut store, false)?;
        let reading = read_line(&store, &host, ctx.clock.as_ref(), line)?;
        if ctx.json {
            return json_report(&json!({
                "reading": reading,
                "added": null,
                "id": null,
                "undo_step": null,
                "warnings": reading.warnings,
            }));
        }
        let stdout = format!("Would add {}\n", render::reading_summary(&reading));
        return Ok(text_report(stdout, reading.warnings));
    }
    let mut writable = data::open_write(ctx.dir, true)?;
    let host = host_for_writer(ctx, &mut writable, "add")?;
    let reading = read_line(&writable.store, &host, ctx.clock.as_ref(), line)?;
    let added = api::quick_add(
        &mut writable.store,
        &host,
        ctx.clock.as_ref(),
        reading.clone(),
    )?;
    let mut warnings = reading.warnings.clone();
    for warning in &added.warnings {
        if !warnings.contains(warning) {
            warnings.push(warning.clone());
        }
    }
    if ctx.json {
        // `added` and `reading` as before; the keys every write result has on top.
        return json_report(&json!({
            "reading": reading,
            "added": added,
            "id": added.id,
            "undo_step": added.undo_step,
            "warnings": warnings,
        }));
    }
    let stdout = format!("Added {}\n", render::reading_summary(&reading));
    Ok(text_report(stdout, warnings).with_undo_step(added.undo_step))
}

/// One line of `--lines` that was read and checked.
struct Planned {
    number: usize,
    reading: QuickReadingDto,
    todo: bool,
    warnings: Vec<String>,
}

/// Reads and checks every line in order, writing nothing. The first that fails
/// stops the run with its number in the message.
fn plan_lines(
    store: &Store,
    host: &PluginHost,
    clock: &dyn Clock,
    lines: &[Numbered],
) -> Result<(Vec<Planned>, Vec<api::PlannedAdd>), CliError> {
    let mut shown = Vec::with_capacity(lines.len());
    let mut plans = Vec::with_capacity(lines.len());
    for Numbered { number, text } in lines {
        let reading = read_line(store, host, clock, text).map_err(|e| e.on_line(*number))?;
        let plan = api::plan_quick_add(store, host, clock, reading.clone())
            .map_err(|e| CliError::from(e).on_line(*number))?;
        shown.push(Planned {
            number: *number,
            reading,
            todo: plan.is_todo(),
            warnings: plan.warnings().to_vec(),
        });
        plans.push(plan);
    }
    Ok((shown, plans))
}

/// `add --lines -`: every line is read and checked first, and only if all of
/// them pass are they written, in one undo step (D121). With `--dry-run`
/// nothing is written.
pub(super) fn add_lines(
    ctx: &Context<'_>,
    lines: &[Numbered],
    dry_run: bool,
) -> Result<Report, CliError> {
    if dry_run {
        let mut store = if data::database_exists(ctx.dir) {
            data::open_read(ctx.dir)?
        } else {
            Store::open_in_memory()?
        };
        let host = host_for(ctx, &mut store, false)?;
        let (shown, _) = plan_lines(&store, &host, ctx.clock.as_ref(), lines)?;
        return lines_report(ctx, &shown, None);
    }
    let mut writable = data::open_write(ctx.dir, true)?;
    let host = host_for_writer(ctx, &mut writable, "add")?;
    let (shown, plans) = plan_lines(&writable.store, &host, ctx.clock.as_ref(), lines)?;
    let added = api::add_planned(&mut writable.store, Some(&host), ctx.clock.as_ref(), plans)?;
    lines_report(ctx, &shown, Some(&added))
}

/// What `add --lines -` printed: one line per input line.
fn lines_report(
    ctx: &Context<'_>,
    shown: &[Planned],
    added: Option<&api::dto::AddedManyDto>,
) -> Result<Report, CliError> {
    if ctx.json {
        let entries: Vec<_> = shown
            .iter()
            .enumerate()
            .map(|(at, line)| {
                json!({
                    "line": line.number,
                    "kind": if line.todo { "todo" } else { "item" },
                    "reading": line.reading,
                    "id": added.and_then(|a| a.ids.get(at)),
                    "warnings": line.warnings,
                })
            })
            .collect();
        return json_report(
            &json!({"added": entries, "undo_step": added.and_then(|a| a.undo_step)}),
        );
    }
    let verb = if added.is_some() {
        "Added"
    } else {
        "Would add"
    };
    let mut stdout = String::new();
    let mut warnings = Vec::new();
    for line in shown {
        stdout.push_str(&format!(
            "{verb} {}\n",
            render::reading_summary(&line.reading)
        ));
        warnings.extend(
            line.warnings
                .iter()
                .map(|w| format!("line {}: {w}", line.number)),
        );
    }
    Ok(text_report(stdout, warnings).with_undo_step(added.and_then(|a| a.undo_step)))
}
