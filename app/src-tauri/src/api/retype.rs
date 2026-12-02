//! Changing the type of an existing item (D65): [`set_item_type`].
//!
//! The store does the work in one undo step ([`Store::set_item_type`]); this
//! layer adds what needs the plugin registry:
//!
//! - **Which types are allowed.** Any type of a plugin that is on and not
//!   paused, the same list as the quick-add picker's. `core/event` and
//!   `core/block` always are.
//! - **Night filing (D52) and unfiling.** Both apply to a one-off or to the
//!   copy a `this` scope detaches, never to a series (D62: a night series may
//!   sit in the morning frame, and an evening-frame event series stays
//!   drawable). Converting *to* a night (a type on the background layer) from
//!   a start before noon files the item under the previous date, a day later
//!   in minutes. Converting *from* a night whose start is 1440 or later unfiles
//!   it to the next date, a day earlier in minutes. Neither move happens when
//!   the occurrence has an actual that day, or a running timer (a running
//!   timer counts as logged).
//!
//! The host is told about both types, so planners and rules run again.

use diurna_core::{Date, Minutes, MINUTES_PER_DAY};
use diurna_host::Change;
use diurna_store::{EditScope, Store, StoreError, StoredItem, TypeChange};

use super::clock::Clock;
use super::dto::TypeChangedDto;
use super::error::ApiError;
use super::nights::{file_night, is_night_type};
use super::parse::{date, scope};
use super::slash::require_creatable_type;
use crate::plugin_host::{now_ms, PluginHost};

/// Changes the type of the occurrence of `item_id` on `date_str` to
/// `type_id`, as far as `scope_str` (`"this"`, `"future"` or `"all"`) says,
/// in one undo step ("Change type"). Plugin fields, actuals, notes and a
/// running timer stay. Leaving `core/block` sends its open todos back to the
/// pool (counted in the answer: the todos linked directly to the block). A
/// one-off, or the copy `this` detaches, is filed into or out of the night
/// frame as described in the module docs.
///
/// Setting the type the item already has does nothing and records no step.
///
/// # Errors
///
/// `invalid` for a malformed date, an unknown scope, or a type that is not
/// registered or whose plugin is off or paused; `not_found` if there is no
/// such item; `not_an_occurrence` if a series has no occurrence that day for
/// `this` or `future`. On any error nothing is changed.
pub fn set_item_type(
    store: &mut Store,
    host: &PluginHost,
    clock: &dyn Clock,
    item_id: &str,
    date_str: &str,
    scope_str: &str,
    type_id: &str,
) -> Result<TypeChangedDto, ApiError> {
    let day = date(date_str)?;
    let scope = scope(scope_str)?;
    require_creatable_type(host, type_id)?;
    let item = store
        .get_item(item_id)?
        .ok_or_else(|| StoreError::ItemNotFound(item_id.to_owned()))?;
    let occurrence = if item.is_series() { day } else { item.date };
    if item.type_id == type_id {
        return Ok(TypeChangedDto {
            item_id: item.id,
            date: occurrence,
            unlinked_todos: 0,
            filed_date: None,
        });
    }
    let place = place_for(store, host, &item, day, scope, type_id)?;
    let change = TypeChange {
        type_id: type_id.to_owned(),
        place,
    };
    let done = store.set_item_type(item_id, day, scope, &change)?;
    let unlinked_todos =
        u32::try_from(done.unlinked_todos).map_err(|_| ApiError::internal("too many todos"))?;
    // Both types changed hands: planners and rules of either recompute.
    host.on_change(
        &Change::item([item.type_id.clone(), type_id.to_owned()]),
        now_ms(clock),
    );
    Ok(TypeChangedDto {
        item_id: done.item_id,
        date: place.map_or(occurrence, |(filed, _)| filed),
        unlinked_todos,
        filed_date: place.map(|(filed, _)| filed),
    })
}

/// Where the converted item moves to, if it is filed into or out of the
/// night frame.
fn place_for(
    store: &Store,
    host: &PluginHost,
    item: &StoredItem,
    day: Date,
    scope: EditScope,
    new_type: &str,
) -> Result<Option<(Date, Minutes)>, ApiError> {
    // Only a one-off, or the one-off copy of a series day, is ever placed.
    if item.is_series() && scope != EditScope::This {
        return Ok(None);
    }
    let occurrence = if item.is_series() { day } else { item.date };
    let (was_night, is_night) = (
        is_night_type(host, &item.type_id),
        is_night_type(host, new_type),
    );
    // A running timer counts as logged (D52), like an actual.
    let timing = item.running.is_some_and(|timer| timer.date == occurrence);
    if was_night == is_night || timing || store.get_actual(&item.id, occurrence)?.is_some() {
        return Ok(None);
    }
    if is_night {
        let (filed, start) = file_night(occurrence, item.start_min)?;
        return Ok((filed != occurrence).then_some((filed, start)));
    }
    if item.start_min >= MINUTES_PER_DAY {
        let next = occurrence.add_days(1)?;
        return Ok(Some((next, item.start_min - MINUTES_PER_DAY)));
    }
    Ok(None)
}
