//! Quick-add and new-item night filing (D52): the plugin-registry side.
//!
//! The rule itself, [`file_night`], is pure and lives in
//! [`diurna_core::placement`]. This module supplies what only the app knows:
//! which items are nights (the item type's declared layer, background, looked
//! up in the plugin registry; no type id is named here), and the DTOs the
//! rule is applied to.

use diurna_core::placement::file_night;
use diurna_core::Minutes;
use diurna_sdk::Layer;

use super::dto::{NewItemDto, QuickReadingDto};
use super::error::ApiError;
use super::parse::date;
use crate::plugin_host::PluginHost;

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
/// `Db::create_item` (in the app crate), the path of the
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
