//! `repeat` and `repeat --until`: changes how often a series repeats, or when
//! it ends.

use diurna_api as api;
use serde_json::json;

use crate::args::{End, RepeatRule};
use crate::data;
use crate::error::CliError;
use crate::ids;
use crate::render;

use super::{
    date_of, json_report, pick_item, recording, text_report, today, wrong_day, Context, Report,
};

/// Changes how the item `given` repeats (`api::set_recur`, the call behind the
/// detail panel's repeat picker): a rule replaces the rule of the whole
/// series, and makes a one-off a series from its own day; `never` turns a
/// series into a one-off on `date`, the day it keeps. A change that leaves
/// things as they are is not written.
pub(super) fn repeat(
    ctx: &Context<'_>,
    given: &str,
    rule: RepeatRule,
    date: Option<&str>,
) -> Result<Report, CliError> {
    let date = date.map(|w| date_of(Some(w), today(ctx)?)).transpose()?;
    let prefix = ids::normalize(given)?;
    let mut writable = data::open_write(ctx.dir, false)?;
    let item = pick_item(&writable.store, given, &prefix)?;
    let store = &mut writable.store;
    let current = item.recur.map(|r| r.to_string());
    // What the item will repeat as, the day to show, and whether it is written.
    let (day, change) = match (rule.name(), item.recur.is_some()) {
        (None, false) => {
            if let Some(day) = date.filter(|d| *d != item.date) {
                return Err(wrong_day(&item, day));
            }
            (item.date, false)
        }
        (None, true) => {
            let Some(day) = date else {
                return Err(CliError::Refused(format!(
                    "{} repeats; give the DATE of the day to keep (every other day goes)",
                    item.title
                )));
            };
            (day, true)
        }
        (Some(name), _) => (item.date, current.as_deref() != Some(name)),
    };
    let undo_step = if change {
        recording(store, |s| {
            api::set_recur(s, &item.id, &day.to_string(), rule.name())
        })?
        .1
    } else {
        None
    };
    if ctx.json {
        return json_report(&json!({
            "item_id": item.id,
            "id": item.id,
            "title": item.title,
            "recur": rule.name(),
            "date": day,
            "changed": change,
            "undo_step": undo_step,
        }));
    }
    let stdout = match (rule.name(), change) {
        (None, true) => format!(
            "{} no longer repeats: kept {}\n",
            item.title,
            render::date_short(day)
        ),
        (None, false) => format!("Unchanged: {} does not repeat\n", item.title),
        (Some(name), true) => format!(
            "{} repeats {name} from {}\n",
            item.title,
            render::date_short(day)
        ),
        (Some(name), false) => {
            format!("Unchanged: {} already repeats {name}\n", item.title)
        }
    };
    Ok(text_report(stdout, Vec::new()).with_undo_step(undo_step))
}

/// Sets or clears the last day of the series `given` names
/// (`api::set_until`, the call behind the detail panel's Ends field). A
/// one-off has no end to set and is refused. An end the series already has is
/// not written. An end before the series' first day is the api's error.
pub(super) fn repeat_until(ctx: &Context<'_>, given: &str, end: &End) -> Result<Report, CliError> {
    let until = match end {
        End::On(word) => Some(date_of(Some(word), today(ctx)?)?),
        End::Never => None,
    };
    let prefix = ids::normalize(given)?;
    let mut writable = data::open_write(ctx.dir, false)?;
    let item = pick_item(&writable.store, given, &prefix)?;
    let Some(rule) = item.recur else {
        return Err(CliError::Refused(format!(
            "{} does not repeat; give it a repeat first (diurna repeat ID weekly)",
            item.title
        )));
    };
    let changed = item.until != until;
    let undo_step = if changed {
        let text = until.map(|d| d.to_string());
        recording(&mut writable.store, |s| {
            api::set_until(s, &item.id, text.as_deref())
        })?
        .1
    } else {
        None
    };
    if ctx.json {
        return json_report(&json!({
            "item_id": item.id,
            "id": item.id,
            "title": item.title,
            "recur": rule.to_string(),
            "until": until,
            "changed": changed,
            "undo_step": undo_step,
        }));
    }
    let stdout = match (until, changed) {
        (Some(day), true) => format!(
            "{} repeats {rule} until {}\n",
            item.title,
            render::date_short(day)
        ),
        (Some(day), false) => format!(
            "Unchanged: {} already ends on {}\n",
            item.title,
            render::date_short(day)
        ),
        (None, true) => format!("{} repeats {rule} with no end date\n", item.title),
        (None, false) => format!("Unchanged: {} has no end date\n", item.title),
    };
    Ok(text_report(stdout, Vec::new()).with_undo_step(undo_step))
}

#[cfg(test)]
mod tests {
    use diurna_core::quick::{self, QuickContext, QuickType};
    use diurna_core::Date;

    use crate::args::RepeatRule;

    #[test]
    fn repeat_words_match_the_quick_parser() {
        let today = Date::parse("2026-12-03").expect("date");
        let event = QuickType::event();
        let ctx = QuickContext {
            today,
            now_min: 600,
            selected_date: today,
            presets: &[],
            ty: &event,
            commands: &[],
        };
        for word in ["daily", "everyday", "weekdays", "weekday", "weekly"] {
            let quick = quick::parse(word, &ctx)
                .and_then(|q| q.recur)
                .map(|r| r.to_string());
            let ours = RepeatRule::from_word(word).and_then(RepeatRule::name);
            assert!(quick.is_some(), "the quick parser reads {word} as a repeat");
            assert_eq!(ours, quick.as_deref(), "{word}");
            let upper = word.to_uppercase();
            assert_eq!(
                RepeatRule::from_word(&upper),
                RepeatRule::from_word(word),
                "{upper}"
            );
        }
        for word in ["never", "none"] {
            assert_eq!(
                RepeatRule::from_word(word),
                Some(RepeatRule::Never),
                "{word}"
            );
            let quick = quick::parse(word, &ctx).and_then(|q| q.recur);
            assert_eq!(quick, None, "{word} is not a repeat of the line");
        }
        for word in ["monthly", "", "weeklyy"] {
            assert_eq!(RepeatRule::from_word(word), None, "{word:?}");
        }
    }
}
