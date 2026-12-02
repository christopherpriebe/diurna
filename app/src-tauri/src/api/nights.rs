//! Filing a night of sleep under the date it starts on (D52).
//!
//! A night belongs to the date it starts on and its spans may pass 1440: the
//! night of the 12th that begins at 23:00 is `1380..1860`. Someone who types
//! "sleep 2am" on the 13th means the night that began the evening of the 12th,
//! so a new night whose start is in the early morning (before noon, as the
//! sleep plugin reads a bedtime, D26) is filed under the previous date with
//! its start moved past midnight. Filing twice changes nothing: a start at or
//! after noon, or already past 1440, is left alone.
//!
//! Which items are nights is the item type's declared layer (background),
//! looked up in the plugin registry; no type id is named here.

use diurna_core::{Date, Minutes, MINUTES_PER_DAY};
use diurna_sdk::Layer;

use super::dto::{NewItemDto, QuickReadingDto};
use super::error::ApiError;
use super::parse::date;
use crate::plugin_host::PluginHost;

/// A start before this (12:00) counts as after midnight for a night: the SDK's
/// [`NIGHT_CUTOFF`](diurna_sdk::NIGHT_CUTOFF), the one rule the plugins read too.
pub(crate) const EARLY_MORNING_END: Minutes = diurna_sdk::NIGHT_CUTOFF;

/// Where a night that starts at `start` on `date` is filed: the previous date
/// with `start` plus a day when `start` is in the early morning (`0..720`),
/// else unchanged.
///
/// # Errors
///
/// `invalid` if the previous date is out of the calendar's range.
pub(crate) fn file_night(date: Date, start: Minutes) -> Result<(Date, Minutes), ApiError> {
    if (0..EARLY_MORNING_END).contains(&start) {
        Ok((date.add_days(-1)?, start + MINUTES_PER_DAY))
    } else {
        Ok((date, start))
    }
}

/// Whether a repeat rule can follow its first date back a day: Daily and
/// Weekly can; Weekdays cannot, as filing it under the previous date would move
/// its moments from Mon to Fri to Tue to Sat.
fn can_shift(recur: Option<&str>) -> bool {
    recur != Some("weekdays")
}

/// Whether an item type is a night: its layer is the background layer.
pub(crate) fn is_night_type(host: &PluginHost, type_id: &str) -> bool {
    let registry = host.registry();
    registry
        .list()
        .iter()
        .filter_map(|status| registry.info(&status.id).ok())
        .any(|info| {
            info.item_types
                .iter()
                .any(|t| t.id == type_id && t.layer == Layer::Background)
        })
}

/// Where an item of `type_id` that starts at `start` minutes on `date_text` (a
/// `YYYY-MM-DD` string), repeats by `recur` and ends on `until` is filed: moved
/// by [`file_night`] when it is a night that can shift, else as given. `until`
/// moves back a day with the date, or the series would get one night too many
/// (the last one would start the morning after its last day). The dates are only
/// parsed for a night.
fn filing(
    host: &PluginHost,
    type_id: &str,
    recur: Option<&str>,
    (date_text, start, until): (&str, Minutes, Option<&str>),
) -> Result<(String, Minutes, Option<String>), ApiError> {
    if !can_shift(recur) || !is_night_type(host, type_id) {
        return Ok((date_text.to_owned(), start, until.map(str::to_owned)));
    }
    let (filed, filed_start) = file_night(date(date_text)?, start)?;
    let moved = filed_start != start;
    let until = match until {
        Some(text) if moved => Some(date(text)?.add_days(-1)?.to_string()),
        other => other.map(str::to_owned),
    };
    Ok((filed.to_string(), filed_start, until))
}

/// A quick-add reading with its night, if it is one, filed under the right
/// date (not one that repeats on Weekdays, which keeps its date), its `until`
/// moved with it. Applied to what the parser answers (so the preview shows it)
/// and again when the reading is added.
///
/// # Errors
///
/// `invalid` for a malformed date.
pub fn file_reading(
    host: &PluginHost,
    mut reading: QuickReadingDto,
) -> Result<QuickReadingDto, ApiError> {
    (reading.date, reading.start_min, reading.until) = filing(
        host,
        &reading.type_id,
        reading.recur.as_deref(),
        (&reading.date, reading.start_min, reading.until.as_deref()),
    )?;
    Ok(reading)
}

/// A new item with its night, if it is one, filed under the right date (not
/// one that repeats on Weekdays), its `until` moved with it. Run by
/// [`Db::create_item`](crate::commands::Db::create_item), the path of the
/// `create_item` command and so of any "new item" or drag-to-create the UI adds.
///
/// # Errors
///
/// `invalid` for a malformed date.
pub fn file_new_item(host: &PluginHost, mut item: NewItemDto) -> Result<NewItemDto, ApiError> {
    (item.date, item.start_min, item.until) = filing(
        host,
        &item.type_id,
        item.recur.as_deref(),
        (&item.date, item.start_min, item.until.as_deref()),
    )?;
    Ok(item)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Date {
        Date::parse(s).expect("test date")
    }

    #[test]
    fn an_early_morning_start_is_filed_under_the_previous_date_past_midnight() {
        assert_eq!(
            file_night(d("2026-10-13"), 120).ok(),
            Some((d("2026-10-12"), 1560))
        );
        assert_eq!(
            file_night(d("2026-10-01"), 0).ok(),
            Some((d("2026-09-30"), 1440))
        );
    }

    #[test]
    fn other_starts_and_filing_twice_change_nothing() {
        for start in [720, 1380, 1560] {
            assert_eq!(
                file_night(d("2026-10-13"), start).ok(),
                Some((d("2026-10-13"), start))
            );
        }
        let (date, start) = file_night(d("2026-10-13"), 120).expect("filed");
        assert_eq!(file_night(date, start).ok(), Some((date, start)));
    }
}
