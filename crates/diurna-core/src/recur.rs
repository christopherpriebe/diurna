//! Recurrence: rules, exceptions, range expansion and next-occurrence lookup.
//!
//! This is a port of `occursOn`, `findOcc`, `nextOcc` and `occurrences` from
//! `docs/prototype.html`. A series stores a rule string (`items.recur`), an
//! optional inclusive `until` date (`items.until`) and its first day
//! (`items.date`); together they form a [`Recurrence`]. Edits to single days
//! live in `item_exceptions` and are applied through an [`ExceptionSet`].
//!
//! # Rules and exceptions
//!
//! A [`Rule`] decides which dates a series falls on
//! ([`Recurrence::rule_matches`]). An [`Exception`] then removes one date:
//! [`ExceptionKind::Skip`] deletes the occurrence, and
//! [`ExceptionKind::Detached`] means the occurrence became a separate item.
//! Either way the series no longer occurs that day
//! ([`Recurrence::occurs_on`]).
//!
//! # Expanding a range
//!
//! - [`Recurrence::expand`] is the exact query: occurrences whose start date
//!   is within `[from, to]`.
//! - [`Recurrence::expand_overlapping`] is for drawing a view. It also scans
//!   the day before `from`, because an occurrence that crosses midnight (sleep
//!   from 23:30 to 07:00) starts on that earlier day but is visible on `from`.
//!   Each [`Occurrence`] keeps its own start date; the caller shifts the
//!   item's [`Span`](crate::Span) by the day offset to place it.
//! - [`Recurrence::next_occurrence`] finds the next (or else the previous)
//!   date within [`SEARCH_SPAN_DAYS`] of the series' own bounds, so an ended
//!   or far-future series is still found.
//!
//! The module is pure (no I/O, no clock), so the store, the host and quick-add
//! share it; recurrence stays in the core for every item type (D58). A series
//! that crosses midnight occurs on its start date only; the tail past midnight
//! belongs to that occurrence and does not create one for the next day.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::{CoreError, Date, Weekday};

/// How far [`Recurrence::next_occurrence`] (and the two directional searches
/// behind it) looks in each direction, in days, as in the prototype's
/// `findOcc`. It is counted from the series' nearest bound (its first day
/// going forward, its last day going back) when `from` lies outside it.
pub const SEARCH_SPAN_DAYS: i64 = 400;

/// A repeat rule. The stable string forms are `daily`, `weekdays` and
/// `weekly`, as stored in `items.recur`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rule {
    /// Every day.
    Daily,
    /// Monday to Friday.
    Weekdays,
    /// Once a week, on the weekday of the series' first day.
    Weekly,
}

impl Rule {
    /// The stable string stored in the `items.recur` column.
    pub fn as_str(self) -> &'static str {
        match self {
            Rule::Daily => "daily",
            Rule::Weekdays => "weekdays",
            Rule::Weekly => "weekly",
        }
    }
}

impl fmt::Display for Rule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Rule {
    type Err = CoreError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "daily" => Ok(Rule::Daily),
            "weekdays" => Ok(Rule::Weekdays),
            "weekly" => Ok(Rule::Weekly),
            other => Err(CoreError::UnknownRecurrence(other.to_string())),
        }
    }
}

/// What an exception does to a series on its date.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExceptionKind {
    /// The occurrence is removed.
    Skip,
    /// The occurrence was replaced by a separate concrete item with this id.
    Detached(String),
}

