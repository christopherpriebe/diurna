//! `delete`: removes a one-off, one day of a series, or a whole series.

use diurna_api as api;
use diurna_core::Date;
use serde_json::json;

use crate::data;
use crate::error::CliError;
use crate::ids;
use crate::render;

use super::{
    date_of, json_report, pick_item, recording, text_report, today, wrong_day, Context, Report,
};

/// What a `delete` removed.
#[derive(Clone, Copy)]
enum Removed {
    /// One day of a series.
    Day(Date),
    /// A one-off (given by its own date, if one was).
    OneOff(Option<Date>),
    /// A series with every day of it.
    Series,
}

/// Deletes the item `given` names: a one-off, one day of a series (`date`),
/// or a whole series (`series` confirms it). A series asked for without a
/// date and without confirmation is refused, with nothing changed.
pub(super) fn delete(
    ctx: &Context<'_>,
    given: &str,
    date: Option<&str>,
    series: bool,
) -> Result<Report, CliError> {
    let date = date.map(|w| date_of(Some(w), today(ctx)?)).transpose()?;
    let prefix = ids::normalize(given)?;
    let mut writable = data::open_write(ctx.dir, false)?;
    let item = pick_item(&writable.store, given, &prefix)?;
    let id = item.id.clone();
    let store = &mut writable.store;
    let (removed, undo_step) = match (item.recur.is_some(), date) {
        (true, Some(day)) => {
            let ((), step) = recording(store, |s| api::skip(s, &id, &day.to_string()))?;
            (Removed::Day(day), step)
        }
        (true, None) if !series => {
            return Err(CliError::Refused(
                "Deleting a series removes every day of it; pass --series to confirm, or a DATE to delete one day"
                    .to_owned(),
            ));
        }
        (true, None) => (Removed::Series, api::delete_item(store, &id)?.undo_step),
        (false, Some(day)) if day != item.date => return Err(wrong_day(&item, day)),
        (false, day) => (
            Removed::OneOff(day),
            api::delete_item(store, &id)?.undo_step,
        ),
    };
    let (scope, day) = match removed {
        Removed::Day(day) => ("occurrence", Some(day)),
        Removed::OneOff(day) => ("item", day),
        Removed::Series => ("series", None),
    };
    if ctx.json {
        return json_report(&json!({
            "item_id": item.id,
            "id": item.id,
            "title": item.title,
            "scope": scope,
            "date": day,
            "changed": true,
            "undo_step": undo_step,
        }));
    }
    let stdout = match day {
        Some(day) => format!("Deleted {}, {}\n", item.title, render::date_short(day)),
        None => format!("Deleted {}\n", item.title),
    };
    Ok(text_report(stdout, Vec::new()).with_undo_step(undo_step))
}
