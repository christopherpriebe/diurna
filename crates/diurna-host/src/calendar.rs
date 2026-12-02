//! Where the host reads calendar data from: the [`CalendarSource`] trait.
//!
//! The host builds the items and contexts it hands to plugins out of what the
//! user has stored: occurrences, the plugin fields on them, and plugin
//! settings. The proposal cache also asks which proposals the user dismissed
//! and which are already items. It reads all of it through this trait, so that
//!
//! - plugins never reach the store: the only code that sees both is the
//!   `impl CalendarSource for Store` below, and what leaves it is plain data;
//! - tests can feed the host a fake calendar (or an in-memory `Store`).
//!
//! `diurna-host` depends on `diurna-store` for that one impl. The trait stays
//! small (nine reads) and uses host-owned types, so nothing else in the
//! host mentions the store.

use std::collections::HashSet;

use diurna_sdk::{Date, Entry, Field, PluginData, Span};
use diurna_store::{Store, StoreError};
use thiserror::Error;

/// One item on one day, as the calendar stores it. The host turns these into
/// SDK [`Item`](diurna_sdk::Item)s (see [`item_id`](crate::item_id)).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarEntry {
    /// Id of the stored item (for a series occurrence, the series id).
    pub item_id: String,
    /// The date the occurrence starts on.
    pub date: Date,
    /// Display title.
    pub title: String,
    /// Full item type id.
    pub type_id: String,
    /// Planned span, in minutes from midnight of `date`.
    pub planned: Span,
    /// Whether this is an occurrence of a recurring series (as opposed to a
    /// one-off item or a detached copy).
    pub recurring: bool,
    /// The logged actual, in minutes from midnight of `date`.
    pub actual: Option<Span>,
    /// Key of the proposal the item was accepted from.
    pub source: Option<String>,
}

