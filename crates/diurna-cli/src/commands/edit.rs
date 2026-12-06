//! `edit`: changes an item, a day of a series, a series or the days from one
//! on, from a line read as the app's quick-add reads it, or moves a series'
//! first day.

use diurna_api::dto::{ItemDto, ItemEditDto};
use diurna_api::{self as api, ApiError, Clock};
use diurna_core::quick::{self, QuickContext, QuickType};
use diurna_core::{Date, Minutes};
use diurna_store::Store;
use serde_json::json;

use crate::data;
use crate::error::CliError;
use crate::ids;
use crate::render;

use super::{
    date_of, host_for_writer, json_report, pick_item, recording, text_report, today, wrong_day,
    Context, Report,
};

/// The usage mistake `edit --series ID DATE LINE`, also found by `input`
/// before it reads standard input.
pub(crate) const SERIES_WITH_DATE: &str = "--series edits every day of a series; leave out the DATE before the line, or leave out --series to edit that day";

/// The refusal of a date together with other changes in `edit --series`.
const SERIES_START_ALONE: &str = "--series moves the series' first day in a step of its own; give the date alone (edit --series ID mon), then the other changes";

/// The refusal of a date in the line of `edit --following`: the days it
/// changes stay where they are.
const FOLLOWING_IN_PLACE: &str = "--following changes that day and the ones after in place and cannot move them; leave the date out of the line, or move one day (edit ID DATE LINE with the new day in the line) or the whole series (edit --series ID DATE)";

/// The usage mistake of `edit --following` when the word before the line is
/// not a date.
const FOLLOWING_DATE: &str = "--following needs the DATE of the first day to change";

/// The refusal for a line that begins with a slash command, if it does: a
/// command names an item type, and `edit` does not change a type.
fn type_change_refusal(line: &str) -> Option<String> {
    let first = line.split_whitespace().next()?;
    let name = first.strip_prefix('/')?;
    // A lone `/` is plain text, as in the app.
    if name.strip_suffix(',').unwrap_or(name).is_empty() {
        return None;
    }
    Some(format!(
        "{first} would change the item's type; use the app to change an item's type, or `diurna type ID TYPE`"
    ))
}

/// What the line of an `edit` states, as opposed to what the quick-add reader
/// filled in. The reading carries values only (`start_min`, `dur_min`, `date`
/// and a title that is the type's label when no word was typed), so each is
/// found out by reading the line again.
struct Stated {
    /// The line has title words.
    title: bool,
    /// The line has a time or a range (`QuickParse::timed`).
    start: bool,
    /// The line has a length or a range.
    dur: bool,
    /// The line has a date, a weekday, `today` or `tomorrow`.
    date: bool,
}

/// Reads `line` twice more, as the core's event reading the app makes, with
/// different defaults: another selected day and another default length. A
/// field that differs between the two came from a default; one that does not
/// was typed.
fn stated_by(store: &Store, clock: &dyn Clock, line: &str) -> Result<Option<Stated>, CliError> {
    let (today, now_min) = clock.today_and_now_min()?;
    let other_day = today
        .add_days(1)
        .or_else(|_| today.add_days(-1))
        .map_err(|e| CliError::Internal(format!("cannot read a day beside {today}: {e}")))?;
    let presets = api::preset_names(store)?;
    let presets: Vec<&str> = presets.iter().map(String::as_str).collect();
    let event = QuickType::event();
    let mut longer = event.clone();
    longer.default_minutes += 1;
    let read = |selected_date: Date, ty: &QuickType| {
        quick::parse(
            line,
            &QuickContext {
                today,
                now_min,
                selected_date,
                presets: &presets,
                ty,
                commands: &[],
            },
        )
    };
    let (Some(first), Some(second)) = (read(today, &event), read(other_day, &longer)) else {
        return Ok(None);
    };
    Ok(Some(Stated {
        title: !first.words.is_empty(),
        start: first.timed,
        dur: first.dur == second.dur,
        date: first.date == second.date,
    }))
}

/// How an `edit` applies to the item.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reach {
    /// A one-off, edited in place.
    Item,
    /// One day of a series, which becomes an item of its own.
    Day,
    /// Every day of a series.
    Series,
    /// A day of a series and the ones after it.
    Following,
}

/// The values an occurrence has now: title, start and duration.
type Current = (String, Minutes, Minutes);

