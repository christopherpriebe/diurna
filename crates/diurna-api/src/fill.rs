//! The todo fill: proposing links of todos to open blocks, accepting or
//! declining them, and how full each block is.
//!
//! The policy and the rules are the store's (`diurna_store::Store::fill_plan`
//! and friends); these functions add the clock, which supplies today and the
//! minutes since local midnight from one reading
//! ([`Clock::today_and_now_min`]), and the DTOs. Nothing is stored until
//! [`apply_fill`] or [`skip_fill`], each of which is one undo step. See the
//! [module overview](super) for the error contract.
//!
//! # Examples
//!
//! ```
//! use diurna_api::{self as api, FixedClock};
//! use diurna_store::Store;
//!
//! # fn main() -> Result<(), diurna_api::ApiError> {
//! let store = Store::open_in_memory().expect("in-memory store");
//! // 2026-10-11 10:20 UTC.
//! let clock = FixedClock::new(1_791_714_000_000, 0);
//! let plan = api::fill_plan(&store, &clock)?;
//! assert!(plan.assignments.is_empty() && plan.blocks.is_empty());
//! # Ok(())
//! # }
//! ```

use diurna_store::{Assignment, Store};

use super::clock::Clock;
use super::dto::{AppliedDto, AssignmentInputDto, BlockLoadDto, FillPlanDto};
use super::error::ApiError;
use super::parse::date;

/// Proposes where the todos in the pool go, as of the clock's today and
/// current time. It reads only; nothing is linked.
///
/// # Errors
///
/// `internal` if the clock's today is out of range or a stored row is
/// corrupt.
pub fn fill_plan(store: &Store, clock: &dyn Clock) -> Result<FillPlanDto, ApiError> {
    let (today, now) = clock.today_and_now_min()?;
    Ok(store.fill_plan(today, now)?.into())
}

/// Links the given assignments as one undo step, "Plan todos into blocks".
/// The plan is recomputed and an assignment is linked only if it is still in
/// it (matched on todo, item and date); the others come back as `skipped`.
///
/// # Errors
///
/// `invalid` for a malformed date (nothing is linked); `internal` if the
/// clock's today is out of range or a stored row is corrupt.
pub fn apply_fill(
    store: &mut Store,
    clock: &dyn Clock,
    assignments: Vec<AssignmentInputDto>,
) -> Result<AppliedDto, ApiError> {
    super::tools::recording(store, |store| {
        let assignments = assignments
            .into_iter()
            .map(Assignment::try_from)
            .collect::<Result<Vec<_>, _>>()?;
        let (today, now) = clock.today_and_now_min()?;
        Ok(store.apply_fill(today, now, &assignments)?.into())
    })
}

/// Records that the todo should not go into this occurrence ("Not in this
/// block"), so the next plan offers another. One undo step; repeating it
/// changes nothing.
///
/// # Errors
///
/// `invalid` for a malformed date; `not_found` if there is no such todo or
/// item.
pub fn skip_fill(
    store: &mut Store,
    todo_id: &str,
    item_id: &str,
    date_str: &str,
) -> Result<(), ApiError> {
    Ok(store.skip_fill(todo_id, item_id, date(date_str)?)?)
}

/// The load of every block occurrence dated `from` to `to` inclusive, open or
/// not, as of the clock's today and current time.
///
/// # Errors
///
/// `invalid` for a malformed date; `internal` if the clock's today is out of
/// range or a stored row is corrupt.
pub fn block_loads(
    store: &Store,
    clock: &dyn Clock,
    from: &str,
    to: &str,
) -> Result<Vec<BlockLoadDto>, ApiError> {
    let (from, to) = (date(from)?, date(to)?);
    let (today, now) = clock.today_and_now_min()?;
    Ok(store
        .block_loads(from, to, today, now)?
        .into_iter()
        .map(Into::into)
        .collect())
}
