//! The `task` commands: list, add, edit, done/reopen, move, link/unlink and
//! delete on the todo list.

use diurna_api as api;
use diurna_api::dto::{TaskFieldsDto, TodoDto};
use diurna_core::tasks::parse_task_line;
use serde_json::json;

use crate::args::{Clear, MoveTo};
use crate::data;
use crate::error::CliError;
use crate::ids;
use crate::input::Numbered;
use crate::render;

use super::{date_of, json_report, pick_item, recording, text_report, today, Context, Report};

pub(super) fn task_list(ctx: &Context<'_>, all: bool) -> Result<Report, CliError> {
    let store = data::open_read(ctx.dir)?;
    let todos: Vec<TodoDto> = api::list_todos(&store)?;
    if ctx.json {
        let shown: Vec<&TodoDto> = todos.iter().filter(|t| all || !t.done).collect();
        return json_report(&json!({"todos": shown}));
    }
    Ok(text_report(render::todo_tree(&todos, all), Vec::new()))
}

pub(super) fn task_add(ctx: &Context<'_>, text: &str) -> Result<Report, CliError> {
    let mut writable = data::open_write(ctx.dir, true)?;
    let added = api::add_task_line(&mut writable.store, ctx.clock.as_ref(), text, None, None)?;
    if ctx.json {
        return json_report(&json!(added));
    }
    // The line the store kept: the text without the words that became fields.
    let todo = api::list_todos(&writable.store)?
        .into_iter()
        .find(|t| t.id == added.id);
    let stdout = match todo {
        Some(todo) => format!("{}\n", render::added_todo(&todo)),
        None => format!("Added todo: {text}\n"),
    };
    Ok(text_report(stdout, added.warnings).with_undo_step(added.undo_step))
}

/// `task add --lines -`: every line is read as a task line and checked first,
/// and only if all of them pass are they written, in one undo step (D121). The
/// lines are checked before the folder is opened, so a bad one creates nothing
/// and is reported even while the app holds the folder; no plugins start, as
/// for a single `task add`.
pub(super) fn task_add_lines(ctx: &Context<'_>, lines: &[Numbered]) -> Result<Report, CliError> {
    let mut plans = Vec::with_capacity(lines.len());
    for Numbered { number, text } in lines {
        plans.push(
            api::plan_task_line(ctx.clock.as_ref(), text)
                .map_err(|e| CliError::from(e).on_line(*number))?,
        );
    }
    let mut writable = data::open_write(ctx.dir, true)?;
    let warnings: Vec<Vec<String>> = plans.iter().map(|p| p.warnings().to_vec()).collect();
    let added = api::add_planned(&mut writable.store, None, ctx.clock.as_ref(), plans)?;
    if ctx.json {
        let entries: Vec<_> = lines
            .iter()
            .zip(&added.ids)
            .zip(&warnings)
            .map(|((line, id), warnings)| {
                json!({"line": line.number, "id": id, "warnings": warnings})
            })
            .collect();
        return json_report(&json!({"added": entries, "undo_step": added.undo_step}));
    }
    let todos = api::list_todos(&writable.store)?;
    let mut stdout = String::new();
    let mut shown_warnings = Vec::new();
    for ((line, id), warnings) in lines.iter().zip(&added.ids).zip(&warnings) {
        match todos.iter().find(|t| &t.id == id) {
            Some(todo) => stdout.push_str(&format!("{}\n", render::added_todo(todo))),
            None => stdout.push_str(&format!("Added todo: {}\n", line.text)),
        }
        shown_warnings.extend(
            warnings
                .iter()
                .map(|w| format!("line {}: {w}", line.number)),
        );
    }
    Ok(text_report(stdout, shown_warnings).with_undo_step(added.undo_step))
}

