//! Reading practice items: sessions, levels played and number formatting.

use diurna_sdk::prelude::*;

use crate::collection::read_entries;
use crate::levels::{LevelRef, Levels};
use crate::rows::{self, RunRow};
use crate::runs::Run;

/// Id of the plugin, the namespace its field values are stored under.
pub(crate) const PLUGIN_ID: &str = "geometry-dash";
/// Full id of the practice item type.
pub(crate) const PRACTICE_TYPE_ID: &str = "geometry-dash/practice";
/// Full id of the sleep plugin's night item type (a built-in, D22).
pub(crate) use diurna_sdk::builtin::SLEEP_NIGHT_TYPE_ID as NIGHT_TYPE_ID;

/// The practice items of the context, in the order given.
pub(crate) fn practice_items(ctx: &Context) -> impl Iterator<Item = &Item> {
    ctx.items.iter().filter(|i| i.type_id == PRACTICE_TYPE_ID)
}

/// What one session played of one level.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LevelPlay {
    /// What identifies the level.
    pub key: String,
    /// The level as written.
    pub name: String,
    /// Minutes spent on it, if known: the time of its rows, or the whole
    /// session when it is the only level and the session has an actual span.
    pub minutes: Option<i32>,
    /// Whether the time is unknown because the session was shared with other
    /// levels without a time given (as opposed to not logged at all).
    pub shared: bool,
    /// The runs.
    pub runs: Vec<Run>,
}

impl LevelPlay {
    /// A play with `runs` and `minutes` as given. `shared` is left unset: it
    /// depends on the whole session.
    fn new(level: LevelRef, minutes: Option<i32>, runs: Vec<Run>) -> LevelPlay {
        LevelPlay {
            key: level.key,
            name: level.name,
            minutes,
            shared: false,
            runs,
        }
    }
}

/// One practice item, boiled down to what the planner, rules and stats read.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Session {
    /// The item's id.
    pub id: String,
    /// The day.
    pub date: Date,
    /// The planned time, for ordering within a day and for the bedtime rule.
    pub planned: Span,
    /// Whether the session was played: it has an actual span or any runs.
    pub played: bool,
    /// Minutes of the actual span, if logged.
    pub minutes: Option<i32>,
    /// The levels played, one per level named in `runs` (repeats merged), or
    /// the planned level alone when the session has no runs.
    pub levels: Vec<LevelPlay>,
}

impl Session {
    /// Reads `item`; `levels` is the level list its refs point into.
    pub(crate) fn of(item: &Item, levels: &Levels) -> Session {
        let mut plays = logged_plays(item, levels);
        let minutes = item.actual.map(|a| a.duration());
        let played = item.actual.is_some()
            || plays
                .iter()
                .any(|l| !l.runs.is_empty() || l.minutes.is_some());
        if plays.is_empty() && played {
            plays.extend(planned_play(item, levels));
        }
        share_time(&mut plays, minutes);
        Session {
            id: item.id.clone(),
            date: item.date,
            planned: item.planned,
            played,
            minutes,
            levels: plays,
        }
    }
}

/// What the `runs` field of `item` says was played: its rows, merged by level.
fn logged_plays(item: &Item, levels: &Levels) -> Vec<LevelPlay> {
    let Some(rows) = run_rows(item) else {
        return Vec::new();
    };
    merged(rows.into_iter().map(|row| {
        let runs = row.run.into_iter().collect();
        LevelPlay::new(levels.entry_ref(&row.level), row.minutes, runs)
    }))
}

/// The level the session planned, as a play with no runs and no time, for a
/// played session whose `runs` name no level.
fn planned_play(item: &Item, levels: &Levels) -> Option<LevelPlay> {
    match item.field(PLUGIN_ID, "level", Phase::Plan)? {
        FieldValue::Ref(key) => Some(LevelPlay::new(levels.entry_ref(key), None, Vec::new())),
        _ => None,
    }
}

