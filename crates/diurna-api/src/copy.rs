//! Copying a day, a week or a range of days as one undo step (D96, D124):
//! [`copy_days`] and [`copy_range`].
//!
//! What is copied is decided here, from what the store and the plugin
//! registry know: the one-off items whose occurrence is on the source days,
//! each as a new one-off on the same weekday of the target. Everything else
//! (series occurrences, nights, actuals, timers, notes, todo links) is left
//! where it is. The store makes the copies in one transaction
//! ([`Store::create_items_with_plans`]).

use diurna_core::Date;
use diurna_host::{validate_field_write, Change};
use diurna_sdk::{Field, Phase};
use diurna_store::{ItemOccurrence, NewItem, PlannedItem, Store};

use super::clock::Clock;
use super::dto::CopiedDto;
use super::error::ApiError;
use super::nights::is_night_type;
use super::parse::date;
use super::plugins::{ask_write_validator, check_value_refs};
use crate::plugin_host::{now_ms, PluginHost};

/// Copies the day `from` (`days` is 1) or the week of `from` (`days` is 7,
/// Monday to Sunday; `from` and `to` may be any day of their weeks) onto the
/// day `to` or the week of `to`, as one undo step ("Copy day" or "Copy week").
///
/// Copied: the one-off items whose occurrence is on a source day (a detached
/// occurrence is one), each as a new one-off item with the same type, title,
/// start, duration and plan values, on the same weekday of the target. An
/// item filed under the evening before (start at 1440 or later, D52) moves
/// with its filed day. Not copied: occurrences of a series (they repeat by
/// themselves), nights (items of a type on the background layer), actuals,
/// timers, notes, todo links, and items of a type that is not registered or
/// whose plugin is off or paused. Plan values of a plugin that is off or paused
/// are left off the copy; the others are checked as a field write is (the
/// declared field and its limits, the `ref`s, the plugin's own validator).
///
/// Nothing at all to copy is not an error: the result says `copied: 0` and
/// records no step.
///
/// # Errors
///
/// `invalid` for a malformed date, `days` that is not 1 or 7, a target that is
/// the source itself, an item whose values are refused (the message names
/// the item), or a plugins folder that has not finished loading (D97: the
/// items of a WASM plugin's type and its plan values would be left out of the
/// copy without a word); then nothing is copied.
pub fn copy_days(
    store: &mut Store,
    host: &PluginHost,
    clock: &dyn Clock,
    from: &str,
    to: &str,
    days: u32,
) -> Result<CopiedDto, ApiError> {
    if !host.folder_loaded() {
        return Err(ApiError::invalid(
            "plugins are still loading; try again in a moment",
        ));
    }
    super::tools::recording(store, |store| {
        let (from, to) = (date(from)?, date(to)?);
        let (first, offset, label) = match days {
            1 => (from, from.days_until(to), "Copy day"),
            7 => (
                monday_of(from)?,
                monday_of(from)?.days_until(monday_of(to)?),
                "Copy week",
            ),
            other => {
                return Err(ApiError::invalid(format!(
                    "can copy 1 or 7 days, not {other}"
                )))
            }
        };
        if offset == 0 {
            return Err(ApiError::invalid("can't copy onto the same day or week"));
        }
        let last = first.add_days(i64::from(days) - 1)?;
        copy_span(store, host, clock, first, last, offset, label)
    })
}

/// Copies the days `from` to `through` (both included, 1 to 31 days) onto the
/// same number of days starting at `to`, as one undo step ("Copy days"): each
/// day's items land `to - from` days later, so a copy of Monday to Wednesday
/// onto Thursday puts them on Thursday to Saturday. The dates are used as
/// given (no Monday rule, unlike a week of [`copy_days`]). What is copied is
/// what [`copy_days`] copies (D96).
///
/// # Errors
///
/// `invalid` for a malformed date, a range that ends before it starts or is
/// longer than 31 days, a target that is the range itself or overlaps it (a
/// shifted copy of the days it reads is almost always a typo), an item whose
/// values are refused (the message names the item), or a plugins folder that
/// has not finished loading (D97); then nothing is copied.
pub fn copy_range(
    store: &mut Store,
    host: &PluginHost,
    clock: &dyn Clock,
    from: &str,
    through: &str,
    to: &str,
) -> Result<CopiedDto, ApiError> {
    if !host.folder_loaded() {
        return Err(ApiError::invalid(
            "plugins are still loading; try again in a moment",
        ));
    }
    super::tools::recording(store, |store| {
        let (first, last, to) = (date(from)?, date(through)?, date(to)?);
        let len = first.days_until(last) + 1;
        if len < 1 {
            return Err(ApiError::invalid("the range ends before it starts"));
        }
        if len > MAX_RANGE_DAYS {
            return Err(ApiError::invalid(format!(
                "can copy at most {MAX_RANGE_DAYS} days"
            )));
        }
        let offset = first.days_until(to);
        if offset == 0 {
            return Err(ApiError::invalid("can't copy onto the same days"));
        }
        if offset.abs() < len {
            return Err(ApiError::invalid("can't copy onto days the range covers"));
        }
        copy_span(store, host, clock, first, last, offset, "Copy days")
    })
}