/// The one todo among `todos` whose id starts with `prefix` (normalized by
/// [`ids::normalize`]); `given` is what the user typed, for the messages.
fn pick_todo<'a>(todos: &'a [TodoDto], given: &str, prefix: &str) -> Result<&'a TodoDto, CliError> {
    let matches = todos
        .iter()
        .filter(|t| ids::starts_with(&t.id, prefix))
        .map(|t| (t.id.clone(), t.text.clone()))
        .collect();
    let id = ids::pick(given, "todo", matches)?;
    todos
        .iter()
        .find(|t| t.id == id)
        .ok_or_else(|| CliError::Internal(format!("the todo {id} vanished")))
}

/// Reads `text` as a task line and applies it to the todo `given` names: the
/// text of the line replaces the todo's, and a due date, priority or estimate
/// replaces the todo's only if the line states one; the others stay, unless
/// `clear` asks for them gone. A line that leaves the todo as it is is not
/// written: no undo step, and the output says so.
pub(super) fn task_edit(
    ctx: &Context<'_>,
    given: &str,
    text: &str,
    clear: Clear,
) -> Result<Report, CliError> {
    let prefix = ids::normalize(given)?;
    let line = parse_task_line(text, today(ctx)?);
    for (asked, stated, flag, what) in [
        (
            clear.due,
            line.fields.due.is_some(),
            "--no-due",
            "a due date",
        ),
        (
            clear.priority,
            line.fields.priority.is_some(),
            "--no-priority",
            "a priority",
        ),
        (
            clear.estimate,
            line.fields.estimate_min.is_some(),
            "--no-estimate",
            "an estimate",
        ),
    ] {
        if asked && stated {
            return Err(CliError::Usage(format!(
                "{flag} contradicts {what} in the line"
            )));
        }
    }
    let mut writable = data::open_write(ctx.dir, false)?;
    let todos = api::list_todos(&writable.store)?;
    let todo = pick_todo(&todos, given, &prefix)?;
    let fields = TaskFieldsDto {
        text: line.fields.text.clone(),
        due: if clear.due {
            None
        } else {
            line.fields
                .due
                .map(|d| d.to_string())
                .or(todo.due.map(|d| d.to_string()))
        },
        priority: if clear.priority {
            None
        } else {
            line.fields
                .priority
                .map(|p| p.to_string())
                .or_else(|| todo.priority.clone())
        },
        estimate_min: if clear.estimate {
            None
        } else {
            line.fields.estimate_min.or(todo.estimate_min)
        },
    };
    let unchanged = fields.text == todo.text
        && fields.due == todo.due.map(|d| d.to_string())
        && fields.priority == todo.priority
        && fields.estimate_min == todo.estimate_min;
    let id = todo.id.clone();
    let undo_step = if unchanged {
        None
    } else {
        let ((), step) = recording(&mut writable.store, |store| {
            api::update_task(store, &id, fields)
        })?;
        step
    };
    let edited = api::list_todos(&writable.store)?
        .into_iter()
        .find(|t| t.id == id)
        .ok_or_else(|| CliError::Internal(format!("the todo {id} vanished")))?;
    if ctx.json {
        return json_report(&json!({
            "todo": edited,
            "changed": !unchanged,
            "undo_step": undo_step,
            "warnings": line.warnings,
        }));
    }
    let verb = if unchanged { "Unchanged" } else { "Edited" };
    let stdout = format!("{verb}: {}\n", render::todo_text(&edited));
    Ok(text_report(stdout, line.warnings).with_undo_step(undo_step))
}

/// Deletes the todo `given` names with every part below it, as one undo
/// step.
pub(super) fn task_delete(ctx: &Context<'_>, given: &str) -> Result<Report, CliError> {
    let prefix = ids::normalize(given)?;
    let mut writable = data::open_write(ctx.dir, false)?;
    let todos = api::list_todos(&writable.store)?;
    let todo = pick_todo(&todos, given, &prefix)?;
    let parts = descendants(&todos, &todo.id);
    let id = todo.id.clone();
    let ((), undo_step) = recording(&mut writable.store, |store| api::delete_todo(store, &id))?;
    if ctx.json {
        return json_report(&json!({
            "id": todo.id,
            "text": todo.text,
            "parts": parts,
            "changed": true,
            "undo_step": undo_step,
        }));
    }
    let stdout = match parts {
        0 => format!("Deleted todo: {}\n", todo.text),
        1 => format!("Deleted todo: {} (and 1 part)\n", todo.text),
        n => format!("Deleted todo: {} (and {n} parts)\n", todo.text),
    };
    Ok(text_report(stdout, Vec::new()).with_undo_step(undo_step))
}

