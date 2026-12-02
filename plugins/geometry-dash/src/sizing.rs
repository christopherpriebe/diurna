//! How many sessions the week gets and how long they are, from the trend.

use crate::model::fmt_pct;
use crate::progress::{Progress, TREND_SESSIONS};
use crate::settings::Settings;

/// A stalled week's sessions are this much longer.
const STALL_LENGTH_FACTOR: f64 = 1.25;
/// Stalled sessions are rounded to a multiple of this many minutes.
const LENGTH_STEP: f64 = 5.0;
/// Stalled sessions are not stretched beyond this many minutes (a usual length
/// that is already longer is kept as it is, see [`stalled_minutes`]).
const STALL_CAP: i32 = 120;

/// The size of a week of practice.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Sizing {
    /// Sessions to propose.
    pub sessions: usize,
    /// Minutes of each.
    pub minutes: i32,
    /// The focus of the first session proposed for the week, if it has one.
    pub focus: Option<String>,
    /// Why, shown on every proposal.
    pub reason: String,
}

/// "3 sessions of 45 min", "1 session of 45 min".
fn sessions_of(n: usize, minutes: i32) -> String {
    let noun = if n == 1 { "session" } else { "sessions" };
    format!("{n} {noun} of {minutes} min")
}

/// " on Bloodbath", or nothing without a level.
fn on(level: Option<&str>) -> String {
    level.map_or_else(String::new, |l| format!(" on {l}"))
}

/// Sizes the week from `progress`, or `None` when the level is completed and
/// there is nothing to practice for.
///
/// `days` is the number of practice days, which caps the sessions. The trend:
///
/// - nothing logged, or fewer than [`TREND_SESSIONS`] sessions: the usual
///   week;
/// - a record among the latest [`TREND_SESSIONS`]: the usual week (practice
///   is working, so no need for more);
/// - no record among them: one more session and a quarter longer, the first
///   one proposed with a focus on beating the best run.
pub(crate) fn size(progress: &Progress, settings: &Settings, days: usize) -> Option<Sizing> {
    if progress.completed {
        return None;
    }
    let usual = (settings.sessions as usize).min(days);
    let level = on(progress.level.as_deref());
    let usual_week = sessions_of(usual, settings.minutes);
    let keep = |reason: String| Sizing {
        sessions: usual,
        minutes: settings.minutes,
        focus: None,
        reason,
    };
    Some(if progress.logged == 0 {
        keep(format!(
            "No sessions with a run from 0% logged yet{level}: your usual {usual_week}."
        ))
    } else if progress.logged < TREND_SESSIONS {
        keep(format!(
            "{} of {TREND_SESSIONS} sessions with a run from 0% logged{level}, too few to see a trend: your usual {usual_week}.",
            progress.logged
        ))
    } else if progress.recent_records > 0 {
        let n = progress.recent_records;
        let records = if n == 1 {
            "1 new best".to_owned()
        } else {
            format!("{n} new bests")
        };
        let best = progress
            .best
            .map_or_else(String::new, |b| format!(" (best {}%)", fmt_pct(b)));
        keep(format!(
            "{records} in the last {TREND_SESSIONS} sessions{best}{level}: keeping {usual_week}."
        ))
    } else {
        stalled(progress, settings, days)
    })
}

/// The week for a level whose best run has not moved: one more session than
/// usual (at most one per practice day) and longer, the first with a focus.
///
/// A stall is only reached with a best run to stall on ([`Progress::read`]
/// never gives `logged >= TREND_SESSIONS` without one), but `Progress` does not
/// enforce that, so the no-best wording here and in [`focus`] keeps the
/// function total instead of resting on an invariant of another module.
fn stalled(progress: &Progress, settings: &Settings, days: usize) -> Sizing {
    let wanted = settings.sessions as usize + 1;
    let sessions = wanted.min(days);
    let minutes = stalled_minutes(settings.minutes);
    let cap = if sessions < wanted {
        " (every practice day)"
    } else {
        ""
    };
    let level = on(progress.level.as_deref());
    let head = match progress.best {
        Some(b) => format!(
            "Best run {}%{level} has not moved in the last {TREND_SESSIONS} sessions",
            fmt_pct(b)
        ),
        None => format!("No run from 0%{level} in the last {TREND_SESSIONS} sessions"),
    };
    let focus = focus(progress);
    let with_focus = focus.as_ref().map_or_else(String::new, |f| {
        format!(", the first with the focus \"{f}\"")
    });
    Sizing {
        sessions,
        minutes,
        reason: format!(
            "{head}: {}{cap}{with_focus}.",
            sessions_of(sessions, minutes)
        ),
        focus,
    }
}

/// The usual length stretched by a quarter, to the nearest 5 minutes and no
/// further than two hours (or the usual length, if that is longer).
fn stalled_minutes(usual: i32) -> i32 {
    let stretched = (f64::from(usual) * STALL_LENGTH_FACTOR / LENGTH_STEP).round() * LENGTH_STEP;
    (stretched as i32).min(STALL_CAP).max(usual)
}

/// Whether `focus` is one this module wrote for a stalled week.
pub(crate) fn is_stall_focus(focus: &str) -> bool {
    focus.starts_with("Push past ") || focus.starts_with("Get a run ")
}

/// What the first session of a stalled week works on: "Push past 52% on
/// Bloodbath", or without a best run "Get a run from 0% going on Bloodbath".
/// `None` without a level.
fn focus(progress: &Progress) -> Option<String> {
    let level = progress.level.as_ref()?;
    Some(match progress.best {
        Some(best) => format!("Push past {}% on {level}", fmt_pct(best)),
        None => format!("Get a run from 0% going on {level}"),
    })
}
