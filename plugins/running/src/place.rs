//! Finding time for a run: the first free slot that fits it, preparation
//! included.

use diurna_sdk::prelude::*;

use crate::model::{run_type, runs};

/// Where the planner starts looking each day: 06:00.
const DAY_START: Minutes = 6 * 60;
/// Where the planner stops: 21:00.
const DAY_END: Minutes = 21 * 60;
/// Today's start is rounded up to a multiple of this many minutes.
const NOW_STEP: Minutes = 5;

/// The longest run (with preparation) that fits a day's window, in minutes.
pub(crate) const MAX_RUN_MINUTES: Minutes = DAY_END - DAY_START;

/// A run looking for a day.
pub(crate) struct Wanted {
    /// Preferred weekday, Monday = 0.
    pub day: usize,
    /// Minutes the run occupies, warm-up and cool-down included.
    pub len: Minutes,
    /// Whether the run is hard (tempo, intervals, long).
    pub hard: bool,
}

/// Why a run is not on its preferred day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Moved {
    /// It is on its preferred day.
    No,
    /// The preferred day has no room.
    NoRoom,
    /// The preferred day is next to another hard run and a better one exists.
    HardNeighbour,
}

/// Where a run lands.
pub(crate) struct Placed {
    /// The day.
    pub date: Date,
    /// Where the occupied time starts.
    pub start: Minutes,
    /// Whether and why it moved off its preferred day.
    pub moved: Moved,
}

/// Places runs on the days of the weeks being planned, remembering which days
/// are taken and where the hard runs are (those already in the calendar and
/// those placed so far, across weeks).
pub(crate) struct Placer<'a> {
    ctx: &'a Context,
    days: [Date; 7],
    /// Per weekday of the current week: reserved by a run (placed or waiting).
    reserved: [bool; 7],
    /// Dates with a hard run.
    hard_dates: Vec<Date>,
}

impl<'a> Placer<'a> {
    /// A placer that knows the hard runs of the context.
    pub(crate) fn new(ctx: &'a Context) -> Self {
        let hard_dates = runs(ctx)
            .filter(|r| run_type(r).is_some_and(|t| t.is_hard()))
            .map(|r| r.date)
            .collect();
        Placer {
            ctx,
            days: Week::containing(&ctx.today).days(),
            reserved: [false; 7],
            hard_dates,
        }
    }

    /// Starts `week`, whose `reserved` weekdays belong to its planned runs.
    pub(crate) fn start_week(&mut self, week: Week, reserved: [bool; 7]) {
        self.days = week.days();
        self.reserved = reserved;
    }

    /// Start of the earliest slot of `len` minutes on weekday `day`, if any.
    /// Today's slots start no earlier than now. Nothing before today or after
    /// the horizon qualifies.
    fn first_fit(&self, day: usize, len: Minutes) -> Option<Minutes> {
        let date = self.days[day];
        if date < self.ctx.today || date > self.ctx.horizon_end {
            return None;
        }
        let earliest = if date == self.ctx.today {
            self.ctx.now.max(0).saturating_add(NOW_STEP - 1) / NOW_STEP * NOW_STEP
        } else {
            0
        };
        let opts = SlotOptions {
            day_start: DAY_START,
            day_end: DAY_END,
            min_minutes: 1,
        };
        self.ctx
            .free_slots_with([date], &opts)
            .into_iter()
            .find_map(|slot| {
                let start = slot.span.start.max(earliest);
                (start.saturating_add(len) <= slot.span.end).then_some(start)
            })
    }

    /// Whether a hard run is on `day` or on a day next to it.
    fn next_to_hard(&self, day: usize) -> bool {
        let date = self.days[day];
        [-1, 0, 1].iter().any(|offset| {
            date.add_days(*offset)
                .is_ok_and(|d| self.hard_dates.contains(&d))
        })
    }

    /// Places `wanted` on its day, or on the nearest unreserved day with room
    /// (the earlier one on a tie). A hard run prefers days away from other
    /// hard runs, its own preferred day included: it leaves a preferred day
    /// next to a hard run if a better day has room. `None` if no day has room,
    /// or the preferred day is already behind us.
    pub(crate) fn place(&mut self, wanted: &Wanted) -> Option<Placed> {
        if self.days[wanted.day] < self.ctx.today {
            return None;
        }
        let mut others: Vec<usize> = (0..7)
            .filter(|d| *d != wanted.day && !self.reserved[*d])
            .collect();
        others.sort_by_key(|d| (d.abs_diff(wanted.day), *d));
        let all: Vec<usize> = std::iter::once(wanted.day).chain(others).collect();
        let spaced = |d: &usize| !wanted.hard || !self.next_to_hard(*d);
        let order: Vec<usize> = all
            .iter()
            .copied()
            .filter(spaced)
            .chain(all.iter().copied().filter(|d| !spaced(d)))
            .collect();
        let (day, start) = order
            .into_iter()
            .find_map(|d| self.first_fit(d, wanted.len).map(|s| (d, s)))?;
        self.reserved[day] = true;
        if wanted.hard {
            self.hard_dates.push(self.days[day]);
        }
        let moved = if day == wanted.day {
            Moved::No
        } else if self.first_fit(wanted.day, wanted.len).is_some() {
            Moved::HardNeighbour
        } else {
            Moved::NoRoom
        };
        Some(Placed {
            date: self.days[day],
            start,
            moved,
        })
    }
}
