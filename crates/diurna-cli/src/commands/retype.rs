//! `type`: changes the item type of an item, a day of a series, a series or
//! the days from one on.

use diurna_api::dto::{SlashCommandDto, SlashKind};
use diurna_api::{self as api, ApiError, ErrorCode};
use serde_json::json;

use crate::data;
use crate::error::CliError;
use crate::ids;
use crate::render;

use super::{
    date_of, host_for_writer, json_report, pick_item, text_report, today, wrong_day, Context,
    Report,
};

/// The command of the built-in plugins that `word` names: a slash name or an
/// alias, with or without the slash and in any case, or a full type id. Only
/// commands that make an item type count (`/todo` makes a todo).
fn type_command<'a>(
    commands: &'a [SlashCommandDto],
    word: &str,
) -> Result<(&'a SlashCommandDto, &'a str), CliError> {
    let lower = word.strip_prefix('/').unwrap_or(word).to_lowercase();
    let types = || {
        commands
            .iter()
            .filter(|c| c.kind == SlashKind::Type)
            .filter_map(|c| c.type_id.as_deref().map(|t| (c, t)))
    };
    types()
        .find(|(c, _)| c.name == lower || c.aliases.contains(&lower))
        .or_else(|| types().find(|(_, t)| t.to_lowercase() == lower))
        .ok_or_else(|| {
            let names: Vec<&str> = types().map(|(c, _)| c.name.as_str()).collect();
            CliError::Refused(format!(
                "`{word}` is not an item type of the built-in plugins ({}); the command line does not load the plugins folder",
                names.join(", ")
            ))
        })
}

/// How a `type` reaches a series.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TypeReach {
    /// A one-off, changed in place.
    Item,
    /// One day of a series, which becomes an item of its own.
    Occurrence,
    /// A day of a series and the days after it.
    Following,
    /// Every day of a series.
    Series,
}

/// Changes the type of the item `given` names (`api::set_item_type`, the call
/// behind the detail panel's type picker): a one-off, one day of a series
/// (`date`), a day and the ones after it (`following`) or all of it
/// (`series`). A series asked for with none of these is refused, with nothing
/// changed. A type the item already has is not written.
pub(super) fn retype(
    ctx: &Context<'_>,
    given: &str,
    word: &str,
    date: Option<&str>,
    series: bool,
    following: bool,
) -> Result<Report, CliError> {
    let date = date.map(|w| date_of(Some(w), today(ctx)?)).transpose()?;
    let prefix = ids::normalize(given)?;
    let mut writable = data::open_write(ctx.dir, false)?;
    let item = pick_item(&writable.store, given, &prefix)?;
    let (reach, day) = match (item.recur.is_some(), date) {
        (false, Some(day)) if day != item.date => return Err(wrong_day(&item, day)),
        (false, _) => (TypeReach::Item, item.date),
        (true, Some(day)) if following => (TypeReach::Following, day),
        (true, Some(day)) => (TypeReach::Occurrence, day),
        (true, None) if series => (TypeReach::Series, item.date),
        (true, None) => {
            return Err(CliError::Refused(
                "Changing the type of a series changes every day of it; pass --series for every day, or a DATE for one day (it becomes an item of its own), or --following DATE for that day and the ones after"
                    .to_owned(),
            ));
        }
    };
    let host = host_for_writer(ctx, &mut writable, "change an item's type")?;
    let store = &mut writable.store;
    let registered = host.registry().list().iter().any(|status| {
        host.registry()
            .info(&status.id)
            .is_ok_and(|info| info.item_types.iter().any(|t| t.id == item.type_id))
    });
    if !registered {
        return Err(CliError::Api(ApiError::invalid(format!(
            "{} is of type {} from the plugins folder, which the command line does not load; change its type in the app",
            item.title, item.type_id
        ))));
    }
    let commands = api::slash_commands(&host);
    let (entry, type_id) = type_command(&commands, word)?;
    let (scope, api_scope) = match reach {
        TypeReach::Item => ("item", "this"),
        TypeReach::Occurrence => ("occurrence", "this"),
        TypeReach::Following => ("following", "future"),
        TypeReach::Series => ("series", "all"),
    };
    let shown_day = (reach != TypeReach::Series).then_some(day);
    // A day the series does not have is no occurrence, whatever the type.
    if matches!(reach, TypeReach::Occurrence | TypeReach::Following) {
        let there = api::occurrences(store, &day.to_string(), &day.to_string())?
            .iter()
            .any(|o| o.item_id == item.id && o.date == day);
        if !there {
            return Err(CliError::Api(ApiError::new(
                ErrorCode::NotAnOccurrence,
                format!(
                    "{} has no occurrence on {}",
                    item.title,
                    render::date_long(day)
                ),
            )));
        }
    }
    if item.type_id == type_id {
        if ctx.json {
            return json_report(&json!({
                "item_id": item.id,
                "from_id": item.id,
                "title": item.title,
                "type_id": type_id,
                "scope": scope,
                "date": shown_day,
                "filed_date": null,
                "unlinked_todos": 0,
                "changed": false,
                "undo_step": null,
            }));
        }
        return Ok(text_report(
            format!(
                "Unchanged: {} is already of type {}\n",
                item.title, entry.name
            ),
            Vec::new(),
        ));
    }
    let done = api::set_item_type(
        store,
        &host,
        ctx.clock.as_ref(),
        &item.id,
        &day.to_string(),
        api_scope,
        type_id,
    )?;
    if ctx.json {
        return json_report(&json!({
            "item_id": done.item_id,
            "from_id": item.id,
            "title": item.title,
            "type_id": type_id,
            "scope": scope,
            "date": shown_day,
            "filed_date": done.filed_date,
            "unlinked_todos": done.unlinked_todos,
            "changed": true,
            "undo_step": done.undo_step,
        }));
    }
    let when = match reach {
        TypeReach::Series => "every day".to_owned(),
        TypeReach::Following => format!("from {} on", render::date_short(day)),
        _ => render::date_short(day),
    };
    let mut stdout = format!("Changed {} to {}, {when}", item.title, entry.name);
    if let Some(filed) = done.filed_date {
        let how = if filed < day {
            "filed under"
        } else {
            "moved to"
        };
        stdout.push_str(&format!(", {how} {}", render::date_short(filed)));
    }
    match done.unlinked_todos {
        0 => {}
        1 => stdout.push_str("; 1 todo back in the pool"),
        n => stdout.push_str(&format!("; {n} todos back in the pool")),
    }
    stdout.push('\n');
    Ok(text_report(stdout, Vec::new()).with_undo_step(done.undo_step))
}
