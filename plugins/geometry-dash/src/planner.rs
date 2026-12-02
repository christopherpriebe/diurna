//! The planner: sizes the current and the next week from progress, picks the
//! days, and places each session in free time.

use diurna_sdk::builtin::{BLOCK_TYPE_ID, EVENT_TYPE_ID};
use diurna_sdk::prelude::*;

use crate::model::{practice_items, NIGHT_TYPE_ID, PLUGIN_ID, PRACTICE_TYPE_ID};
use crate::progress::Progress;
use crate::settings::{Settings, DAY_LABELS};
use crate::sizing::{is_stall_focus, size, Sizing};

/// How many days before today the plugin asks to see items. Long enough to
/// find the best percent of a level that has been in progress for weeks.
pub(crate) const DAYS_BACK: u32 = 90;
/// How many days after today the plugin asks to see items.
pub(crate) const DAYS_AHEAD: u32 = 14;
/// The types the plugin asks to see.
pub(crate) const HISTORY_TYPES: [&str; 4] = [
    PRACTICE_TYPE_ID,
    NIGHT_TYPE_ID,
    EVENT_TYPE_ID,
    BLOCK_TYPE_ID,
];

/// Today's start is rounded up to a multiple of this many minutes.
const NOW_STEP: Minutes = 5;

/// The weekdays (Monday = 0) that get a session when `sessions` of the
/// `days` practice days are used: all of them, or evenly spread ones.
fn spread(days: &[usize], sessions: usize) -> Vec<usize> {
    if sessions >= days.len() {
        return days.to_vec();
    }
    (0..sessions)
        .map(|i| days[(2 * i + 1) * days.len() / (2 * sessions)])
        .collect()
}

/// Proposals for the current week (from today on) and the next.
pub(crate) fn plan(ctx: &Context, settings: &Settings) -> Vec<Proposal> {
    let progress = Progress::read(ctx, settings);
    let practice_days = settings.practice_day_indices();
    let Some(sizing) = size(&progress, settings, practice_days.len()) else {
        return Vec::new();
    };
    let weekdays = spread(&practice_days, sizing.sessions);
    let current = Week::containing(&ctx.today);
    let mut placer = Placer::new(ctx, settings);
    let mut proposals = Vec::new();
    for week in [current, current.next()] {
        proposals.extend(plan_week(
            ctx,
            &mut placer,
            &progress,
            &sizing,
            &weekdays,
            week,
        ));
    }
    proposals
}

/// One slot of a week: a session wanted on a weekday.
struct Slot {
    /// The stable key, `gd:2026-W43:1`.
    key: String,
    /// The preferred weekday, Monday = 0.
    day: usize,
}

/// The slots of `week`: one per entry of `days` (the weekdays chosen by
/// [`spread`]), keyed by position.
fn week_slots(week: Week, days: &[usize]) -> Vec<Slot> {
    days.iter()
        .enumerate()
        .map(|(i, day)| Slot {
            key: format!("gd:{}:{}", week.key(), i + 1),
            day: *day,
        })
        .collect()
}

/// Whether `item` was accepted from the proposal of `slot`.
fn accepted_from(item: &Item, slot: &Slot) -> bool {
    item.source.as_deref() == Some(slot.key.as_str())
}

/// Which slots of a week the existing practice items already fill.
struct Claims {
    /// Per slot: whether an item stands for it.
    consumed: Vec<bool>,
    /// Items of the week that match no slot (sessions by hand).
    extras: usize,
}

impl Claims {
    /// Matches every practice item to at most one slot: by the key it was
    /// accepted from first (wherever it was moved to, even into another
    /// week), then by its date within the `week`'s `dates`.
    fn of(ctx: &Context, slots: &[Slot], dates: &[Date; 7], in_week: &[&Item]) -> Claims {
        let mut consumed = vec![false; slots.len()];
        for item in practice_items(ctx) {
            if let Some(i) = slots.iter().position(|s| accepted_from(item, s)) {
                consumed[i] = true;
            }
        }
        let mut extras = 0;
        for item in in_week {
            if slots.iter().any(|s| accepted_from(item, s)) {
                continue;
            }
            match (0..slots.len()).find(|i| !consumed[*i] && dates[slots[*i].day] == item.date) {
                Some(i) => consumed[i] = true,
                None => extras += 1,
            }
        }
        Claims { consumed, extras }
    }
}

