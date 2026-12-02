//! The stat lines: session time in the view ("GD sessions, this week"), the
//! current level, and a line per level played in the view.

use diurna_sdk::prelude::*;

use crate::levels::{LevelRef, Levels};
use crate::model::{fmt_pct, History, Session, PRACTICE_TYPE_ID};
use crate::progress::{current_level, level_summaries, LevelSummary};
use crate::settings::Settings;

/// How many levels get their own line: the most recently played.
pub(crate) const MAX_LEVELS: usize = 3;

/// The stat lines. The time line and the level lines cover the sessions in
/// `view`; the current level is read from the whole history the plugin asked
/// for, since it says where you stand, not what happened in a range.
pub(crate) fn summarize(ctx: &Context, settings: &Settings, view: &View) -> Vec<Stat> {
    // Where you stand reads the history range only: the host adds the items
    // of the view on top, which must not change it.
    let (from, to) = History::range(ctx);
    let history = History::within(ctx, from, to);
    let level = current_level(&history.sessions, settings, &history.levels);
    let all = level_summaries(&history.sessions);
    let current = level
        .as_ref()
        .and_then(|l| all.iter().find(|s| s.key == l.key));

    let full = History::of(ctx);
    let in_view: Vec<Session> = full
        .sessions
        .into_iter()
        .filter(|s| view.contains(s.date))
        .collect();
    let seen = level_summaries(&in_view);

    let mut stats = vec![
        ctx.time_stat("GD sessions", PRACTICE_TYPE_ID, view),
        current_stat(level.as_ref(), current, &history.levels),
    ];
    stats.extend(
        seen.iter()
            .take(MAX_LEVELS)
            .map(|s| level_stat(s, &full.levels)),
    );
    stats
}

/// A level's name for a stat, with its ID when another level has the same
/// name (names are not unique; the ID is): the rule proposals use too.
fn named(summary: &LevelSummary, levels: &Levels) -> String {
    levels.label(&summary.key, &summary.name)
}

/// "Current level: Bloodbath, best run 52%".
fn current_stat(level: Option<&LevelRef>, summary: Option<&LevelSummary>, levels: &Levels) -> Stat {
    let value = match (level, summary) {
        (None, _) => "none yet".to_owned(),
        (Some(level), None) => format!("{}, nothing played yet", level.name),
        (Some(_), Some(s)) if s.completed() => {
            format!(
                "{}, completed (nothing is planned for it)",
                named(s, levels)
            )
        }
        (Some(_), Some(s)) => match s.best {
            Some(best) => format!("{}, best run {}%", named(s, levels), fmt_pct(best)),
            None => format!("{}, no run from 0% yet", named(s, levels)),
        },
    };
    Stat::new("Current level", value)
}

/// "Level: Bloodbath": best run from 0, longest run, completions and time,
/// over the sessions in the view.
fn level_stat(s: &LevelSummary, levels: &Levels) -> Stat {
    let best = s.best.map_or_else(
        || "no run from 0% yet".to_owned(),
        |b| format!("best from 0 {}%", fmt_pct(b)),
    );
    let longest = s.longest.map_or_else(String::new, |r| {
        format!(
            ", longest run {}% ({}\u{2013}{}%)",
            fmt_pct(r.length()),
            fmt_pct(r.start),
            fmt_pct(r.end)
        )
    });
    let completions = match s.completions {
        0 => "not completed".to_owned(),
        1 => "completed once".to_owned(),
        n => format!("completed {n} times"),
    };
    Stat::new(
        format!("Level: {}", named(s, levels)),
        format!("{best}{longest}, {completions}, {}", play_time(s)),
    )
}

/// "1h 20m played", "1h 20m played, 2 shared sessions", "time shared with
/// other levels", "time not logged".
fn play_time(s: &LevelSummary) -> String {
    let plural = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    let mut parts = Vec::new();
    if s.known_minutes > 0 || (s.shared_sessions == 0 && s.unlogged_sessions == 0) {
        parts.push(format!("{} played", fmt_dur(s.known_minutes)));
    }
    if s.shared_sessions > 0 {
        parts.push(if parts.is_empty() {
            "time shared with other levels".to_owned()
        } else {
            plural(s.shared_sessions, "shared session")
        });
    }
    if s.unlogged_sessions > 0 {
        parts.push(if parts.is_empty() {
            "time not logged".to_owned()
        } else {
            format!(
                "{} without logged time",
                plural(s.unlogged_sessions, "session")
            )
        });
    }
    parts.join(", ")
}
