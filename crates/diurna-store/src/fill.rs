//! The fill: proposing, applying and declining placements of todos in blocks,
//! and how full each block is.
//!
//! The policy is the pure [`diurna_core::tasks::fill`]; this module gathers
//! its inputs from the database and carries out the result. It is the store
//! half of D59, and everything here is CLI-ready: the store has no clock, so
//! callers pass `today` and `now` (minutes after local midnight of `today`).
//!
//! # What goes in
//!
//! - **Units** are the *pool* (see the `todo_tree` module): open leaves that
//!   no link to an occurrence that has not ended covers, which includes
//!   carried-over leaves, among them those whose block ended earlier today.
//!   Only those with an estimate are offered. Due date and priority are the
//!   effective ones, and creation order breaks ties.
//! - **Targets** are the `core/block` occurrences from `today` through
//!   `today + FILL_HORIZON_DAYS` whose merged `core`/`open` plan field is
//!   on for that day (a series-level value, with a per-day override winning)
//!   and that have not ended. Only occurrences that *start* on or after
//!   `today` count; a block that began yesterday and runs past midnight is not
//!   offered.
//! - **Skips** are the rows of `todo_fill_skips` ("Not in this block").
//!
//! # Block load
//!
//! [`BlockLoad`] describes one block occurrence:
//!
//! - `planned_min` is its planned length, and `remaining_min` is what is left
//!   of it as of `now`: all of it before it starts, the time up to its end
//!   while it runs, and nothing once it has ended.
//! - `assigned_min` is the remaining estimate of the open todos linked to the
//!   occurrence. A linked parent counts the estimates of the open leaves its
//!   link covers; if it covers leaves but none has an estimate, its own
//!   estimate (the guess) counts; if it covers no open leaves, it counts
//!   nothing, so work linked elsewhere is never counted twice. A descendant
//!   with a link of its own counts with that link. Done todos and todos
//!   without an estimate count zero.
//! - `free_min` is `remaining_min - assigned_min`, never below zero. It is also
//!   the capacity the fill sees.
//! - `linked_open` and `linked_done` count the *leaves* the occurrence
//!   covers: its own linked leaves plus the leaves under linked parents whose
//!   nearest link is this occurrence. A linked parent is not counted itself,
//!   so a parent with five leaves, two of them done, reads 3 open and 2
//!   done. (A leaf is an open todo without open children, or a done todo
//!   without children.)
//!
//! Events inside a block are ignored.
//!
//! # Skips
//!
//! A skip is keyed by (todo, item, date), the occurrence, so nothing is
//! cleaned up when a todo is completed or linked: the row only matters while
//! the todo is in the pool, and it is harmless otherwise. If the todo falls
//! back into the pool later it still will not be offered that block. Rows go
//! away with their todo or item (foreign key cascade) and with a skipped
//! occurrence, and undo restores them with it. The fill reads only skips dated `today` or later.
//!
//! A skip follows its occurrence. It is a per-day table in the registry
//! (`day_tables.rs`), so detaching one day of a series ("this only") hands
//! that day's skips to the one-off, splitting it ("this and later") hands the
//! later ones to the new series, moving an occurrence takes them to its new
//! day, restoring a detached day gives them back, and skipping an occurrence
//! deletes them. The todo is never offered the same block again just because
//! it changed id.

use diurna_core::builtin::{BLOCK_TYPE_ID, CORE_PLUGIN_ID};
use diurna_core::tasks::{fill, Skip, Target, BLOCK_OPEN_FIELD, FILL_HORIZON_DAYS};
use diurna_core::{Date, Minutes, MINUTES_PER_DAY};
use diurna_sdk::{FieldValue, PluginData};
use rusqlite::{params, Connection};

pub use diurna_core::tasks::Unplaced;

use crate::columns::{collect_rows, date_col, SqlDate};
use crate::fields::fields_for_occurrences_in;
use crate::items::require_item;
use crate::occurrences::{occurrences_in, ItemOccurrence};
use crate::todo_tree::{Forest, LinkedWork, Moment};
use crate::todos::{link_in, require_todo};
use crate::{Store, StoreError};

/// A proposal to link a todo to an occurrence of a block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assignment {
    /// The todo to link.
    pub todo_id: String,
    /// The block item (a series id for a recurring block).
    pub item_id: String,
    /// The day of the occurrence.
    pub date: Date,
    /// Minutes it takes in the block: the todo's estimate.
    pub minutes: u32,
    /// Whether the day is after the todo's due date.
    pub late: bool,
}

