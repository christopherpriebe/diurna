//! Items, occurrences, actuals, timers, notes and duplication: everything the
//! calendar grid and the item editor need.
//!
//! Functions take the [`Store`] (and the [`Clock`] for timers) and return DTOs
//! from [`dto`](super::dto). Dates and scopes come in as strings and are
//! parsed by [`parse`](super::parse), so every function can fail with an
//! `invalid` [`ApiError`]; see the [module overview](super) for the error
//! contract. An item is addressed by its id and, for one occurrence of a
//! series, the `YYYY-MM-DD` date of that occurrence.
//!
//! # Examples
//!
//! ```
//! use diurna_api::{self as api, dto::NewItemDto};
//! use diurna_store::Store;
//!
//! # fn main() -> Result<(), diurna_api::ApiError> {
//! let mut store = Store::open_in_memory().expect("in-memory store");
//! let id = api::create_item(&mut store, NewItemDto {
//!     type_id: "core/event".into(),
//!     title: "Run".into(),
//!     date: "2026-10-11".into(),
//!     start_min: 420, // 07:00
//!     dur_min: 45,
//!     recur: None,
//!     until: None,
//! })?;
//!
//! let day = api::occurrences(&store, "2026-10-11", "2026-10-11")?;
//! assert_eq!(day[0].item_id, id);
//! assert_eq!(day[0].planned.end, 465);
//! # Ok(())
//! # }
//! ```

use diurna_core::{Minutes, Span};
use diurna_store::{EditScope, NewItem, Store};

use super::clock::Clock;
use super::dto::{
    ItemDeletedDto, ItemDto, ItemEditDto, NewItemDto, OccurrenceDto, OccurrenceEditedDto,
    OccurrenceRefDto, StoppedTimerDto,
};
use super::error::ApiError;
use super::parse::{date, opt_date, opt_rule, scope};

/// Occurrences visible in `from..=to` (inclusive `YYYY-MM-DD` dates), with
/// their actuals. Includes items starting the day before `from` that cross
/// midnight, so the grid can draw their tail.
///
/// # Errors
///
/// `invalid` if either date is malformed.
pub fn occurrences(store: &Store, from: &str, to: &str) -> Result<Vec<OccurrenceDto>, ApiError> {
    let found = store.occurrences(date(from)?, date(to)?)?;
    Ok(found.into_iter().map(Into::into).collect())
}

/// The item or series with this id, or `None`.
///
/// # Errors
///
/// `internal` if the stored row is corrupt.
pub fn get_item(store: &Store, id: &str) -> Result<Option<ItemDto>, ApiError> {
    Ok(store.get_item(id)?.map(Into::into))
}

/// The items whose id, written without its dashes, starts with `prefix`
/// (lower-case hex), by date. For callers that take a shortened id, such as
/// the command line.
///
/// # Errors
///
/// `internal` if a stored row is corrupt.
pub fn items_with_id_prefix(store: &Store, prefix: &str) -> Result<Vec<ItemDto>, ApiError> {
    Ok(store
        .items_with_id_prefix(prefix)?
        .into_iter()
        .map(Into::into)
        .collect())
}

/// The item whose timer is running, if any.
///
/// # Errors
///
/// `internal` if the stored row is corrupt.
pub fn running_item(store: &Store) -> Result<Option<ItemDto>, ApiError> {
    Ok(store.running_item()?.map(Into::into))
}

/// Creates an item (a series when `recur` is set) and returns its id.
///
/// # Errors
///
/// `invalid` for a malformed date or repeat rule, or a value the schema
/// rejects (such as a negative duration).
pub fn create_item(store: &mut Store, item: NewItemDto) -> Result<String, ApiError> {
    Ok(store.create_item(&NewItem::try_from(item)?)?)
}

/// Applies field changes to the item row itself (use [`edit_occurrence`] to
/// edit one occurrence of a series).
///
/// # Errors
///
/// `not_found` if there is no such item; `invalid` for a rejected value.
pub fn update_item(store: &mut Store, id: &str, edit: ItemEditDto) -> Result<(), ApiError> {
    Ok(store.update_item(id, &edit.into())?)
}

