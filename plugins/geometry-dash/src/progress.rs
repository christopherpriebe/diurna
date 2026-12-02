//! Progress per level: the best run from 0, the longest run, completions,
//! play time, and the trend the planner sizes the week from.

use std::cmp::Reverse;

use diurna_sdk::prelude::*;

use crate::levels::{LevelRef, Levels};
use crate::model::{History, LevelPlay, Session};
use crate::runs::Run;
use crate::settings::Settings;

/// How many of the latest played sessions on a level the trend looks at.
pub(crate) const TREND_SESSIONS: usize = 4;

/// Everything the history says about one level.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LevelSummary {
    /// What identifies the level.
    pub key: String,
    /// The level, spelled as in its latest session.
    pub name: String,
    /// Index (in the time-ordered sessions given to [`level_summaries`]) of
    /// the latest session that played it, for ordering.
    pub last_session: usize,
    /// How many of them have a run from 0 on it: the sessions the trend
    /// reads. Sessions without one (no runs, or only start-position runs) say
    /// nothing about progress and are left out.
    pub informative: usize,
    /// The best run from 0 (its end percent), if any.
    pub best: Option<f64>,
    /// The longest run of any start.
    pub longest: Option<Run>,
    /// Runs from 0 to 100.
    pub completions: usize,
    /// Minutes of play time that are known (shares or a lone level).
    pub known_minutes: i32,
    /// Sessions whose time on this level is not known because it was shared
    /// with other levels without a share given.
    pub shared_sessions: usize,
    /// Sessions whose time on this level is not known because no actual span
    /// was logged.
    pub unlogged_sessions: usize,
    /// How many of the latest [`TREND_SESSIONS`] sessions with a run from 0 set a
    /// record.
    pub recent_records: usize,
}

impl LevelSummary {
    /// Whether the level has been completed.
    pub(crate) fn completed(&self) -> bool {
        self.completions > 0
    }
}

/// A summary while the sessions are walked in time order.
struct Walk {
    summary: LevelSummary,
    /// Per informative session on the level, oldest first: did it set a
    /// record?
    records: Vec<bool>,
}

impl Walk {
    /// Starts the walk of the level that `play` is of, before any session is
    /// added.
    fn new(play: &LevelPlay) -> Walk {
        Walk {
            summary: LevelSummary {
                key: play.key.clone(),
                name: play.name.clone(),
                last_session: 0,
                informative: 0,
                best: None,
                longest: None,
                completions: 0,
                known_minutes: 0,
                shared_sessions: 0,
                unlogged_sessions: 0,
                recent_records: 0,
            },
            records: Vec::new(),
        }
    }

    /// Adds what `play` (in the session at index `session`) contributes.
    fn add(&mut self, session: usize, play: &LevelPlay) {
        let s = &mut self.summary;
        s.name = play.name.clone();
        s.last_session = session;
        match (play.minutes, play.shared) {
            (Some(m), _) => s.known_minutes = s.known_minutes.saturating_add(m),
            (None, true) => s.shared_sessions += 1,
            (None, false) => s.unlogged_sessions += 1,
        }
        let best_here = play
            .runs
            .iter()
            .filter(|r| r.starts_at_zero())
            .map(|r| r.end)
            .reduce(f64::max);
        if let Some(best_here) = best_here {
            s.informative += 1;
            self.records
                .push(s.best.is_some_and(|before| best_here > before));
            s.best = Some(s.best.map_or(best_here, |before| before.max(best_here)));
        }
        for run in &play.runs {
            s.completions += usize::from(run.completes());
            if s.longest.is_none_or(|l| run.length() > l.length()) {
                s.longest = Some(*run);
            }
        }
    }

    /// The finished summary.
    fn finish(mut self) -> LevelSummary {
        self.summary.recent_records = self
            .records
            .iter()
            .rev()
            .take(TREND_SESSIONS)
            .filter(|r| **r)
            .count();
        self.summary
    }
}

/// The summaries of every level played in `sessions` (time ordered), most
/// recently played first.
///
/// A session sets a record when its best run from 0 beats the best of an
/// earlier session on the level. The first visible session with a run from 0
/// is the baseline, not a record.
pub(crate) fn level_summaries(sessions: &[Session]) -> Vec<LevelSummary> {
    let mut walks: Vec<Walk> = Vec::new();
    for (at, session) in sessions.iter().enumerate().filter(|(_, s)| s.played) {
        for play in &session.levels {
            let walk = walks
                .iter()
                .position(|w| w.summary.key == play.key)
                .unwrap_or_else(|| {
                    walks.push(Walk::new(play));
                    walks.len() - 1
                });
            walks[walk].add(at, play);
        }
    }
    let mut summaries: Vec<LevelSummary> = walks.into_iter().map(Walk::finish).collect();
    summaries.sort_by_key(|s| Reverse(s.last_session));
    summaries
}

/// The level in play: the setting, else the last level of the latest played
/// session (its runs, or its planned level when it has none).
pub(crate) fn current_level(
    sessions: &[Session],
    settings: &Settings,
    levels: &Levels,
) -> Option<LevelRef> {
    settings
        .level
        .as_deref()
        .map(|key| levels.entry_ref(key))
        .or_else(|| {
            sessions
                .iter()
                .rev()
                .filter(|s| s.played)
                .find_map(|s| s.levels.last())
                .map(|l| LevelRef {
                    key: l.key.clone(),
                    name: l.name.clone(),
                })
        })
}

/// Where the user stands on the current level.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Progress {
    /// The level's name, see [`current_level`].
    pub level: Option<String>,
    /// What a proposal writes in its `level` field: a ref to the level's
    /// entry. None when the level has no entry (a ref to an entry that is
    /// gone), which a proposal cannot refer to.
    pub level_field: Option<FieldValue>,
    /// How many sessions with a run from 0 it has (the ones the trend reads).
    pub logged: usize,
    /// How many of the latest [`TREND_SESSIONS`] set a record.
    pub recent_records: usize,
    /// The best run from 0, if any.
    pub best: Option<f64>,
    /// Whether a 0 to 100 run is logged: the level is done.
    pub completed: bool,
}

impl Progress {
    /// Reads the progress out of the sessions in `ctx`.
    pub(crate) fn read(ctx: &Context, settings: &Settings) -> Progress {
        let (from, to) = History::range(ctx);
        let History { sessions, levels } = History::within(ctx, from, to);
        let level = current_level(&sessions, settings, &levels);
        let summary = level.as_ref().and_then(|l| {
            level_summaries(&sessions)
                .into_iter()
                .find(|s| s.key == l.key)
        });
        let level_field = level
            .as_ref()
            .filter(|l| levels.entry(&l.key).is_some())
            .map(|l| FieldValue::Ref(l.key.clone()));
        Progress {
            logged: summary.as_ref().map_or(0, |s| s.informative),
            recent_records: summary.as_ref().map_or(0, |s| s.recent_records),
            best: summary.as_ref().and_then(|s| s.best),
            completed: summary.as_ref().is_some_and(LevelSummary::completed),
            level: level.as_ref().map(|l| levels.display(l)),
            level_field,
        }
    }
}
