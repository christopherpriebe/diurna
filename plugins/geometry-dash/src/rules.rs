//! The plugin's two rules: a session too close to bedtime, and too many
//! practice days in a row.

use diurna_sdk::prelude::*;

use crate::model::{History, Session, NIGHT_TYPE_ID};
use crate::settings::Settings;

/// Warnings for the practice sessions of the context. Sessions on days that
/// are already over are left alone.
pub(crate) fn check(ctx: &Context) -> Vec<Warning> {
    let settings = Settings::read(ctx);
    let sessions = History::of(ctx).sessions;
    let mut warnings = close_to_bedtime(ctx, &sessions, &settings);
    warnings.extend(days_in_a_row(ctx, &sessions, &settings));
    warnings
}

/// A warning on every session that ends within the wind-down before the
/// bedtime of its day (and starts before it).
fn close_to_bedtime(ctx: &Context, sessions: &[Session], settings: &Settings) -> Vec<Warning> {
    sessions
        .iter()
        .filter(|s| s.date >= ctx.today)
        .filter_map(|s| {
            let bed = ctx.bedtime_on(NIGHT_TYPE_ID, s.date)?;
            let end = s.planned.end;
            (s.planned.start < bed && end > bed - settings.wind_down).then(|| {
                Warning::item(
                    &s.id,
                    Severity::Warn,
                    format!(
                        "Practice ends at {}, {} min before bedtime ({}): a late session makes it harder to sleep.",
                        fmt_time(end),
                        (bed - end).max(0),
                        fmt_time(bed)
                    ),
                )
            })
        })
        .collect()
}

/// A warning on the first session of every day (from today on) that is the
/// `max_in_a_row + 1`th practice day or later of an unbroken row. The row
/// counts days before the visible window: the check context carries the
/// plugin's history request (D41). A day before today only counts if a
/// session was played on it (it has an actual span or runs): a planned
/// session that never happened broke the row.
fn days_in_a_row(ctx: &Context, sessions: &[Session], settings: &Settings) -> Vec<Warning> {
    let dates = sessions
        .iter()
        .filter(|s| s.date >= ctx.today || s.played)
        .map(|s| s.date);
    ctx.streaks_over(dates, settings.max_in_a_row as usize)
        .into_iter()
        .filter_map(|(date, row)| {
            let first = sessions.iter().find(|s| s.date == date)?;
            Some(Warning::item(
                &first.id,
                Severity::Warn,
                format!(
                    "Practice day {row} in a row (limit {}): a rest day keeps it fun.",
                    settings.max_in_a_row
                ),
            ))
        })
        .collect()
}