/// Moves the todo `given` names under another todo or to the top, with the
/// parts below it, as one undo step. A move that leaves it where it is is not
/// written. The api refuses a cycle (a todo under itself or its own part) and
/// a tree deeper than 32 levels.
pub(super) fn task_move(ctx: &Context<'_>, given: &str, to: &MoveTo) -> Result<Report, CliError> {
    let prefix = ids::normalize(given)?;
    let parent_prefix = match to {
        MoveTo::Under(parent) => Some((parent.as_str(), ids::normalize(parent)?)),
        MoveTo::Top => None,
    };
    let mut writable = data::open_write(ctx.dir, false)?;
    let todos = api::list_todos(&writable.store)?;
    let todo = pick_todo(&todos, given, &prefix)?;
    let parent = parent_prefix
        .map(|(typed, prefix)| pick_todo(&todos, typed, &prefix))
        .transpose()?;
    let changed = todo.parent_id.as_deref() != parent.map(|p| p.id.as_str());
    let undo_step = if changed {
        let (id, parent_id) = (todo.id.clone(), parent.map(|p| p.id.clone()));
        let ((), step) = recording(&mut writable.store, |store| {
            api::set_todo_parent(store, &id, parent_id.as_deref())
        })?;
        step
    } else {
        None
    };
    if ctx.json {
        return json_report(&json!({
            "id": todo.id,
            "text": todo.text,
            "parent_id": parent.map(|p| &p.id),
            "parent_text": parent.map(|p| &p.text),
            "changed": changed,
            "undo_step": undo_step,
        }));
    }
    let stdout = match (parent, changed) {
        (Some(parent), true) => format!("Moved {} under {}\n", todo.text, parent.text),
        (Some(parent), false) => format!("Already under {}: {}\n", parent.text, todo.text),
        (None, true) => format!("Moved {} to the top\n", todo.text),
        (None, false) => format!("Already at the top: {}\n", todo.text),
    };
    Ok(text_report(stdout, Vec::new()).with_undo_step(undo_step))
}

/// Links the todo `given` names to the occurrence of the item `item` names
/// on `date` (a one-off has one day, so its own date is the default; a series
/// needs the day). Linking again to where it is linked is not written.
pub(super) fn task_link(
    ctx: &Context<'_>,
    given: &str,
    item_given: &str,
    date: Option<&str>,
) -> Result<Report, CliError> {
    let date = date.map(|w| date_of(Some(w), today(ctx)?)).transpose()?;
    let prefix = ids::normalize(given)?;
    let item_prefix = ids::normalize(item_given)?;
    let mut writable = data::open_write(ctx.dir, false)?;
    let todos = api::list_todos(&writable.store)?;
    let todo = pick_todo(&todos, given, &prefix)?;
    let item = pick_item(&writable.store, item_given, &item_prefix)?;
    let day = match (item.recur.is_some(), date) {
        (_, Some(day)) => day,
        (false, None) => item.date,
        (true, None) => {
            return Err(CliError::Refused(format!(
                "{} repeats; give the DATE of the day to link to",
                item.title
            )));
        }
    };
    let linked_already = todo
        .link
        .as_ref()
        .is_some_and(|l| l.item_id == item.id && l.date == day);
    let undo_step = if linked_already {
        None
    } else {
        let (id, item_id) = (todo.id.clone(), item.id.clone());
        let ((), step) = recording(&mut writable.store, |store| {
            api::link_todo(store, &id, &item_id, &day.to_string())
        })?;
        step
    };
    if ctx.json {
        return json_report(&json!({
            "id": todo.id,
            "text": todo.text,
            "item_id": item.id,
            "title": item.title,
            "date": day,
            "changed": !linked_already,
            "undo_step": undo_step,
        }));
    }
    let verb = if linked_already {
        "Already linked:"
    } else {
        "Linked"
    };
    let stdout = format!(
        "{verb} {} to {}, {}\n",
        todo.text,
        item.title,
        render::date_short(day)
    );
    Ok(text_report(stdout, Vec::new()).with_undo_step(undo_step))
}