/// Edits the item `given` names with what the line `words` states (an
/// optional leading date, then the line): a title if the line has title
/// words, a start, a length or end, a date (which moves the item). The rest
/// stays. One undo step; an edit that changes nothing is not written.
///
/// With `following` the first word must be a date: the first day to change,
/// and the edit reaches it and the days after it (a one-off ignores that, as
/// it ignores `series`).
pub(super) fn edit(
    ctx: &Context<'_>,
    given: &str,
    words: &[String],
    series: bool,
    following: bool,
) -> Result<Report, CliError> {
    let today = today(ctx)?;
    // A first date word is the occurrence's day only if a line follows it.
    let (day_word, line_words) = match words.split_first() {
        Some((first, rest)) if following => {
            let day = date_of(Some(first), today).map_err(|_| {
                CliError::Usage(format!("{FOLLOWING_DATE}; cannot read {first} as a date"))
            })?;
            (Some(day), rest)
        }
        Some((first, rest)) if !rest.is_empty() && date_of(Some(first), today).is_ok() => {
            (Some(date_of(Some(first), today)?), rest)
        }
        _ => (None, words),
    };
    if series && day_word.is_some() {
        return Err(CliError::Usage(SERIES_WITH_DATE.to_owned()));
    }
    let prefix = ids::normalize(given)?;
    if let Some(refusal) = type_change_refusal(&line_words.join(" ")) {
        return Err(CliError::Refused(refusal));
    }
    let mut writable = data::open_write(ctx.dir, false)?;
    let item = pick_item(&writable.store, given, &prefix)?;
    // A leading date names the day of a series. A one-off has one day, so
    // there a date is part of the line: the same as its own day changes
    // nothing, another moves it.
    let (reach, day, line) = match (item.recur.is_some(), day_word) {
        // `--following` names the day it starts on, which a one-off has only
        // one of: any other is no occurrence, as for `type`. The DATE is not
        // part of the line, so the edit stays where it is.
        (false, Some(day)) if following => {
            if day != item.date {
                return Err(wrong_day(&item, day));
            }
            (Reach::Item, item.date, line_words.join(" "))
        }
        (false, _) => (Reach::Item, item.date, words.join(" ")),
        (true, Some(day)) if following => (Reach::Following, day, line_words.join(" ")),
        (true, Some(day)) => (Reach::Day, day, line_words.join(" ")),
        (true, None) if series => (Reach::Series, item.date, line_words.join(" ")),
        (true, None) => {
            return Err(CliError::Refused(
                "Editing a series changes every day of it; pass --series to edit every day, or a DATE before the line to edit one day (that day becomes an item of its own)"
                    .to_owned(),
            ));
        }
    };
    let host = host_for_writer(ctx, &mut writable, "edit")?;
    let store = &mut writable.store;
    let mut readings =
        api::parse_readings(store, &host, ctx.clock.as_ref(), &line, &today.to_string())?;
    let stated = stated_by(store, ctx.clock.as_ref(), &line)?;
    let (Some(stated), false) = (stated, readings.is_empty()) else {
        return Err(CliError::Api(ApiError::invalid(format!(
            "nothing to edit from `{line}`"
        ))));
    };
    let reading = readings.swap_remove(0);
    if let Some(rule) = &reading.recur {
        return Err(CliError::Refused(format!(
            "the line states a repeat ({rule}); the command line cannot change how an item repeats, so leave that word out, or `diurna repeat ID RULE`"
        )));
    }
    if reading.open {
        return Err(CliError::Refused(
            "+todos opens a task block; edit cannot change that, so leave it out".to_owned(),
        ));
    }
    let stated_date = if stated.date {
        Some(
            Date::parse(&reading.date)
                .map_err(|e| CliError::Internal(format!("cannot read {}: {e}", reading.date)))?,
        )
    } else {
        None
    };
    // For every day of a series a date is the series' start, decided below.
    let new_date = if reach == Reach::Series {
        None
    } else {
        stated_date.filter(|d| *d != day)
    };
    if reach == Reach::Following && new_date.is_some() {
        return Err(CliError::Refused(FOLLOWING_IN_PLACE.to_owned()));
    }
    let current: Option<Current> = match reach {
        Reach::Day | Reach::Following => {
            api::occurrences(store, &day.to_string(), &day.to_string())?
                .into_iter()
                .find(|o| o.item_id == item.id && o.date == day)
                .map(|o| (o.title, o.planned.start, o.planned.end - o.planned.start))
        }
        Reach::Item | Reach::Series => Some((item.title.clone(), item.start_min, item.dur_min)),
    };
    let kept = |is_stated: bool, new: Minutes, now: Option<Minutes>| {
        (is_stated && Some(new) != now).then_some(new)
    };
    let edit = ItemEditDto {
        title: (stated.title && current.as_ref().is_none_or(|c| c.0 != reading.title))
            .then(|| reading.title.clone()),
        start_min: kept(
            stated.start,
            reading.start_min,
            current.as_ref().map(|c| c.1),
        ),
        dur_min: kept(stated.dur, reading.dur_min, current.as_ref().map(|c| c.2)),
    };
    if let (Reach::Series, Some(date)) = (reach, stated_date) {
        if edit == ItemEditDto::default() {
            return series_start(ctx, store, &item, date, reading.warnings);
        }
        if date != item.date {
            return Err(CliError::Refused(SERIES_START_ALONE.to_owned()));
        }
    }
    let unchanged = current.is_some() && edit == ItemEditDto::default() && new_date.is_none();
    let scope = match reach {
        Reach::Series => "series",
        Reach::Day => "occurrence",
        Reach::Following => "following",
        Reach::Item => "item",
    };
    let (shown, item_id, undo_step) = match (&current, unchanged) {
        (Some((title, start, dur)), true) => (
            render::Shown {
                title: title.clone(),
                date: (reach != Reach::Series).then_some(day),
                start: *start,
                dur: *dur,
            },
            item.id.clone(),
            None,
        ),
        _ => {
            let api_scope = match reach {
                Reach::Series => "all",
                Reach::Following => "future",
                Reach::Item | Reach::Day => "this",
            };
            let new_day = new_date.map(|d| d.to_string());
            let edited = api::edit_occurrence(
                store,
                &item.id,
                &day.to_string(),
                api_scope,
                edit,
                new_day.as_deref(),
            )?;
            let after = pick_item(store, &edited.item_id, &ids::normalize(&edited.item_id)?)?;
            (
                render::Shown {
                    title: after.title,
                    date: (reach != Reach::Series).then_some(after.date),
                    start: after.start_min,
                    dur: after.dur_min,
                },
                edited.item_id,
                edited.undo_step,
            )
        }
    };
    if ctx.json {
        let mut value = json!({
            "item_id": item_id,
            "from_id": item.id,
            "scope": scope,
            "changed": !unchanged,
            "undo_step": undo_step,
            "title": shown.title,
            "date": shown.date,
            "start_min": shown.start,
            "dur_min": shown.dur,
            "warnings": reading.warnings,
        });
        if reach == Reach::Series {
            // Editing every day does not move the series.
            value["starts"] = json!(item.date);
        }
        return json_report(&value);
    }
    let verb = if unchanged { "Unchanged:" } else { "Edited" };
    let what = if reach == Reach::Following {
        render::edited_following(&shown)
    } else {
        render::edited_item(&shown)
    };
    let stdout = format!("{verb} {what}\n");
    Ok(text_report(stdout, reading.warnings).with_undo_step(undo_step))
}

