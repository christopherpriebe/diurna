//! The rules: entries that cannot be read, too many climbing days in a row,
//! and a hard session too soon after another one.

use diurna_sdk::prelude::*;

use crate::hard::hard_sessions;
use crate::model::{sessions, Session};
use crate::settings::Settings;

/// Warnings for the sessions of the context. Sessions on days that are over
/// get no rest or day-count warning (it is too late to act on it) but still
/// count for the later ones.
pub(crate) fn check(ctx: &Context) -> Vec<Warning> {
    let settings = Settings::read(ctx);
    let all = sessions(ctx);
    let mut warnings = unreadable(&all);
    warnings.extend(days_in_a_row(ctx, &all, &settings));
    warnings.extend(too_soon(ctx, &all, &settings));
    warnings
}

/// A warning for every session with `climbs` rows or `target` entries that
/// cannot be read, one per session and field (see
/// [`unreadable_rows_warning`], which points at the row, and
/// [`unreadable_entries_warning`]). The write check refuses a bad grade in a
/// `climbs` row, but the `target` text is accepted as typed, so the problem is
/// reported here.
fn unreadable(sessions: &[Session]) -> Vec<Warning> {
    sessions
        .iter()
        .flat_map(|s| {
            let climbs = unreadable_rows_warning(&s.id, "climbs", &s.climb_errors);
            let target = unreadable_entries_warning(&s.id, "target", &s.target_errors);
            [climbs, target].into_iter().flatten()
        })
        .collect()
}

/// A warning on the first session of every day (from today on) that is the
/// `max_consecutive_days + 1`th climbing day or later of an unbroken row. The
/// row counts days before the visible window: the check context carries the
/// plugin's history request (D41). A day before today only counts if a
/// session was played on it: a planned session that never happened broke the
/// row.
fn days_in_a_row(ctx: &Context, sessions: &[Session], settings: &Settings) -> Vec<Warning> {
    let dates = sessions
        .iter()
        .filter(|s| s.date >= ctx.today || s.played)
        .map(|s| s.date);
    ctx.streaks_over(dates, settings.max_consecutive_days as usize)
        .into_iter()
        .filter_map(|(date, row)| {
            let first = sessions.iter().find(|s| s.date == date)?;
            Some(Warning::item(
                &first.id,
                Severity::Warn,
                format!(
                    "Climbing day {row} in a row (limit {}): a rest day lets skin and tendons recover.",
                    settings.max_consecutive_days
                ),
            ))
        })
        .collect()
}

/// A warning on every hard session (from today on) that starts less than
/// `rest_hours` after the end of the previous hard one. The warning is on the
/// later session. `rest_hours` of 0 turns the rule off.
fn too_soon(ctx: &Context, sessions: &[Session], settings: &Settings) -> Vec<Warning> {
    if settings.rest_hours == 0 {
        return Vec::new();
    }
    let rest = i64::from(settings.rest_hours) * 60;
    let hard = hard_sessions(sessions, ctx.today, &settings.scales);
    let mut warnings = Vec::new();
    let mut last: Option<(&Session, String)> = None;
    for (session, hard) in sessions.iter().zip(hard) {
        let Some(hard) = hard else { continue };
        if let Some((earlier, earlier_what)) = &last {
            let gap = session.start_at() - earlier.end_at();
            if gap < rest && session.date >= ctx.today {
                warnings.push(Warning::item(
                    &session.id,
                    Severity::Warn,
                    format!(
                        "Hard session ({}), {} after the last one ({}, {earlier_what}): leave at least {} h between hard sessions.",
                        hard.what,
                        gap_text(gap),
                        earlier.date,
                        settings.rest_hours
                    ),
                ));
            }
        }
        last = Some((session, hard.what));
    }
    warnings
}

/// "46 h" for a gap of `minutes`, rounded down, or "under an hour" (also for
/// sessions that overlap).
fn gap_text(minutes: i64) -> String {
    match minutes / 60 {
        h if h < 1 => "under an hour".to_owned(),
        h => format!("{h} h"),
    }
}