/// A todo the fill could not place, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotPlaced {
    /// The todo.
    pub todo_id: String,
    /// The reason.
    pub reason: Unplaced,
}

/// How full one occurrence of a block is. See the module documentation for
/// how each number is worked out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockLoad {
    /// The block item (a series id for a recurring block).
    pub item_id: String,
    /// Title of the block.
    pub title: String,
    /// The day of the occurrence.
    pub date: Date,
    /// Planned start, in minutes after midnight of `date`.
    pub start_min: Minutes,
    /// Planned end, in minutes after midnight of `date` (may pass 1440).
    pub end_min: Minutes,
    /// Whether the occurrence is open for todos.
    pub open: bool,
    /// Open leaves it covers: its own linked leaves and the leaves under
    /// linked parents whose nearest link is this occurrence.
    pub linked_open: u32,
    /// Done leaves it covers, counted the same way.
    pub linked_done: u32,
    /// The planned length, `end_min - start_min`.
    pub planned_min: u32,
    /// What is left of the planned length as of `now`.
    pub remaining_min: u32,
    /// The remaining estimate of the open todos linked to it (see the module
    /// documentation).
    pub assigned_min: u32,
    /// `remaining_min - assigned_min`, floored at zero.
    pub free_min: u32,
}

/// The fill as of one moment: what it proposes, what it could not place and
/// the blocks it looked at. Nothing in it is stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FillPlan {
    /// Proposed links, most urgent todo first.
    pub assignments: Vec<Assignment>,
    /// Todos in the pool that have an estimate but got no block, most urgent
    /// first.
    pub unplaced: Vec<NotPlaced>,
    /// The load of the blocks the fill considered: open occurrences from
    /// today to the horizon that have not ended, in date and start order.
    pub blocks: Vec<BlockLoad>,
}

/// What [`Store::apply_fill`] did with the assignments it was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applied {
    /// The assignments that were linked, in the order given, as the current
    /// plan has them (its minutes and late flag, not the caller's).
    pub linked: Vec<Assignment>,
    /// The ones left alone because the current plan no longer proposes them
    /// (or repeats an earlier one for the same todo), in the order given.
    pub skipped: Vec<Assignment>,
}

impl From<diurna_core::tasks::Assignment> for Assignment {
    fn from(a: diurna_core::tasks::Assignment) -> Self {
        Self {
            todo_id: a.unit_id,
            item_id: a.item_id,
            date: a.date,
            minutes: a.minutes,
            late: a.late,
        }
    }
}

impl From<diurna_core::tasks::NotPlaced> for NotPlaced {
    fn from(n: diurna_core::tasks::NotPlaced) -> Self {
        Self {
            todo_id: n.unit_id,
            reason: n.reason,
        }
    }
}

/// Whether the merged plan fields of an occurrence switch `open` on.
fn is_open(data: &[PluginData]) -> bool {
    data.iter()
        .filter(|d| d.plugin == CORE_PLUGIN_ID)
        .flat_map(|d| &d.plan)
        .any(|f| f.key == BLOCK_OPEN_FIELD && f.value == FieldValue::Flag(true))
}

/// `minutes` as a count that cannot be negative.
fn non_negative(minutes: i64) -> u32 {
    u32::try_from(minutes.max(0)).unwrap_or(u32::MAX)
}

/// What is left of `occurrence` as of `now` minutes after midnight of
/// `today`: the whole planned span before it starts, the time up to its end
/// while it runs, zero once it has ended.
fn remaining_min(occurrence: &ItemOccurrence, today: Date, now: Minutes) -> u32 {
    let offset = today.days_until(occurrence.date) * i64::from(MINUTES_PER_DAY);
    let start = offset + i64::from(occurrence.planned.start);
    let end = offset + i64::from(occurrence.planned.end);
    non_negative(end - start.max(i64::from(now)))
}

/// The `todo_fill_skips` rows dated `today` or later (earlier days are never
/// targets).
fn load_skips(conn: &Connection, today: Date) -> Result<Vec<Skip>, StoreError> {
    let mut stmt =
        conn.prepare_cached("SELECT todo_id, item_id, date FROM todo_fill_skips WHERE date >= ?1")?;
    collect_rows(&mut stmt, [SqlDate(today)], |r| {
        let unit_id: String = r.get(0)?;
        let item_id: String = r.get(1)?;
        let key = format!("{unit_id}@{item_id}");
        let date = date_col(r, 2, "todo_fill_skips", &key)?;
        Ok(Skip {
            unit_id,
            item_id,
            date,
        })
    })
}