/// Deletes an item or series, with its actuals, notes and exceptions, and
/// says which undo step the deletion recorded (D87, D92, D98), for the Undo
/// button of the toast that announces it.
///
/// # Errors
///
/// `not_found` if there is no such item.
pub fn delete_item(store: &mut Store, id: &str) -> Result<ItemDeletedDto, ApiError> {
    super::tools::recording(store, |store| {
        store.delete_item(id)?;
        Ok(ItemDeletedDto { undo_step: None })
    })
}

/// Edits the occurrence of `item_id` on `date_str` with the given scope
/// (`"this"`, `"future"` or `"all"`) and returns the id of the item that
/// received the edit (a new id for `this` and `future` on a series) and the
/// undo step the edit recorded (D87, D92, D98), for the Undo button of the
/// toast that announces it.
///
/// With `new_date` the occurrence is also moved to that day, in the same
/// undo step (D102): a series occurrence is detached into a one-off copy,
/// which is moved and then edited. Only the scope `this` can move.
///
/// # Errors
///
/// `invalid` for a malformed date, an unknown scope, a rejected value or a
/// `new_date` with a scope other than `"this"`; `not_found` if there is no
/// such item; `not_an_occurrence` if a series does not occur on `date_str`
/// (the date of a one-off is not checked).
pub fn edit_occurrence(
    store: &mut Store,
    item_id: &str,
    date_str: &str,
    scope_str: &str,
    edit: ItemEditDto,
    new_date: Option<&str>,
) -> Result<OccurrenceEditedDto, ApiError> {
    super::tools::recording(store, |store| {
        let item_id = match new_date {
            None => {
                store.edit_occurrence(item_id, date(date_str)?, scope(scope_str)?, &edit.into())?
            }
            Some(new_date) => {
                if scope(scope_str)? != EditScope::This {
                    return Err(ApiError::invalid(
                        "an occurrence can only be moved to another day with the scope \"this\"",
                    ));
                }
                store.move_and_edit_occurrence(
                    item_id,
                    date(date_str)?,
                    date(new_date)?,
                    &edit.into(),
                )?
            }
        };
        Ok(OccurrenceEditedDto {
            item_id,
            undo_step: None,
        })
    })
}

/// Skips one occurrence of a series.
///
/// # Errors
///
/// `invalid` for a malformed date or if `series_id` is not a series;
/// `not_found` if there is no such item; `not_an_occurrence` if the series
/// does not occur on that day.
pub fn skip(store: &mut Store, series_id: &str, date_str: &str) -> Result<(), ApiError> {
    Ok(store.skip(series_id, date(date_str)?)?)
}

/// Brings a detached copy back into its series; returns the day it restored.
///
/// # Errors
///
/// `not_found` if there is no such item; `invalid` if it is not a detached
/// copy.
pub fn restore(store: &mut Store, detached_id: &str) -> Result<OccurrenceRefDto, ApiError> {
    Ok(store.restore(detached_id)?.into())
}

/// Sets, moves or clears (`None`) the last day of a series.
///
/// # Errors
///
/// `invalid` for a malformed date, an `until` before the series' start, or if
/// `id` is not a series; `not_found` if there is no such item.
pub fn set_until(store: &mut Store, id: &str, until: Option<&str>) -> Result<(), ApiError> {
    Ok(store.set_until(id, opt_date(until)?)?)
}

/// Moves the first day of a series.
///
/// # Errors
///
/// `invalid` for a malformed date or if `id` is not a series; `not_found` if
/// there is no such item.
pub fn set_series_start(store: &mut Store, id: &str, date_str: &str) -> Result<(), ApiError> {
    Ok(store.set_series_start(id, date(date_str)?)?)
}

/// Changes a series' rule, or ends it as a one-off (`None`) at the given
/// occurrence date.
///
/// # Errors
///
/// `invalid` for a malformed date or rule, or if `id` is not a series;
/// `not_found` if there is no such item.
pub fn set_recur(
    store: &mut Store,
    id: &str,
    occurrence_date: &str,
    recur: Option<&str>,
) -> Result<(), ApiError> {
    Ok(store.set_recur(id, date(occurrence_date)?, opt_rule(recur)?)?)
}

