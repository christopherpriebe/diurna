//! Helpers planners, rules and stats build on: weekly [totals](Context::totals)
//! of a field, [free time](Context::free_slots) in a week, comparing spans
//! of items on different dates, reporting unreadable text entries, counting
//! rows of consecutive days (see [`Context::streaks_over`]), reading [settings](Context::setting) and the
//! [time line](Context::time_stat) of a stat.
//!
//! They are pure functions of the items they are given (mostly methods of
//! [`Context`]): they read no clock and no settings, so a plugin that only
//! uses them stays deterministic.
//!
//! The module is private; the public items are re-exported from the crate
//! root. The families are independent of each other:
//!
//! - `totals` sums and averages field values, see [`Totals`].
//! - `slots` subtracts busy time from the day, see [`FreeSlot`] and
//!   [`SlotOptions`].
//! - `frames` aligns spans to a common date and merges them, see
//!   [`Item::planned_in_frame_of`] and [`merge_spans`].
//! - `entries` caps the warnings about a text field a plugin parses as a list,
//!   see [`unreadable_entries_warning`].
//! - `streaks` counts unbroken rows of days, see [`day_streaks`].
//! - `settings` reads a setting with its range, see
//!   [`Context::setting_number`], [`Context::setting_whole`] and
//!   [`Context::weekdays_setting`].
//! - `fields` reads one field of an item, see [`Item::field`].
//! - `night` is the night-filing rule, see [`NIGHT_CUTOFF`] and
//!   [`Context::bedtime_on`].
//! - `stats` builds the time-against-plan line of a view, see
//!   [`Context::time_stat`].
//!
//! [`Context`]: crate::Context
//! [`Item::planned_in_frame_of`]: crate::Item::planned_in_frame_of
//! [`Item::field`]: crate::Item::field

mod entries;
mod fields;
mod frames;
mod night;
mod settings;
mod slots;
mod stats;
mod streaks;
mod totals;

pub use entries::{
    parse_entries, quoted, truncated, unreadable_entries_warning, unreadable_rows_warning,
    EntryError,
};
pub use frames::merge_spans;
pub use night::{night_clock, NIGHT_CUTOFF};
pub use slots::{FreeSlot, SlotOptions};
pub use streaks::day_streaks;
pub use totals::Totals;

/// Builders shared by the unit tests of both helper families.
#[cfg(test)]
mod test_support {
    use diurna_core::{Date, Minutes, Span};

    use crate::types::{Field, FieldValue, Item, PluginData};
    use crate::{Context, Week};

    pub(super) fn d(s: &str) -> Date {
        Date::parse(s).unwrap()
    }

    /// A context with `items`, "today" in 2026-W43 and no settings.
    pub(super) fn ctx(items: Vec<Item>) -> Context {
        Context {
            today: d("2026-10-21"),
            now: 0,
            horizon_end: d("2026-11-04"),
            items,
            settings: vec![],
            dismissed: vec![],
            collections: vec![],
        }
    }

    pub(super) fn item(type_id: &str, date: &str, start: Minutes, end: Minutes) -> Item {
        Item::new("id", type_id, "t", d(date), Span::new(start, end))
    }

    /// `item` with a [`PluginData`] block of `plugin` added.
    pub(super) fn with_data(
        mut item: Item,
        plugin: &str,
        plan: Vec<Field>,
        actual: Vec<Field>,
    ) -> Item {
        item.data.push(PluginData {
            plugin: plugin.into(),
            plan,
            actual,
        });
        item
    }

    pub(super) fn num(key: &str, n: f64) -> Field {
        Field::new(key, FieldValue::Number(n))
    }

    /// 2026-W43: Monday 2026-10-19 to Sunday 2026-10-25.
    pub(super) fn w43() -> Week {
        Week::containing(&d("2026-10-21"))
    }
}
