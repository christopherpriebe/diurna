//! The registry's per-plugin memory of `timing` results.
//!
//! When an extension's `timing` call fails, or its plugin is paused, the
//! [`Registry`](crate::Registry) answers with the last good attachments from
//! this cache, marked stale (see [`Outcome::stale`](crate::Outcome::stale)),
//! so the time other plugins see as occupied does not jump when one plugin
//! breaks. Occupied time is then computed from them as usual (see
//! [`apply_occupied`](crate::apply_occupied)).
//!
//! # Stale attachments follow their item
//!
//! The cache has no way of asking the plugin what the attachments of a
//! moved item would be, so it moves them the way a user would expect. Each
//! entry remembers the planned span `old` it was computed for. Looking it up
//! for an item now planned at `new`:
//!
//! | Attachment `a` (relative to `old`) | Becomes |
//! | --- | --- |
//! | before the plan (`a.end <= old.start`) | `a` shifted by `new.start - old.start` |
//! | after the plan (`a.start >= old.end`) | `a` shifted by `new.end - old.end` |
//! | overlaps the plan | dropped: there is no telling where it belongs now |
//! | would leave [`SPAN_MIN`](diurna_sdk::SPAN_MIN)..=[`SPAN_MAX`](diurna_sdk::SPAN_MAX) after shifting | dropped, as the runtime would have rejected it |
//!
//! So a 20-minute commute before an event follows the event's start when it
//! moves, and a 10-minute cool-down follows its end when it is stretched.
//! Spans are in the item's own date frame (minutes from midnight of
//! `item.date`), so moving an item to another day at the same time of day
//! needs no shift. Entries are keyed by item id; the id of a series
//! occurrence contains its date (see [`item_id`](crate::item_id)), so an
//! occurrence moved to another day has nothing cached and gets no stale
//! attachments.

use std::collections::HashMap;

use diurna_sdk::{in_span_window, Attachment, Item, Span};

/// How many items' timing results are remembered per plugin. When a batch
/// would add more new items than fit, the whole cache is dropped first (the
/// next full recompute refills it), and one batch never inserts more than
/// this many, so the cache never exceeds it.
pub(crate) const TIMING_CACHE_LIMIT: usize = 10_000;

/// The last good `timing` attachments of one plugin, by (extension id, item
/// id), with the planned span they were computed for. They are served when a
/// batch fails or the plugin is paused.
///
/// If the item has moved or been resized since, the served attachments are
/// moved with it (see the module docs and [`TimingCache::lookup`]).
///
/// Entries are never aged out by time: they live until the cache is cleared
/// to make room, or the plugin is unregistered.
#[derive(Debug, Default)]
pub(crate) struct TimingCache {
    entries: HashMap<(String, String), (Span, Vec<Attachment>)>,
}

fn key(extension_id: &str, item: &Item) -> (String, String) {
    (extension_id.to_owned(), item.id.clone())
}

impl TimingCache {
    /// Remembers the attachments of a successful batch: `fresh[i]` belongs to
    /// `items[i]`.
    ///
    /// Known items are overwritten. If the new items would not fit, everything
    /// is forgotten first; a batch larger than [`TIMING_CACHE_LIMIT`] is
    /// remembered only up to the limit.
    pub(crate) fn store(&mut self, extension_id: &str, items: &[Item], fresh: &[Vec<Attachment>]) {
        let new = items
            .iter()
            .filter(|item| !self.entries.contains_key(&key(extension_id, item)))
            .count();
        if self.entries.len() + new > TIMING_CACHE_LIMIT {
            self.entries.clear();
        }
        for (item, attachments) in items.iter().zip(fresh) {
            let k = key(extension_id, item);
            if self.entries.len() >= TIMING_CACHE_LIMIT && !self.entries.contains_key(&k) {
                continue;
            }
            self.entries.insert(k, (item.planned, attachments.clone()));
        }
    }

    /// The remembered attachments of each of `items`, in order; empty for an
    /// item that was never computed.
    ///
    /// They are adjusted to the item's current plan if it differs from the
    /// one they were computed for; the rules are in the module docs.
    pub(crate) fn lookup(&self, extension_id: &str, items: &[Item]) -> Vec<Vec<Attachment>> {
        items
            .iter()
            .map(|item| match self.entries.get(&key(extension_id, item)) {
                Some((old, attachments)) => follow(*old, item.planned, attachments),
                None => Vec::new(),
            })
            .collect()
    }
}

/// `attachments`, computed for the plan `old`, adjusted to the plan `new`
/// (see the module docs for the rules).
fn follow(old: Span, new: Span, attachments: &[Attachment]) -> Vec<Attachment> {
    if old == new {
        return attachments.to_vec();
    }
    attachments
        .iter()
        .filter_map(|a| {
            follow_span(old, new, a.span).map(|span| Attachment::new(a.label.clone(), span))
        })
        .collect()
}

/// `span`, placed against the plan `old`, moved to follow the plan `new`:
/// before the old plan it moves with the start, after it with the end. `None`
/// if it overlapped the old plan or would leave the range plugins may return.
/// Also used to move attachments along with a logged actual (see
/// [`occupied`](crate::occupied)).
pub(crate) fn follow_span(old: Span, new: Span, span: Span) -> Option<Span> {
    let shift = if span.end <= old.start {
        new.start.saturating_sub(old.start)
    } else if span.start >= old.end {
        new.end.saturating_sub(old.end)
    } else {
        return None;
    };
    let moved = span.shifted(shift);
    in_span_window(&moved).then_some(moved)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(planned: Span) -> Item {
        Item::new(
            "i",
            "t/x",
            "x",
            diurna_sdk::Date::new(2026, 10, 12).unwrap(),
            planned,
        )
    }

    #[test]
    fn lookup_shifts_with_the_plan_and_drops_overlapping_attachments() {
        let mut cache = TimingCache::default();
        let before = Attachment::new("b", Span::new(500, 540));
        let after = Attachment::new("a", Span::new(600, 610));
        let inside = Attachment::new("in", Span::new(560, 580));
        cache.store(
            "e",
            &[item(Span::new(540, 600))],
            &[vec![before.clone(), after.clone(), inside]],
        );

        let same = cache.lookup("e", &[item(Span::new(540, 600))]);
        assert_eq!(same[0].len(), 3);

        let moved = cache.lookup("e", &[item(Span::new(660, 780))]);
        assert_eq!(
            moved[0],
            [
                Attachment::new("b", Span::new(620, 660)),
                Attachment::new("a", Span::new(780, 790)),
            ]
        );
    }

    #[test]
    fn lookup_drops_attachments_shifted_out_of_range() {
        let mut cache = TimingCache::default();
        let before = Attachment::new("b", Span::new(-2800, -2780));
        cache.store("e", &[item(Span::new(-2700, -2600))], &[vec![before]]);
        // Moved earlier: the attachment would start before SPAN_MIN.
        let moved = cache.lookup("e", &[item(Span::new(-2800, -2700))]);
        assert!(moved[0].is_empty());
        // Moved later it stays in range.
        let moved = cache.lookup("e", &[item(Span::new(-2600, -2500))]);
        assert_eq!(moved[0], [Attachment::new("b", Span::new(-2700, -2680))]);
    }
}