/// `edit --series ID DATE`: moves the first day of the series `item` to
/// `date` (a weekly series follows the new weekday), or says it already starts
/// there. The caller has checked that the line states nothing else.
fn series_start(
    ctx: &Context<'_>,
    store: &mut Store,
    item: &ItemDto,
    date: Date,
    warnings: Vec<String>,
) -> Result<Report, CliError> {
    let changed = date != item.date;
    let undo_step = if changed {
        recording(store, |s| {
            api::set_series_start(s, &item.id, &date.to_string())
        })?
        .1
    } else {
        None
    };
    let starts = if changed { date } else { item.date };
    if ctx.json {
        return json_report(&json!({
            "item_id": item.id,
            "from_id": item.id,
            "scope": "series",
            "changed": changed,
            "undo_step": undo_step,
            "title": item.title,
            "date": null,
            "start_min": item.start_min,
            "dur_min": item.dur_min,
            "starts": starts,
            "warnings": warnings,
        }));
    }
    let stdout = if changed {
        let rule = item.recur.map(|r| r.to_string()).unwrap_or_default();
        render::series_moved(&item.title, date, item.start_min, item.dur_min, &rule)
    } else {
        format!(
            "Unchanged: {} starts on {}\n",
            item.title,
            render::date_short(item.date)
        )
    };
    Ok(text_report(stdout, warnings).with_undo_step(undo_step))
}