/// Logs what actually happened (`start_min..end_min`, minutes from midnight
/// of the date) for an occurrence.
///
/// # Errors
///
/// `invalid` for a malformed date or an empty or inverted span;
/// `not_found` if there is no such item; `not_an_occurrence` if the item has
/// no occurrence that day.
pub fn set_actual(
    store: &mut Store,
    item_id: &str,
    date_str: &str,
    start_min: Minutes,
    end_min: Minutes,
) -> Result<(), ApiError> {
    Ok(store.set_actual(item_id, date(date_str)?, Span::new(start_min, end_min))?)
}

/// The logged actual of an occurrence, if any.
///
/// # Errors
///
/// `invalid` for a malformed date.
pub fn get_actual(store: &Store, item_id: &str, date_str: &str) -> Result<Option<Span>, ApiError> {
    Ok(store.get_actual(item_id, date(date_str)?)?)
}

/// Removes an occurrence's actual; `true` if there was one.
///
/// # Errors
///
/// `invalid` for a malformed date.
pub fn clear_actual(store: &mut Store, item_id: &str, date_str: &str) -> Result<bool, ApiError> {
    Ok(store.clear_actual(item_id, date(date_str)?)?)
}

/// Starts the timer on an occurrence at the clock's now. Another running
/// timer is stopped first and its actual (elapsed minutes since the clock's
/// local midnight, see [`Clock::midnight_ms`], so 60 off the wall clock after
/// a daylight-saving change) is returned.
///
/// # Errors
///
/// `invalid` for a malformed date; `not_found` if there is no such item;
/// `not_an_occurrence` if the item has no occurrence that day.
pub fn start_timer(
    store: &mut Store,
    clock: &dyn Clock,
    item_id: &str,
    date_str: &str,
) -> Result<Option<StoppedTimerDto>, ApiError> {
    let stopped = store.start_timer(item_id, date(date_str)?, clock.now_ms(), |d| {
        clock.midnight_ms(d)
    })?;
    Ok(stopped.map(Into::into))
}

/// Stops the item's timer at the clock's now and logs the actual; `None` if
/// it was not running.
///
/// # Errors
///
/// `not_found` if there is no such item.
pub fn stop_timer(
    store: &mut Store,
    clock: &dyn Clock,
    item_id: &str,
) -> Result<Option<StoppedTimerDto>, ApiError> {
    let stopped = store.stop_timer(item_id, clock.now_ms(), |d| clock.midnight_ms(d))?;
    Ok(stopped.map(Into::into))
}

/// Sets a note: the item's own (`date_str` is `None`) or, for a series, one
/// day's.
///
/// # Errors
///
/// `invalid` for a malformed date, or a day note on a one-off; `not_found` if
/// there is no such item; `not_an_occurrence` if the series does not occur on
/// that day.
pub fn set_note(
    store: &mut Store,
    item_id: &str,
    date_str: Option<&str>,
    body: &str,
) -> Result<(), ApiError> {
    Ok(store.set_note(item_id, opt_date(date_str)?, body)?)
}

/// Reads a note stored exactly at that level (series note or day note).
///
/// # Errors
///
/// `invalid` for a malformed date.
pub fn get_note(
    store: &Store,
    item_id: &str,
    date_str: Option<&str>,
) -> Result<Option<String>, ApiError> {
    Ok(store.get_note(item_id, opt_date(date_str)?)?)
}

/// Removes a note; `true` if there was one.
///
/// # Errors
///
/// `invalid` for a malformed date.
pub fn clear_note(
    store: &mut Store,
    item_id: &str,
    date_str: Option<&str>,
) -> Result<bool, ApiError> {
    Ok(store.clear_note(item_id, opt_date(date_str)?)?)
}

/// The note shown for an occurrence: the series note and the day note joined.
///
/// # Errors
///
/// `invalid` for a malformed date.
pub fn effective_note(store: &Store, item_id: &str, date_str: &str) -> Result<String, ApiError> {
    Ok(store.effective_note(item_id, date(date_str)?)?)
}

/// Copies an occurrence to another day as a new one-off; returns its id.
///
/// # Errors
///
/// `invalid` for a malformed date; `not_found` if there is no such item;
/// `not_an_occurrence` if the item has no occurrence on `date_str`.
pub fn duplicate(
    store: &mut Store,
    item_id: &str,
    date_str: &str,
    target: &str,
) -> Result<String, ApiError> {
    Ok(store.duplicate_occurrence(item_id, date(date_str)?, date(target)?)?)
}