/// Detaches the todo `given` names from its block. A todo that is not linked
/// is left alone.
pub(super) fn task_unlink(ctx: &Context<'_>, given: &str) -> Result<Report, CliError> {
    let prefix = ids::normalize(given)?;
    let mut writable = data::open_write(ctx.dir, false)?;
    let todos = api::list_todos(&writable.store)?;
    let todo = pick_todo(&todos, given, &prefix)?;
    // The block's title for the message; a link to an item that is gone
    // cannot exist (the store cascades), but the message must not fail on it.
    let block = match &todo.link {
        Some(link) => api::items_with_id_prefix(&writable.store, &ids::normalize(&link.item_id)?)?
            .into_iter()
            .find(|i| i.id == link.item_id)
            .map(|i| (i.title, link.date)),
        None => None,
    };
    let changed = todo.link.is_some();
    let undo_step = if changed {
        let id = todo.id.clone();
        let ((), step) = recording(&mut writable.store, |store| api::unlink_todo(store, &id))?;
        step
    } else {
        None
    };
    if ctx.json {
        return json_report(&json!({
            "id": todo.id,
            "text": todo.text,
            "changed": changed,
            "undo_step": undo_step,
        }));
    }
    let stdout = match (changed, block) {
        (false, _) => format!("Not linked: {}\n", todo.text),
        (true, Some((title, date))) => format!(
            "Unlinked {} from {title}, {}\n",
            todo.text,
            render::date_short(date)
        ),
        (true, None) => format!("Unlinked {}\n", todo.text),
    };
    Ok(text_report(stdout, Vec::new()).with_undo_step(undo_step))
}

/// How many todos are below `id`, at any depth.
fn descendants(todos: &[TodoDto], id: &str) -> usize {
    todos
        .iter()
        .filter(|t| t.parent_id.as_deref() == Some(id))
        .map(|t| 1 + descendants(todos, &t.id))
        .sum()
}

/// Marks the todo `given` names done or open. A todo that is already so is
/// left alone: no write, no undo step, and the output says so.
pub(super) fn task_set_done(
    ctx: &Context<'_>,
    given: &str,
    done: bool,
) -> Result<Report, CliError> {
    let prefix = ids::normalize(given)?;
    let mut writable = data::open_write(ctx.dir, false)?;
    let todos = api::list_todos(&writable.store)?;
    let todo = pick_todo(&todos, given, &prefix)?;
    let id = todo.id.clone();
    let (changed, undo_step) = if todo.done == done {
        (false, None)
    } else {
        let clock = ctx.clock.as_ref();
        let ((), step) = recording(&mut writable.store, |store| {
            api::set_todo_done(store, clock, &id, done)
        })?;
        (true, step)
    };
    if ctx.json {
        return json_report(&json!({
            "id": todo.id,
            "text": todo.text,
            "done": done,
            "changed": changed,
            "undo_step": undo_step,
        }));
    }
    let stdout = match (done, changed) {
        (true, true) => format!("Done: {}\n", todo.text),
        (true, false) => format!("Already done: {}\n", todo.text),
        (false, true) => format!("Reopened: {}\n", todo.text),
        (false, false) => format!("Already open: {}\n", todo.text),
    };
    Ok(text_report(stdout, Vec::new()).with_undo_step(undo_step))
}