/// Whether the week already has a stall focus: one of ours on a session of
/// the week, or any focus on a session accepted from this week's proposals
/// (which the user may have reworded).
fn has_stall_focus(ctx: &Context, slots: &[Slot], in_week: &[&Item]) -> bool {
    in_week.iter().any(|i| {
        i.field_text(PLUGIN_ID, "focus", Phase::Plan)
            .is_some_and(is_stall_focus)
    }) || practice_items(ctx).any(|i| {
        i.field_text(PLUGIN_ID, "focus", Phase::Plan).is_some()
            && slots.iter().any(|s| accepted_from(i, s))
    })
}

/// The proposals of one week.
///
/// Every practice item of the week is matched to at most one slot (see
/// [`Claims`]). An item that matches none is an extra, a session by hand that
/// still counts towards the week. Slots left open are proposed, except that
/// extras first stand in for open slots that are already behind us, and only
/// then take the last open slots.
fn plan_week(
    ctx: &Context,
    placer: &mut Placer,
    progress: &Progress,
    sizing: &Sizing,
    days: &[usize],
    week: Week,
) -> Vec<Proposal> {
    let dates = week.days();
    let slots = week_slots(week, days);
    let in_week: Vec<&Item> = practice_items(ctx)
        .filter(|i| week.contains(&i.date))
        .collect();
    let Claims { consumed, extras } = Claims::of(ctx, &slots, &dates, &in_week);

    let open = open_slots(&slots, &consumed, &dates, ctx.today, extras);

    // Days with a session, and days a taken slot has left empty (a session
    // accepted from it and moved): those go first when another slot needs a
    // new day.
    let taken: Vec<Date> = in_week.iter().map(|i| i.date).collect();
    let vacated = vacated_days(&slots, &consumed, &dates, &taken);
    placer.start_week(
        week,
        taken
            .iter()
            .copied()
            .chain(slots.iter().map(|s| dates[s.day])),
        &taken,
        &vacated,
    );

    // The focus goes on the first session proposed, unless the week has one.
    let mut focus = sizing
        .focus
        .clone()
        .filter(|_| !has_stall_focus(ctx, &slots, &in_week));
    open.into_iter()
        .filter_map(|slot| {
            let day_taken = taken.contains(&dates[slot.day]);
            let placed = placer.place(slot.day, sizing.minutes)?;
            let mut reason = sizing.reason.clone();
            if placed.day != slot.day {
                let why = if day_taken {
                    "a session is already there"
                } else {
                    "no room"
                };
                reason.push_str(&format!(" Moved from {}: {why}.", DAY_LABELS[slot.day]));
            }
            Some(proposal(
                progress,
                slot,
                &placed,
                sizing.minutes,
                reason,
                focus.take(),
            ))
        })
        .collect()
}

/// The slots of a week that are left to propose: those no item stands for,
/// except that `extras` (sessions by hand) first stand in for slots already
/// behind `today`, and only then take the last open slots.
fn open_slots<'s>(
    slots: &'s [Slot],
    consumed: &[bool],
    dates: &[Date; 7],
    today: Date,
    extras: usize,
) -> Vec<&'s Slot> {
    let (past, mut open): (Vec<&Slot>, Vec<&Slot>) = slots
        .iter()
        .zip(consumed)
        .filter(|(_, consumed)| !**consumed)
        .map(|(slot, _)| slot)
        .partition(|s| dates[s.day] < today);
    open.truncate(open.len().saturating_sub(extras.saturating_sub(past.len())));
    open
}

/// The dates of slots an item stands for whose day has no session (the item
/// was accepted from the slot and moved), given the `taken` session dates.
fn vacated_days(slots: &[Slot], consumed: &[bool], dates: &[Date; 7], taken: &[Date]) -> Vec<Date> {
    slots
        .iter()
        .zip(consumed)
        .filter(|(s, consumed)| **consumed && !taken.contains(&dates[s.day]))
        .map(|(s, _)| dates[s.day])
        .collect()
}