/// The most days [`copy_range`] takes.
const MAX_RANGE_DAYS: i64 = 31;

/// Copies what is on the days `first` to `last`, `offset` days later, as one
/// step called `label`.
fn copy_span(
    store: &mut Store,
    host: &PluginHost,
    clock: &dyn Clock,
    first: Date,
    last: Date,
    offset: i64,
    label: &str,
) -> Result<CopiedDto, ApiError> {
    let mut planned = Vec::new();
    for occurrence in store.occurrences(first, last)? {
        if !copyable(host, &occurrence, first, last) {
            continue;
        }
        planned.push(planned_copy(store, host, clock, &occurrence, offset)?);
    }
    let ids = store.create_items_with_plans(&planned, label)?;
    let types: Vec<String> = planned.iter().map(|p| p.item.type_id.clone()).collect();
    if !types.is_empty() {
        host.on_change(&Change::item(types), now_ms(clock));
    }
    Ok(CopiedDto {
        copied: u32::try_from(ids.len()).map_err(|_| ApiError::internal("too many items"))?,
        undo_step: None,
    })
}

/// The Monday of the week that holds `day`.
fn monday_of(day: Date) -> Result<Date, ApiError> {
    Ok(day.add_days(-i64::from(day.weekday().number_from_monday() - 1))?)
}

/// Whether the occurrence is one a copy makes a new item of.
fn copyable(host: &PluginHost, occurrence: &ItemOccurrence, first: Date, last: Date) -> bool {
    // The store also lists last night's tail, which belongs to the day before.
    (first..=last).contains(&occurrence.date)
        && !occurrence.recurring
        && host.slash_set().type_of(&occurrence.type_id).is_some()
        && !is_night_type(host, &occurrence.type_id)
}

/// The new item for `occurrence`, `offset` days later, with its plan values
/// checked for the item's type.
fn planned_copy(
    store: &Store,
    host: &PluginHost,
    clock: &dyn Clock,
    occurrence: &ItemOccurrence,
    offset: i64,
) -> Result<PlannedItem, ApiError> {
    let refused = |e: ApiError| ApiError {
        message: format!(
            "can't copy \"{}\" of {}: {}",
            occurrence.title, occurrence.date, e.message
        ),
        ..e
    };
    let mut plans = Vec::new();
    for data in store.fields_for(&occurrence.item_id, occurrence.date)? {
        let Ok(status) = host.registry().status(&data.plugin) else {
            continue;
        };
        if !status.enabled || status.health.is_paused() || data.plan.is_empty() {
            continue;
        }
        let info = host.registry().info(&data.plugin)?;
        let mut plan = Vec::new();
        for field in &data.plan {
            let write = validate_field_write(
                &info,
                &occurrence.type_id,
                &field.key,
                Phase::Plan,
                &field.value,
            )
            .map_err(ApiError::from)
            .map_err(refused)?;
            check_value_refs(
                host,
                store,
                &info,
                Some(&occurrence.type_id),
                write.key,
                &write.value,
                None,
            )
            .map_err(refused)?;
            ask_write_validator(host, clock, &write).map_err(refused)?;
            plan.push(Field::new(write.key, write.value.into_owned()));
        }
        plans.push((data.plugin, plan));
    }
    Ok(PlannedItem {
        item: NewItem::one_off(
            occurrence.type_id.clone(),
            occurrence.title.clone(),
            occurrence.date.add_days(offset)?,
            occurrence.planned.start,
            occurrence.planned.end - occurrence.planned.start,
        ),
        plans,
    })
}