impl ExceptionKind {
    /// The stable string stored in `item_exceptions.kind`.
    pub fn as_str(&self) -> &'static str {
        match self {
            ExceptionKind::Skip => "skip",
            ExceptionKind::Detached(_) => "detached",
        }
    }

    /// The id of the replacing item, for [`ExceptionKind::Detached`].
    pub fn detached_id(&self) -> Option<&str> {
        match self {
            ExceptionKind::Skip => None,
            ExceptionKind::Detached(id) => Some(id),
        }
    }

    /// Builds a kind from the `item_exceptions.kind` and `detached_id`
    /// columns. A skip must have no id and a detach must have one; any other
    /// pairing fails with [`CoreError::MismatchedException`].
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::UnknownExceptionKind`] for a kind other than
    /// `skip` or `detached`, and [`CoreError::MismatchedException`] if the
    /// kind and `detached_id` disagree.
    pub fn from_columns(kind: &str, detached_id: Option<&str>) -> Result<Self, CoreError> {
        match (kind, detached_id) {
            ("skip", None) => Ok(ExceptionKind::Skip),
            ("detached", Some(id)) => Ok(ExceptionKind::Detached(id.to_string())),
            ("skip" | "detached", _) => Err(CoreError::MismatchedException {
                kind: kind.to_string(),
                detached_id: detached_id.map(str::to_string),
            }),
            (other, _) => Err(CoreError::UnknownExceptionKind(other.to_string())),
        }
    }
}

impl fmt::Display for ExceptionKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One `item_exceptions` row for a series (the series id is implied by the
/// set it is placed in).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Exception {
    /// The affected occurrence date.
    pub date: Date,
    /// Skip or detach.
    pub kind: ExceptionKind,
}

/// The exceptions of one series, at most one per date.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExceptionSet {
    by_date: BTreeMap<Date, Exception>,
}

impl ExceptionSet {
    /// An empty set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an exception, replacing any earlier one on the same date.
    pub fn insert(&mut self, exception: Exception) {
        self.by_date.insert(exception.date, exception);
    }

    /// Adds a skip for `date`.
    pub fn skip(&mut self, date: Date) {
        self.insert(Exception {
            date,
            kind: ExceptionKind::Skip,
        });
    }

    /// Records that the occurrence on `date` became the item `detached_id`.
    pub fn detach(&mut self, date: Date, detached_id: impl Into<String>) {
        self.insert(Exception {
            date,
            kind: ExceptionKind::Detached(detached_id.into()),
        });
    }

    /// The exception on `date`, if any.
    pub fn get(&self, date: Date) -> Option<&Exception> {
        self.by_date.get(&date)
    }

    /// True if the series produces no occurrence on `date`. Both skipped and
    /// detached dates are suppressed.
    pub fn suppresses(&self, date: Date) -> bool {
        self.by_date.contains_key(&date)
    }

    /// Number of exceptions.
    pub fn len(&self) -> usize {
        self.by_date.len()
    }

    /// True if there are no exceptions.
    pub fn is_empty(&self) -> bool {
        self.by_date.is_empty()
    }
}

impl FromIterator<Exception> for ExceptionSet {
    /// Collects exceptions; a later one replaces an earlier one on the same
    /// date, as with [`ExceptionSet::insert`].
    fn from_iter<I: IntoIterator<Item = Exception>>(iter: I) -> Self {
        ExceptionSet {
            by_date: iter.into_iter().map(|e| (e.date, e)).collect(),
        }
    }
}

/// A concrete occurrence of a series on one date.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Occurrence {
    /// Id of the series (`items.id`).
    pub series_id: String,
    /// The date the occurrence starts on.
    pub date: Date,
}

/// A recurrence: a rule anchored at the series' first day, with an optional
/// inclusive end date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Recurrence {
    rule: Rule,
    start: Date,
    until: Option<Date>,
}

impl Recurrence {
    /// Builds a recurrence starting on `start`. `until` is inclusive. As in
    /// the prototype, an `until` before `start` is accepted and yields a
    /// series with no occurrences.
    pub fn new(rule: Rule, start: Date, until: Option<Date>) -> Self {
        Recurrence { rule, start, until }
    }

    /// Builds a recurrence from the `items.recur` string, `items.date` and
    /// `items.until` columns.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::UnknownRecurrence`] if `recur` is not a known
    /// rule string.
    pub fn from_columns(recur: &str, start: Date, until: Option<Date>) -> Result<Self, CoreError> {
        Ok(Recurrence::new(recur.parse()?, start, until))
    }

    /// The repeat rule.
    pub fn rule(&self) -> Rule {
        self.rule
    }

    /// First day of the series.
    pub fn start(&self) -> Date {
        self.start
    }

    /// Inclusive last day, if the series ends.
    pub fn until(&self) -> Option<Date> {
        self.until
    }

    /// Port of `occursOn` for a recurring item: whether the rule alone
    /// (ignoring exceptions) puts an occurrence on `date`.
    pub fn rule_matches(&self, date: Date) -> bool {
        if date < self.start || self.until.is_some_and(|u| date > u) {
            return false;
        }
        match self.rule {
            Rule::Daily => true,
            Rule::Weekdays => !matches!(date.weekday(), Weekday::Sat | Weekday::Sun),
            Rule::Weekly => date.weekday() == self.start.weekday(),
        }
    }

    /// Whether the series occurs on `date` once `exceptions` are applied.
    pub fn occurs_on(&self, date: Date, exceptions: &ExceptionSet) -> bool {
        self.rule_matches(date) && !exceptions.suppresses(date)
    }

    /// The exact-date query: every occurrence whose start date is in
    /// `[from, to]` (both inclusive), in date order. Returns nothing if
    /// `from > to`. Use [`Recurrence::expand_overlapping`] to draw a view.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::{Date, ExceptionSet, Recurrence, Rule};
    ///
    /// let start = Date::parse("2025-03-03")?; // a Monday
    /// let weekly = Recurrence::new(Rule::Weekly, start, None);
    /// let mut exceptions = ExceptionSet::new();
    /// exceptions.skip(Date::parse("2025-03-10")?);
    ///
    /// let occurrences = weekly.expand(
    ///     "gym",
    ///     Date::parse("2025-03-01")?,
    ///     Date::parse("2025-03-20")?,
    ///     &exceptions,
    /// );
    /// let dates: Vec<_> = occurrences.iter().map(|o| o.date.to_string()).collect();
    /// assert_eq!(dates, ["2025-03-03", "2025-03-17"]); // the 10th is skipped
    /// # Ok::<(), diurna_core::CoreError>(())
    /// ```
    pub fn expand(
        &self,
        series_id: &str,
        from: Date,
        to: Date,
        exceptions: &ExceptionSet,
    ) -> Vec<Occurrence> {
        self.expand_from(series_id, from, from, to, exceptions)
    }

    /// The overlap query, matching the prototype's `occurrences`, which
    /// expands from one day before the view: every occurrence with a start
    /// date in `[from - 1 day, to]`, in date order. The extra night before
    /// `from` is included so that an occurrence crossing midnight can draw
    /// its tail on the first visible day; each occurrence keeps its own start
    /// date. Returns nothing if `from > to`.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::{Date, ExceptionSet, Recurrence, Rule};
    ///
    /// // A nightly sleep (23:30 to 07:00) starting on the 1st.
    /// let sleep = Recurrence::new(Rule::Daily, Date::parse("2025-03-01")?, None);
    /// let day = Date::parse("2025-03-09")?;
    /// let none = ExceptionSet::new();
    ///
    /// // The exact query sees only the occurrence that starts on the 9th...
    /// assert_eq!(sleep.expand("sleep", day, day, &none).len(), 1);
    /// // ...the overlap query also returns the night that began on the 8th,
    /// // whose tail is visible on the morning of the 9th.
    /// let dates: Vec<_> = sleep
    ///     .expand_overlapping("sleep", day, day, &none)
    ///     .iter()
    ///     .map(|o| o.date.to_string())
    ///     .collect();
    /// assert_eq!(dates, ["2025-03-08", "2025-03-09"]);
    /// # Ok::<(), diurna_core::CoreError>(())
    /// ```
    pub fn expand_overlapping(
        &self,
        series_id: &str,
        from: Date,
        to: Date,
        exceptions: &ExceptionSet,
    ) -> Vec<Occurrence> {
        // At the earliest representable date there is no day before to scan.
        let lookback = from.add_days(-1).unwrap_or(from);
        self.expand_from(series_id, from, lookback, to, exceptions)
    }

    /// Occurrences starting in `[scan_from, to]`, where `scan_from` is
    /// `view_from` or the day before it. Empty if the view itself is empty
    /// (`view_from > to`), so the lookback day alone never produces a result.
    fn expand_from(
        &self,
        series_id: &str,
        view_from: Date,
        scan_from: Date,
        to: Date,
        exceptions: &ExceptionSet,
    ) -> Vec<Occurrence> {
        if view_from > to {
            return Vec::new();
        }
        let first = scan_from.max(self.start).to_epoch_days();
        let last = self.until.map_or(to, |u| u.min(to)).to_epoch_days();
        (first..=last)
            .map_while(|n| Date::from_epoch_days(n).ok())
            .filter(|d| self.occurs_on(*d, exceptions))
            .map(|date| Occurrence {
                series_id: series_id.to_string(),
                date,
            })
            .collect()
    }

    /// The first occurrence on or after `from`, looking at most
    /// [`SEARCH_SPAN_DAYS`] days ahead of `max(from, start)`. A series that
    /// starts later than `from` is searched from its first day, so a
    /// far-future series is found however far away it is.
    pub fn next_on_or_after(&self, from: Date, exceptions: &ExceptionSet) -> Option<Date> {
        self.search(from.max(self.start), 1, exceptions)
    }

    /// The last occurrence on or before `from`, looking at most
    /// [`SEARCH_SPAN_DAYS`] days back from `min(from, until)`. A series that
    /// ended before `from` is searched from its last day, so an old, ended
    /// series is found however long ago it ended.
    pub fn prev_on_or_before(&self, from: Date, exceptions: &ExceptionSet) -> Option<Date> {
        self.search(self.until.map_or(from, |u| u.min(from)), -1, exceptions)
    }

    /// Port of `nextOcc`: the next occurrence on or after `from` (the
    /// prototype passes today), or, when none is found ahead, the most
    /// recent one on or before `from`. Unlike the prototype's `findOcc`, the
    /// scan is anchored at the series' own bounds (see
    /// [`Recurrence::next_on_or_after`] and
    /// [`Recurrence::prev_on_or_before`]), so a series whose days are all
    /// more than [`SEARCH_SPAN_DAYS`] days from `from` still has a result.
    pub fn next_occurrence(&self, from: Date, exceptions: &ExceptionSet) -> Option<Date> {
        self.next_on_or_after(from, exceptions)
            .or_else(|| self.prev_on_or_before(from, exceptions))
    }

    /// Scans [`SEARCH_SPAN_DAYS`] days from `origin` in direction `dir`
    /// (`1` or `-1`) for an occurrence; the rule check rejects days outside
    /// the series' bounds.
    fn search(&self, origin: Date, dir: i64, exceptions: &ExceptionSet) -> Option<Date> {
        let origin = origin.to_epoch_days();
        (0..=SEARCH_SPAN_DAYS)
            .map_while(|i| Date::from_epoch_days(origin + i * dir).ok())
            .find(|d| self.occurs_on(*d, exceptions))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Date {
        Date::parse(s).unwrap()
    }

    fn rec(rule: Rule, start: &str, until: Option<&str>) -> Recurrence {
        Recurrence::new(rule, d(start), until.map(d))
    }

    fn dates(occ: &[Occurrence]) -> Vec<String> {
        occ.iter().map(|o| o.date.to_string()).collect()
    }

    fn none() -> ExceptionSet {
        ExceptionSet::new()
    }

    #[test]
    fn recur_rule_strings_are_stable() {
        for (rule, s) in [
            (Rule::Daily, "daily"),
            (Rule::Weekdays, "weekdays"),
            (Rule::Weekly, "weekly"),
        ] {
            assert_eq!(rule.as_str(), s);
            assert_eq!(rule.to_string(), s);
            assert_eq!(s.parse::<Rule>().unwrap(), rule);
            assert_eq!(serde_json::to_string(&rule).unwrap(), format!("\"{s}\""));
        }
        assert_eq!(
            "monthly".parse::<Rule>(),
            Err(CoreError::UnknownRecurrence("monthly".into()))
        );
        assert!("Daily".parse::<Rule>().is_err());
        assert!("".parse::<Rule>().is_err());
    }

    #[test]
    fn recur_exception_kind_columns() {
        assert_eq!(ExceptionKind::Skip.as_str(), "skip");
        assert_eq!(ExceptionKind::Detached("i".into()).as_str(), "detached");
        assert_eq!(ExceptionKind::Skip.detached_id(), None);
        assert_eq!(ExceptionKind::Detached("i".into()).detached_id(), Some("i"));
        assert_eq!(
            ExceptionKind::from_columns("skip", None),
            Ok(ExceptionKind::Skip)
        );
        assert_eq!(
            ExceptionKind::from_columns("detached", Some("item-9")),
            Ok(ExceptionKind::Detached("item-9".into()))
        );
        // Unknown kind.
        assert_eq!(
            ExceptionKind::from_columns("x", None),
            Err(CoreError::UnknownExceptionKind("x".into()))
        );
        // Mismatched kind / id pairs are rejected.
        assert_eq!(
            ExceptionKind::from_columns("skip", Some("i")),
            Err(CoreError::MismatchedException {
                kind: "skip".into(),
                detached_id: Some("i".into()),
            })
        );
        assert_eq!(
            ExceptionKind::from_columns("detached", None),
            Err(CoreError::MismatchedException {
                kind: "detached".into(),
                detached_id: None,
            })
        );
    }

    #[test]
    fn recur_from_columns() {
        let r =
            Recurrence::from_columns("weekdays", d("2025-03-10"), Some(d("2025-03-20"))).unwrap();
        assert_eq!(r.rule(), Rule::Weekdays);
        assert_eq!(r.start(), d("2025-03-10"));
        assert_eq!(r.until(), Some(d("2025-03-20")));
        assert!(Recurrence::from_columns("nope", d("2025-03-10"), None).is_err());
    }

    #[test]
    fn recur_until_before_start_is_an_empty_series() {
        let r = Recurrence::new(Rule::Daily, d("2025-03-10"), Some(d("2025-03-09")));
        assert!(r
            .expand("s", d("2025-03-01"), d("2025-03-31"), &none())
            .is_empty());
        assert!(r
            .expand_overlapping("s", d("2025-03-01"), d("2025-03-31"), &none())
            .is_empty());
        assert!(!r.occurs_on(d("2025-03-10"), &none()));
        assert_eq!(r.next_occurrence(d("2025-03-10"), &none()), None);
        // until == start is a one-day series.
        let r = rec(Rule::Daily, "2025-03-10", Some("2025-03-10"));
        assert_eq!(
            dates(&r.expand("s", d("2025-03-01"), d("2025-03-31"), &none())),
            ["2025-03-10"]
        );
    }

    #[test]
    fn recur_until_is_inclusive() {
        let r = rec(Rule::Daily, "2025-03-01", Some("2025-03-05"));
        let occ = r.expand("s", d("2025-03-01"), d("2025-03-31"), &none());
        assert_eq!(
            dates(&occ),
            [
                "2025-03-01",
                "2025-03-02",
                "2025-03-03",
                "2025-03-04",
                "2025-03-05"
            ]
        );
        assert!(r.occurs_on(d("2025-03-05"), &none()));
        assert!(!r.occurs_on(d("2025-03-06"), &none()));
        // Weekly with until landing exactly on an occurrence day.
        let w = rec(Rule::Weekly, "2025-03-03", Some("2025-03-17"));
        let occ = w.expand("s", d("2025-03-01"), d("2025-04-30"), &none());
        assert_eq!(dates(&occ), ["2025-03-03", "2025-03-10", "2025-03-17"]);
    }

    #[test]
    fn recur_series_starting_mid_range() {
        let r = rec(Rule::Daily, "2025-03-04", None);
        let occ = r.expand("s", d("2025-03-01"), d("2025-03-06"), &none());
        assert_eq!(dates(&occ), ["2025-03-04", "2025-03-05", "2025-03-06"]);
        assert!(occ.iter().all(|o| o.series_id == "s"));
    }

    #[test]
    fn recur_series_starting_before_range() {
        let r = rec(Rule::Daily, "2024-01-01", None);
        let occ = r.expand("s", d("2025-03-08"), d("2025-03-10"), &none());
        assert_eq!(dates(&occ), ["2025-03-08", "2025-03-09", "2025-03-10"]);
        // Weekly keeps the weekday of the original start far back.
        let w = rec(Rule::Weekly, "2024-01-01", None); // a Monday
        let occ = w.expand("s", d("2025-03-08"), d("2025-03-16"), &none());
        assert_eq!(dates(&occ), ["2025-03-10"]);
    }

    #[test]
    fn recur_series_entirely_after_or_before_range() {
        let r = rec(Rule::Daily, "2025-06-01", None);
        assert!(r
            .expand("s", d("2025-03-01"), d("2025-03-31"), &none())
            .is_empty());
        let r = rec(Rule::Daily, "2025-01-01", Some("2025-01-31"));
        assert!(r
            .expand("s", d("2025-03-01"), d("2025-03-31"), &none())
            .is_empty());
    }

    #[test]
    fn recur_month_and_year_ends() {
        let r = rec(Rule::Daily, "2025-01-01", None);
        let occ = r.expand("s", d("2025-01-30"), d("2025-02-02"), &none());
        assert_eq!(
            dates(&occ),
            ["2025-01-30", "2025-01-31", "2025-02-01", "2025-02-02"]
        );
        let occ = r.expand("s", d("2025-12-30"), d("2026-01-02"), &none());
        assert_eq!(
            dates(&occ),
            ["2025-12-30", "2025-12-31", "2026-01-01", "2026-01-02"]
        );
        // Weekly across the year end: 2025-12-29 is a Monday.
        let w = rec(Rule::Weekly, "2025-12-22", None);
        let occ = w.expand("s", d("2025-12-20"), d("2026-01-12"), &none());
        assert_eq!(
            dates(&occ),
            ["2025-12-22", "2025-12-29", "2026-01-05", "2026-01-12"]
        );
    }

    #[test]
    fn recur_leap_day() {
        let r = rec(Rule::Daily, "2024-02-27", None);
        let occ = r.expand("s", d("2024-02-27"), d("2024-03-01"), &none());
        assert_eq!(
            dates(&occ),
            ["2024-02-27", "2024-02-28", "2024-02-29", "2024-03-01"]
        );
        let occ = r.expand("s", d("2025-02-27"), d("2025-03-01"), &none());
        assert_eq!(dates(&occ), ["2025-02-27", "2025-02-28", "2025-03-01"]);
        // Weekly starting on Feb 29 2024 (Thursday) continues on Thursdays.
        let w = rec(Rule::Weekly, "2024-02-29", None);
        let occ = w.expand("s", d("2024-02-29"), d("2024-03-14"), &none());
        assert_eq!(dates(&occ), ["2024-02-29", "2024-03-07", "2024-03-14"]);
        assert!(w.occurs_on(d("2025-02-27"), &none()));
    }

    #[test]
    fn recur_weekdays_across_a_weekend() {
        // 2025-03-07 is a Friday, 03-10 a Monday.
        let r = rec(Rule::Weekdays, "2025-03-03", None);
        let occ = r.expand("s", d("2025-03-06"), d("2025-03-11"), &none());
        assert_eq!(
            dates(&occ),
            ["2025-03-06", "2025-03-07", "2025-03-10", "2025-03-11"]
        );
        // A weekdays series that starts on a Saturday first occurs Monday.
        let sat = rec(Rule::Weekdays, "2025-03-08", None);
        let occ = sat.expand("s", d("2025-03-08"), d("2025-03-11"), &none());
        assert_eq!(dates(&occ), ["2025-03-10", "2025-03-11"]);
    }

    #[test]
    fn recur_weekly_on_the_series_weekday() {
        // 2025-03-12 is a Wednesday.
        let r = rec(Rule::Weekly, "2025-03-12", None);
        let occ = r.expand("s", d("2025-03-01"), d("2025-04-05"), &none());
        assert_eq!(
            dates(&occ),
            ["2025-03-12", "2025-03-19", "2025-03-26", "2025-04-02"]
        );
        assert!(occ.iter().all(|o| o.date.weekday() == crate::Weekday::Wed));
    }

    #[test]
    fn recur_skipped_days_produce_no_occurrence() {
        let r = rec(Rule::Daily, "2025-03-01", None);
        let mut ex = ExceptionSet::new();
        ex.skip(d("2025-03-03"));
        let occ = r.expand("s", d("2025-03-01"), d("2025-03-05"), &ex);
        assert_eq!(
            dates(&occ),
            ["2025-03-01", "2025-03-02", "2025-03-04", "2025-03-05"]
        );
        assert!(!r.occurs_on(d("2025-03-03"), &ex));
        assert!(r.rule_matches(d("2025-03-03")));
        // A skip on a day the rule never matches changes nothing.
        let w = rec(Rule::Weekdays, "2025-03-03", None);
        let mut ex = ExceptionSet::new();
        ex.skip(d("2025-03-08"));
        assert_eq!(
            w.expand("s", d("2025-03-07"), d("2025-03-10"), &ex).len(),
            2
        );
    }

    #[test]
    fn recur_detached_days_produce_no_series_occurrence() {
        let r = rec(Rule::Weekly, "2025-03-03", None);
        let mut ex = ExceptionSet::new();
        ex.detach(d("2025-03-10"), "item-9");
        let occ = r.expand("s", d("2025-03-03"), d("2025-03-24"), &ex);
        assert_eq!(dates(&occ), ["2025-03-03", "2025-03-17", "2025-03-24"]);
        let e = ex.get(d("2025-03-10")).unwrap();
        assert_eq!(e.kind, ExceptionKind::Detached("item-9".into()));
        assert_eq!(e.kind.detached_id(), Some("item-9"));
    }

    #[test]
    fn recur_exception_set_collects_and_replaces() {
        let set: ExceptionSet = [
            Exception {
                date: d("2025-03-01"),
                kind: ExceptionKind::Skip,
            },
            Exception {
                date: d("2025-03-01"),
                kind: ExceptionKind::Detached("x".into()),
            },
        ]
        .into_iter()
        .collect();
        assert_eq!(set.len(), 1);
        assert!(!set.is_empty());
        assert_eq!(
            set.get(d("2025-03-01")).unwrap().kind,
            ExceptionKind::Detached("x".into())
        );
        assert!(ExceptionSet::new().is_empty());
    }

    #[test]
    fn recur_empty_range() {
        let r = rec(Rule::Daily, "2025-03-01", None);
        // from after to
        assert!(r
            .expand("s", d("2025-03-10"), d("2025-03-09"), &none())
            .is_empty());
        // a single-day range is not empty
        assert_eq!(
            dates(&r.expand("s", d("2025-03-10"), d("2025-03-10"), &none())),
            ["2025-03-10"]
        );
        // a range with no matching day
        let w = rec(Rule::Weekly, "2025-03-03", None);
        assert!(w
            .expand("s", d("2025-03-04"), d("2025-03-09"), &none())
            .is_empty());
    }

    #[test]
    fn recur_expand_at_calendar_limits() {
        let r = rec(Rule::Daily, "9999-12-30", None);
        let occ = r.expand("s", d("9999-12-29"), d("9999-12-31"), &none());
        assert_eq!(dates(&occ), ["9999-12-30", "9999-12-31"]);
    }

    #[test]
    fn recur_overlapping_includes_the_previous_day() {
        // Sleep 23:30 -> 07:00 next day, daily from 2025-03-01 to 03-03.
        let r = rec(Rule::Daily, "2025-03-01", Some("2025-03-03"));
        // `expand` is the exact-date query: one occurrence per start date.
        let occ = r.expand("sleep", d("2025-03-01"), d("2025-03-10"), &none());
        assert_eq!(dates(&occ), ["2025-03-01", "2025-03-02", "2025-03-03"]);
        // A view starting on 03-04 shows the tail of the 03-03 night, so the
        // overlap query returns that occurrence under its start date.
        let occ = r.expand_overlapping("sleep", d("2025-03-04"), d("2025-03-09"), &none());
        assert_eq!(dates(&occ), ["2025-03-03"]);
        assert!(r
            .expand("sleep", d("2025-03-04"), d("2025-03-09"), &none())
            .is_empty());
        // Within a range it adds exactly the day before `from`.
        let w = rec(Rule::Weekly, "2025-03-03", None);
        let occ = w.expand_overlapping("sleep", d("2025-03-04"), d("2025-03-17"), &none());
        assert_eq!(dates(&occ), ["2025-03-03", "2025-03-10", "2025-03-17"]);
        let occ = w.expand("sleep", d("2025-03-04"), d("2025-03-17"), &none());
        assert_eq!(dates(&occ), ["2025-03-10", "2025-03-17"]);
        // The lookback respects exceptions, the series start and `from > to`.
        let mut ex = ExceptionSet::new();
        ex.skip(d("2025-03-03"));
        assert!(w
            .expand_overlapping("sleep", d("2025-03-04"), d("2025-03-09"), &ex)
            .is_empty());
        let late = rec(Rule::Daily, "2025-03-05", None);
        let occ = late.expand_overlapping("s", d("2025-03-05"), d("2025-03-05"), &none());
        assert_eq!(dates(&occ), ["2025-03-05"]);
        assert!(late
            .expand_overlapping("s", d("2025-03-10"), d("2025-03-09"), &none())
            .is_empty());
    }

    #[test]
    fn recur_overlapping_at_calendar_limits() {
        let r = rec(Rule::Daily, "0001-01-01", None);
        let occ = r.expand_overlapping("s", d("0001-01-01"), d("0001-01-02"), &none());
        assert_eq!(dates(&occ), ["0001-01-01", "0001-01-02"]);
    }

    #[test]
    fn recur_next_occurrence_forward() {
        let r = rec(Rule::Weekly, "2025-03-03", None); // Mondays
        let ex = none();
        // On an occurrence day it returns that day.
        assert_eq!(
            r.next_occurrence(d("2025-03-10"), &ex),
            Some(d("2025-03-10"))
        );
        // Otherwise the next one.
        assert_eq!(
            r.next_occurrence(d("2025-03-11"), &ex),
            Some(d("2025-03-17"))
        );
        // Before the series starts it finds the first occurrence.
        assert_eq!(
            r.next_occurrence(d("2025-01-01"), &ex),
            Some(d("2025-03-03"))
        );
        assert_eq!(
            r.next_on_or_after(d("2025-03-04"), &ex),
            Some(d("2025-03-10"))
        );
    }

    #[test]
    fn recur_next_occurrence_falls_back_to_last_past() {
        let r = rec(Rule::Daily, "2025-01-01", Some("2025-01-10"));
        let ex = none();
        assert_eq!(
            r.next_occurrence(d("2025-02-01"), &ex),
            Some(d("2025-01-10"))
        );
        assert_eq!(r.next_on_or_after(d("2025-02-01"), &ex), None);
        assert_eq!(
            r.prev_on_or_before(d("2025-02-01"), &ex),
            Some(d("2025-01-10"))
        );
        // The scan starts at the series' last day, so a long-ended series is
        // still found.
        assert_eq!(
            r.next_occurrence(d("2031-01-01"), &ex),
            Some(d("2025-01-10"))
        );
    }

    #[test]
    fn recur_next_occurrence_finds_a_far_future_series() {
        let r = rec(Rule::Weekly, "2030-06-03", None);
        let ex = none();
        // More than 400 days ahead: the scan starts at the first day.
        assert_eq!(
            r.next_occurrence(d("2026-11-19"), &ex),
            Some(d("2030-06-03"))
        );
        assert_eq!(
            r.next_on_or_after(d("2026-11-19"), &ex),
            Some(d("2030-06-03"))
        );
        assert_eq!(r.prev_on_or_before(d("2026-11-19"), &ex), None);
    }

    #[test]
    fn recur_next_occurrence_gives_up_after_the_span_of_exceptions() {
        let r = rec(Rule::Daily, "2025-01-01", Some("2025-01-02"));
        let mut ex = ExceptionSet::new();
        ex.skip(d("2025-01-01"));
        ex.skip(d("2025-01-02"));
        assert_eq!(r.next_occurrence(d("2031-01-01"), &ex), None);
        // Nothing but skipped days within the span ahead of the start.
        let r = rec(Rule::Daily, "2030-01-01", None);
        let mut ex = ExceptionSet::new();
        for n in 0..=SEARCH_SPAN_DAYS {
            if let Ok(day) = d("2030-01-01").add_days(n) {
                ex.skip(day);
            }
        }
        assert_eq!(
            r.next_on_or_after(d("2026-01-01"), &ex),
            None,
            "the whole span is skipped"
        );
    }

    #[test]
    fn recur_next_occurrence_honours_exceptions() {
        let r = rec(Rule::Daily, "2025-03-01", None);
        let mut ex = ExceptionSet::new();
        ex.skip(d("2025-03-10"));
        ex.detach(d("2025-03-11"), "i");
        assert_eq!(
            r.next_occurrence(d("2025-03-10"), &ex),
            Some(d("2025-03-12"))
        );
        // Everything ahead suppressed within the window falls back to past.
        let one = rec(Rule::Daily, "2025-03-01", Some("2025-03-02"));
        let mut ex = ExceptionSet::new();
        ex.skip(d("2025-03-02"));
        assert_eq!(
            one.next_occurrence(d("2025-03-05"), &ex),
            Some(d("2025-03-01"))
        );
        ex.skip(d("2025-03-01"));
        assert_eq!(one.next_occurrence(d("2025-03-05"), &ex), None);
    }

    #[test]
    fn recur_serde_roundtrip() {
        let r = rec(Rule::Weekdays, "2025-03-03", Some("2025-04-01"));
        let json = serde_json::to_string(&r).unwrap();
        assert_eq!(serde_json::from_str::<Recurrence>(&json).unwrap(), r);
    }
}