/// Gives the session's actual `minutes` to the only level played; with
/// several, a level without a time of its own is marked `shared`.
fn share_time(plays: &mut [LevelPlay], minutes: Option<i32>) {
    let several = plays.len() > 1;
    for play in plays {
        if several {
            play.shared = play.minutes.is_none();
        } else {
            play.minutes = play.minutes.or(minutes);
        }
    }
}

/// `plays` with the plays of one level merged (times added, runs joined in the
/// order written), in the order each level first appears.
fn merged(plays: impl IntoIterator<Item = LevelPlay>) -> Vec<LevelPlay> {
    let mut merged: Vec<LevelPlay> = Vec::new();
    for play in plays {
        match merged.iter_mut().find(|p| p.key == play.key) {
            Some(into) => {
                into.minutes = match (into.minutes, play.minutes) {
                    (None, other) | (other, None) => other,
                    (Some(a), Some(b)) => Some(a.saturating_add(b)),
                };
                into.runs.extend(play.runs);
            }
            None => merged.push(play),
        }
    }
    merged
}

/// The rows of the `runs` field of `item`, read; `None` when the item has no
/// `runs` rows.
pub(crate) fn run_rows(item: &Item) -> Option<Vec<RunRow>> {
    match item.field(PLUGIN_ID, rows::RUNS, Phase::Actual) {
        Some(FieldValue::Rows(list)) => Some(rows::read(list)),
        _ => None,
    }
}

/// The practice items of the context in time order (date, planned start,
/// id).
pub(crate) fn practice_items_in_order(ctx: &Context) -> Vec<&Item> {
    let mut items: Vec<&Item> = practice_items(ctx).collect();
    items.sort_by(|a, b| (a.date, a.planned.start, &a.id).cmp(&(b.date, b.planned.start, &b.id)));
    items
}

/// The sessions of the context in time order, and its level list.
pub(crate) struct History {
    /// The sessions, in time order.
    pub sessions: Vec<Session>,
    /// The level list.
    pub levels: Levels,
}

impl History {
    /// Reads the practice sessions of `ctx`, whatever their date.
    pub(crate) fn of(ctx: &Context) -> History {
        History::from_items(ctx, &practice_items_in_order(ctx))
    }

    /// Reads the practice sessions of `ctx` dated from `from` to `to`, both
    /// included: the range the plugin's history request covers. `summarize`
    /// gets the items of the view on top of that, so what must not depend on
    /// the view (where you stand, which names go with which IDs) reads only
    /// this.
    pub(crate) fn within(ctx: &Context, from: Date, to: Date) -> History {
        let items: Vec<&Item> = practice_items_in_order(ctx)
            .into_iter()
            .filter(|i| i.date >= from && i.date <= to)
            .collect();
        History::from_items(ctx, &items)
    }

    /// The history range of `ctx`, from the plugin's history request:
    /// [`DAYS_BACK`](crate::planner::DAYS_BACK) days before today to
    /// [`DAYS_AHEAD`](crate::planner::DAYS_AHEAD) after.
    pub(crate) fn range(ctx: &Context) -> (Date, Date) {
        let back = ctx
            .today
            .add_days(-i64::from(crate::planner::DAYS_BACK))
            .unwrap_or(ctx.today);
        let ahead = ctx
            .today
            .add_days(i64::from(crate::planner::DAYS_AHEAD))
            .unwrap_or(ctx.today);
        (back, ahead)
    }

    fn from_items(ctx: &Context, items: &[&Item]) -> History {
        let levels = Levels::new(read_entries(ctx));
        let sessions = items
            .iter()
            .map(|item| Session::of(item, &levels))
            .collect();
        History { sessions, levels }
    }
}

/// A percent with at most one decimal and no trailing `.0`: `52`, `52.5`.
pub(crate) fn fmt_pct(n: f64) -> String {
    let text = format!("{n:.1}");
    text.strip_suffix(".0").map_or(text.clone(), str::to_owned)
}