/// The proposal for `slot` at `placed`.
fn proposal(
    progress: &Progress,
    slot: &Slot,
    placed: &Placed,
    minutes: i32,
    reason: String,
    focus: Option<String>,
) -> Proposal {
    let title = progress
        .level
        .as_ref()
        .map_or_else(|| "GD session".to_owned(), |l| format!("Practice: {l}"));
    let mut proposal = Proposal::new(
        &slot.key,
        PRACTICE_TYPE_ID,
        title,
        placed.date,
        Span::new(placed.start, placed.start + minutes),
        reason,
    );
    if let Some(level) = &progress.level_field {
        proposal = proposal.field("level", level.clone());
    }
    if let Some(focus) = focus {
        proposal = proposal.field("focus", FieldValue::Text(focus));
    }
    proposal
}

/// Where a session landed.
struct Placed {
    /// The weekday, Monday = 0.
    day: usize,
    /// The date.
    date: Date,
    /// Start, in minutes from midnight.
    start: Minutes,
}

/// Finds free time for sessions, one per day, week by week.
struct Placer<'a> {
    ctx: &'a Context,
    settings: &'a Settings,
    days: [Date; 7],
    /// Dates that already have a session or are kept for one.
    reserved: Vec<Date>,
    /// Dates that already have a session.
    taken: Vec<Date>,
    /// Free days of the week that an accepted session left behind.
    vacated: Vec<Date>,
}

impl<'a> Placer<'a> {
    fn new(ctx: &'a Context, settings: &'a Settings) -> Self {
        Placer {
            ctx,
            settings,
            days: Week::containing(&ctx.today).days(),
            reserved: Vec::new(),
            taken: Vec::new(),
            vacated: Vec::new(),
        }
    }

    /// Starts `week`. The `reserved` dates are not offered to moved
    /// sessions and the `taken` ones do not get a session on their own day
    /// either. The `vacated` days are preferred when a session has to move.
    fn start_week(
        &mut self,
        week: Week,
        reserved: impl IntoIterator<Item = Date>,
        taken: &[Date],
        vacated: &[Date],
    ) {
        self.days = week.days();
        self.reserved = reserved
            .into_iter()
            .filter(|d| !vacated.contains(d))
            .collect();
        self.taken = taken.to_vec();
        self.vacated = vacated.to_vec();
    }

    /// Start of the earliest slot of `len` minutes on weekday `day`, if any:
    /// inside the practice window, ending a wind-down before bedtime, after
    /// now when `day` is today. Nothing before today or after the horizon
    /// qualifies.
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
        let latest_end = self
            .ctx
            .bedtime_on(NIGHT_TYPE_ID, date)
            .map_or(self.settings.window_end, |b| {
                self.settings.window_end.min(b - self.settings.wind_down)
            });
        let opts = SlotOptions {
            day_start: self.settings.window_start,
            day_end: latest_end,
            min_minutes: len,
        };
        self.ctx
            .free_slots_with([date], &opts)
            .into_iter()
            .find_map(|slot| {
                let start = slot.span.start.max(earliest);
                (start.saturating_add(len) <= slot.span.end).then_some(start)
            })
    }

    /// Places a session of `len` minutes on weekday `day`, or on the nearest
    /// day of the week that has no session and has room (a vacated day first,
    /// then the earlier one on a tie). `None` when the day is behind us or no
    /// day has room.
    fn place(&mut self, day: usize, len: Minutes) -> Option<Placed> {
        if self.days[day] < self.ctx.today {
            return None;
        }
        let mut others: Vec<usize> = (0..7)
            .filter(|d| *d != day && !self.reserved.contains(&self.days[*d]))
            .collect();
        others.sort_by_key(|d| (!self.vacated.contains(&self.days[*d]), d.abs_diff(day), *d));
        let own = (!self.taken.contains(&self.days[day])).then_some(day);
        let (found, start) = own
            .into_iter()
            .chain(others)
            .find_map(|d| self.first_fit(d, len).map(|s| (d, s)))?;
        let date = self.days[found];
        self.reserved.push(date);
        Some(Placed {
            day: found,
            date,
            start,
        })
    }
}
