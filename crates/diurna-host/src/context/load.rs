//! Reading the calendar for a pass: occurrences and their fields, as SDK
//! [`Item`]s.

use diurna_sdk::{Date, Item};
use thiserror::Error;

use super::windows::{merge_ranges, Wanted};
use super::PassItem;
use crate::{item_id, CalendarError, CalendarSource};

/// The source answered `fields` with the wrong number of entries.
#[derive(Debug, Error)]
#[error("calendar source returned {got} field entries for {asked} occurrences")]
struct FieldCountMismatch {
    asked: usize,
    got: usize,
}

/// The real items inside `wanted`, with their fields merged in, ordered by
/// date, planned start and id.
///
/// The calendar is read once per *merged* range (so overlapping contexts
/// share a read) and the fields in a single batch. Each entry is kept only
/// if some range wants its date and type, and an occurrence that two ranges
/// both returned appears once.
///
/// # Errors
///
/// [`CalendarError`] if either read fails, or if the source returns a
/// different number of field entries than asked for.
pub(super) fn load_items(
    source: &dyn CalendarSource,
    wanted: &[Wanted<'_>],
) -> Result<Vec<PassItem>, CalendarError> {
    let mut entries = Vec::new();
    for (from, to) in merge_ranges(wanted) {
        // The source also returns the day before `from`; the lookback day a
        // context needs was already put into the range, so drop the extra.
        entries.extend(
            source
                .occurrences(from, to)?
                .into_iter()
                .filter(|e| e.date >= from && e.date <= to),
        );
    }
    entries.retain(|e| wanted.iter().any(|w| w.wants(e.date, &e.type_id)));
    entries.sort_by(|a, b| {
        (a.date, a.planned.start, &a.item_id).cmp(&(b.date, b.planned.start, &b.item_id))
    });
    entries.dedup_by(|a, b| a.item_id == b.item_id && a.date == b.date);

    let requests: Vec<(&str, Date)> = entries
        .iter()
        .map(|e| (e.item_id.as_str(), e.date))
        .collect();
    let fields = source.fields(&requests)?;
    if fields.len() != entries.len() {
        return Err(CalendarError::new(FieldCountMismatch {
            asked: entries.len(),
            got: fields.len(),
        }));
    }

    Ok(entries
        .iter()
        .zip(fields)
        .map(|(e, data)| {
            let mut item = Item::new(
                item_id::of_entry(e),
                &e.type_id,
                &e.title,
                e.date,
                e.planned,
            );
            item.actual = e.actual;
            item.source = e.source.clone();
            item.data = data;
            PassItem::real(item)
        })
        .collect())
}