/// A calendar read failed (database error, malformed row, ...).
#[derive(Debug, Error)]
#[error("calendar read failed")]
pub struct CalendarError(#[source] Box<dyn std::error::Error + Send + Sync>);

impl CalendarError {
    /// Wraps the failure of a [`CalendarSource`] implementation.
    pub fn new(source: impl std::error::Error + Send + Sync + 'static) -> Self {
        CalendarError(Box::new(source))
    }
}

impl From<StoreError> for CalendarError {
    fn from(err: StoreError) -> Self {
        CalendarError::new(err)
    }
}

/// The read side of the calendar, as far as the host needs it.
///
/// Implemented for [`Store`]. Methods take `&self` and do no caching; a
/// [`RecomputePass`](crate::RecomputePass) reads `occurrences` once per merged
/// date range, `fields` once for all its occurrences, and `settings` once per
/// plugin.
pub trait CalendarSource {
    /// The occurrences visible in `from..=to`, with the same semantics as
    /// `Store::occurrences`: everything that *starts* in `[from - 1 day, to]`
    /// (the extra day is the lookback for items that cross midnight), series
    /// expanded, skips and detaches applied. Order does not matter.
    ///
    /// # Errors
    ///
    /// [`CalendarError`] if the calendar cannot be read.
    fn occurrences(&self, from: Date, to: Date) -> Result<Vec<CalendarEntry>, CalendarError>;

    /// The merged plugin fields of each `(item id, date)` request, from every
    /// plugin, one entry per request in the same order (day values already
    /// merged over series values, see `Store::fields_for_occurrences`).
    ///
    /// # Errors
    ///
    /// [`CalendarError`] if the calendar cannot be read.
    fn fields(&self, requests: &[(&str, Date)]) -> Result<Vec<Vec<PluginData>>, CalendarError>;

    /// The stored settings of `plugin`; settings never set are absent.
    ///
    /// # Errors
    ///
    /// [`CalendarError`] if the calendar cannot be read.
    fn settings(&self, plugin: &str) -> Result<Vec<Field>, CalendarError>;

    /// The keys of the proposals of `plugin` that the user dismissed.
    ///
    /// # Errors
    ///
    /// [`CalendarError`] if the calendar cannot be read.
    fn dismissed(&self, plugin: &str) -> Result<HashSet<String>, CalendarError>;

    /// The keys of the proposals of `plugin` the user dismissed at or after
    /// `since_ms` (epoch milliseconds), newest first, at most `limit`.
    ///
    /// # Errors
    ///
    /// [`CalendarError`] if the calendar cannot be read.
    fn dismissed_since(
        &self,
        plugin: &str,
        since_ms: u64,
        limit: usize,
    ) -> Result<Vec<String>, CalendarError>;

    /// The first `cap` entries of the collection `id` in list order, and
    /// whether that is all of them. A collection without entries is empty and
    /// complete.
    ///
    /// # Errors
    ///
    /// [`CalendarError`] if the calendar cannot be read.
    fn collection_entries(&self, id: &str, cap: usize)
        -> Result<(Vec<Entry>, bool), CalendarError>;

    /// Whether the collection `id` has an entry with this `key`.
    ///
    /// # Errors
    ///
    /// [`CalendarError`] if the calendar cannot be read.
    fn entry_exists(&self, id: &str, key: &str) -> Result<bool, CalendarError>;

    /// The date of the earliest stored item whose type is one of `type_ids`,
    /// a series counted from its first date. A migration reads all of a
    /// plugin's own items back to it (D56). The default answers `None` (a
    /// source that cannot tell), which leaves a history request as asked.
    ///
    /// # Errors
    ///
    /// [`CalendarError`] if the calendar cannot be read.
    fn earliest_date(&self, type_ids: &[String]) -> Result<Option<Date>, CalendarError> {
        let _ = type_ids;
        Ok(None)
    }

    /// Which of the proposal `keys` already are items: the distinct
    /// `(type id, source)` pairs of all items, anywhere in the calendar,
    /// whose `source` is one of `keys`. Must not read more than it is asked
    /// about (the proposal cache calls it with the keys of one plugin).
    ///
    /// # Errors
    ///
    /// [`CalendarError`] if the calendar cannot be read.
    fn accepted_sources(&self, keys: &[&str]) -> Result<HashSet<(String, String)>, CalendarError>;
}

impl CalendarSource for Store {
    fn occurrences(&self, from: Date, to: Date) -> Result<Vec<CalendarEntry>, CalendarError> {
        Ok(Store::occurrences(self, from, to)?
            .into_iter()
            .map(|o| CalendarEntry {
                item_id: o.item_id,
                date: o.date,
                title: o.title,
                type_id: o.type_id,
                planned: o.planned,
                recurring: o.recurring,
                actual: o.actual,
                source: o.source,
            })
            .collect())
    }

    fn fields(&self, requests: &[(&str, Date)]) -> Result<Vec<Vec<PluginData>>, CalendarError> {
        Ok(self.fields_for_occurrences(requests)?)
    }

    fn settings(&self, plugin: &str) -> Result<Vec<Field>, CalendarError> {
        Ok(Store::settings(self, plugin)?)
    }

    fn dismissed(&self, plugin: &str) -> Result<HashSet<String>, CalendarError> {
        Ok(Store::dismissed(self, plugin)?)
    }

    fn dismissed_since(
        &self,
        plugin: &str,
        since_ms: u64,
        limit: usize,
    ) -> Result<Vec<String>, CalendarError> {
        Ok(Store::dismissed_since(
            self,
            plugin,
            i64::try_from(since_ms).unwrap_or(i64::MAX),
            limit,
        )?)
    }

    fn collection_entries(
        &self,
        id: &str,
        cap: usize,
    ) -> Result<(Vec<Entry>, bool), CalendarError> {
        Ok(self.collection_snapshot(id, cap)?)
    }

    fn entry_exists(&self, id: &str, key: &str) -> Result<bool, CalendarError> {
        Ok(self.collection_entry_exists(id, key)?)
    }

    fn earliest_date(&self, type_ids: &[String]) -> Result<Option<Date>, CalendarError> {
        Ok(self.earliest_item_date(type_ids)?)
    }

    fn accepted_sources(&self, keys: &[&str]) -> Result<HashSet<(String, String)>, CalendarError> {
        Ok(Store::accepted_sources(self, keys)?)
    }
}
