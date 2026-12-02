//! Reading climbing items: sessions, their climbs and targets, and the
//! minutes on the calendar's clock.

use diurna_sdk::prelude::*;

use crate::climbs::{parse_targets, Climb};
use crate::grade::Grade;
use crate::rows;

/// Id of the plugin, the namespace its field values are stored under.
pub(crate) const PLUGIN_ID: &str = "climbing";
/// Full id of the session item type.
pub(crate) const SESSION_TYPE_ID: &str = "climbing/session";

/// The climbs of a session, and the rows that could not be read. A `climbs`
/// value that is not rows holds no climbs.
fn read_climbs(item: &Item) -> (Vec<Climb>, Vec<EntryError>) {
    match item.field(PLUGIN_ID, rows::CLIMBS, Phase::Actual) {
        Some(FieldValue::Rows(list)) => rows::read(list),
        _ => (Vec::new(), Vec::new()),
    }
}

/// One session item, boiled down to what the rules and stats read.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Session {
    /// The item's id.
    pub id: String,
    /// The day.
    pub date: Date,
    /// Planned time.
    pub planned: Span,
    /// Actual time, if logged.
    pub actual: Option<Span>,
    /// Whether the session was played: it has an actual span or a readable
    /// climb.
    pub played: bool,
    /// The climbs that could be read.
    pub climbs: Vec<Climb>,
    /// The grades aimed for (plan), for a session not played yet.
    pub targets: Vec<Grade>,
    /// The `climbs` rows that could not be read.
    pub climb_errors: Vec<EntryError>,
    /// The `target` entries that could not be read.
    pub target_errors: Vec<EntryError>,
}

impl Session {
    /// Reads `item`.
    pub(crate) fn of(item: &Item) -> Session {
        let (climbs, climb_errors) = read_climbs(item);
        let (targets, target_errors) = item
            .field_text(PLUGIN_ID, "target", Phase::Plan)
            .map(parse_targets)
            .unwrap_or_default();
        Session {
            id: item.id.clone(),
            date: item.date,
            planned: item.planned,
            actual: item.actual,
            played: item.actual.is_some() || !climbs.is_empty(),
            climbs,
            targets,
            climb_errors,
            target_errors,
        }
    }

    /// When it started on the calendar's clock, in minutes since the epoch
    /// day 0: the actual start if logged, else the planned one.
    pub(crate) fn start_at(&self) -> i64 {
        at(self.date, self.actual.unwrap_or(self.planned).start)
    }

    /// When it ended, as [`Session::start_at`].
    pub(crate) fn end_at(&self) -> i64 {
        at(self.date, self.actual.unwrap_or(self.planned).end)
    }
}

/// Minutes `minutes` after the midnight of `date`, counted from the epoch.
fn at(date: Date, minutes: Minutes) -> i64 {
    date.to_epoch_days() * i64::from(MINUTES_PER_DAY) + i64::from(minutes)
}

/// The sessions of the context in time order (date, planned start, id).
pub(crate) fn sessions(ctx: &Context) -> Vec<Session> {
    let mut items: Vec<&Item> = ctx
        .items
        .iter()
        .filter(|i| i.type_id == SESSION_TYPE_ID)
        .collect();
    items.sort_by(|a, b| (a.date, a.planned.start, &a.id).cmp(&(b.date, b.planned.start, &b.id)));
    items.into_iter().map(Session::of).collect()
}