/// The fill's view of an open block: what the policy needs to know about it.
fn target_of(block: &BlockLoad) -> Target {
    Target {
        item_id: block.item_id.clone(),
        date: block.date,
        start_min: non_negative(i64::from(block.start_min)),
        remaining_min: block.remaining_min,
        capacity_min: block.free_min,
    }
}

/// The load of `occurrence`, given whether it is `open` and the work `linked`
/// to it.
fn block_load(
    occurrence: &ItemOccurrence,
    open: bool,
    linked: LinkedWork,
    today: Date,
    now: Minutes,
) -> BlockLoad {
    let remaining = remaining_min(occurrence, today, now);
    BlockLoad {
        item_id: occurrence.item_id.clone(),
        title: occurrence.title.clone(),
        date: occurrence.date,
        start_min: occurrence.planned.start,
        end_min: occurrence.planned.end,
        open,
        linked_open: linked.open,
        linked_done: linked.done,
        planned_min: non_negative(i64::from(occurrence.planned.duration())),
        remaining_min: remaining,
        assigned_min: linked.remaining_min,
        free_min: remaining.saturating_sub(linked.remaining_min),
    }
}

impl Store {
    /// The load of every `core/block` occurrence dated `from..=to`, open or
    /// not, in date and start order (empty if `from > to`). `today` and `now`
    /// (minutes after local midnight of `today`) decide how much of each is
    /// left; a block on an earlier day has nothing left.
    ///
    /// See [`BlockLoad`] and the module documentation for what each number
    /// counts.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::MalformedRow`] or [`StoreError::MalformedValue`]
    /// for stored data that cannot be read and [`StoreError::Sqlite`] on
    /// database failure.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::Date;
    /// use diurna_store::{NewItem, Store};
    ///
    /// let mut store = Store::open_in_memory()?;
    /// let day = Date::parse("2026-10-20")?;
    /// store.create_item(&NewItem::one_off("core/block", "Deep work", day, 540, 90))?;
    /// let loads = store.block_loads(day, day, day, 480)?;
    /// assert_eq!((loads[0].remaining_min, loads[0].free_min), (90, 90));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn block_loads(
        &self,
        from: Date,
        to: Date,
        today: Date,
        now: Minutes,
    ) -> Result<Vec<BlockLoad>, StoreError> {
        loads_in(&self.conn, &Forest::load(&self.conn)?, from, to, today, now)
    }

    /// Proposes where the todos in the pool go, as of `today` and `now`
    /// (minutes after local midnight of `today`). It reads only; nothing is
    /// linked until [`Store::apply_fill`] or [`Store::link_todo`].
    ///
    /// The module documentation says what goes in; the rules of the policy
    /// are those of [`diurna_core::tasks::fill`].
    ///
    /// # Errors
    ///
    /// As [`Store::block_loads`].
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::Date;
    /// use diurna_store::{NewItem, NewTask, Store, TaskFields};
    ///
    /// let mut store = Store::open_in_memory()?;
    /// let day = Date::parse("2026-10-20")?;
    /// let block = store.create_item(&NewItem::one_off("core/block", "Deep work", day, 540, 90))?;
    /// store.set_field(
    ///     &block, None, "core", "open",
    ///     diurna_sdk::Phase::Plan, &diurna_sdk::FieldValue::Flag(true),
    /// )?;
    /// let todo = store.add_task(&NewTask {
    ///     fields: TaskFields { estimate_min: Some(30), ..TaskFields::new("Write") },
    ///     parent_id: None,
    ///     link: None,
    /// })?;
    /// let plan = store.fill_plan(day, 480)?;
    /// assert_eq!(plan.assignments.len(), 1);
    /// assert_eq!((plan.assignments[0].todo_id.as_str(), plan.assignments[0].item_id.as_str()), (todo.as_str(), block.as_str()));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn fill_plan(&self, today: Date, now: Minutes) -> Result<FillPlan, StoreError> {
        fill_plan_in(&self.conn, today, now)
    }

    /// Links the given assignments, as one undo step, "Plan todos into
    /// blocks". The plan is recomputed (as of `today` and `now`) and an
    /// assignment is linked, exactly as [`Store::link_todo`] would, only if it
    /// is still in it, matched on todo, item and date; the others come back in
    /// [`Applied::skipped`] and change nothing. A todo given twice is linked
    /// once. When nothing is linked no undo step is recorded.
    ///
    /// # Errors
    ///
    /// As [`Store::block_loads`]. On error nothing is linked.
    pub fn apply_fill(
        &mut self,
        today: Date,
        now: Minutes,
        assignments: &[Assignment],
    ) -> Result<Applied, StoreError> {
        let tx = self.begin_step("Plan todos into blocks")?;
        let plan = fill_plan_in(&tx, today, now)?;
        let mut applied = Applied {
            linked: Vec::new(),
            skipped: Vec::new(),
        };
        for wanted in assignments {
            let proposed = plan.assignments.iter().find(|a| {
                (&a.todo_id, &a.item_id, a.date) == (&wanted.todo_id, &wanted.item_id, wanted.date)
            });
            let repeated = applied.linked.iter().any(|a| a.todo_id == wanted.todo_id);
            if let (Some(current), false) = (proposed, repeated) {
                link_in(&tx, &current.todo_id, &current.item_id, current.date)?;
                applied.linked.push(current.clone());
            } else {
                applied.skipped.push(wanted.clone());
            }
        }
        tx.commit()?;
        Ok(applied)
    }

    /// Records that the todo should not go into this occurrence of the block
    /// ("Not in this block"), so the next plan offers it another one. One
    /// undo step, "Not in this block". Doing it again changes nothing and
    /// records no step.
    ///
    /// The date is not checked against the block's occurrences: a skip only
    /// ever excludes a block from the fill. See the module documentation for
    /// when skips are cleaned up (never when a todo is completed or linked,
    /// but they go with a skipped occurrence).
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::TodoNotFound`] or [`StoreError::ItemNotFound`]
    /// for an unknown id and [`StoreError::Sqlite`] on database failure.
    pub fn skip_fill(
        &mut self,
        todo_id: &str,
        item_id: &str,
        date: Date,
    ) -> Result<(), StoreError> {
        let tx = self.begin_step("Not in this block")?;
        require_todo(&tx, todo_id)?;
        require_item(&tx, item_id)?;
        tx.execute(
            "INSERT OR IGNORE INTO todo_fill_skips (todo_id, item_id, date) VALUES (?1, ?2, ?3)",
            params![todo_id, item_id, SqlDate(date)],
        )?;
        tx.commit()
    }
}

/// The body of [`Store::fill_plan`], on any connection (so [`Store::apply_fill`]
/// can recompute the plan inside its open step).
fn fill_plan_in(conn: &Connection, today: Date, now: Minutes) -> Result<FillPlan, StoreError> {
    let forest = Forest::load(conn)?;
    let last = today.add_days(FILL_HORIZON_DAYS).unwrap_or(today);
    let blocks: Vec<BlockLoad> = loads_in(conn, &forest, today, last, today, now)?
        .into_iter()
        .filter(|b| b.open && b.remaining_min > 0)
        .collect();
    let targets: Vec<Target> = blocks.iter().map(target_of).collect();
    let result = fill(
        &forest.fill_units(Moment { today, now }),
        &targets,
        &load_skips(conn, today)?,
        today,
    );
    Ok(FillPlan {
        assignments: result.assignments.into_iter().map(Into::into).collect(),
        unplaced: result.unplaced.into_iter().map(Into::into).collect(),
        blocks,
    })
}

/// The loads of the block occurrences dated `from..=to`, given the loaded
/// todos.
fn loads_in(
    conn: &Connection,
    forest: &Forest,
    from: Date,
    to: Date,
    today: Date,
    now: Minutes,
) -> Result<Vec<BlockLoad>, StoreError> {
    // `occurrences` also returns last night's items that spill into `from`;
    // they start before the range.
    let occurrences: Vec<ItemOccurrence> = occurrences_in(conn, from, to)?
        .into_iter()
        .filter(|o| o.type_id == BLOCK_TYPE_ID && o.date >= from)
        .collect();
    let keys: Vec<(&str, Date)> = occurrences
        .iter()
        .map(|o| (o.item_id.as_str(), o.date))
        .collect();
    let fields = fields_for_occurrences_in(conn, &keys)?;
    let work = forest.linked_work();
    Ok(occurrences
        .iter()
        .zip(&fields)
        .map(|(o, data)| {
            let linked = work
                .get(&(o.item_id.clone(), o.date))
                .copied()
                .unwrap_or_default();
            block_load(o, is_open(data), linked, today, now)
        })
        .collect())
}
