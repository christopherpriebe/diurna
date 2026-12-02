//! Inputs and outputs of the hooks: the WIT `extension`, `planner`, `rules`
//! and `stats` interfaces.
//!
//! Each hook of the [`Plugin`](crate::Plugin) trait takes a [`Context`] (or,
//! for `timing`, an [`Item`](crate::Item)) and returns a list of one of these
//! output types:
//!
//! | Hook | Returns |
//! | --- | --- |
//! | `timing` | [`Attachment`] |
//! | `plan` | [`Proposal`], shown as a [`Mode::Ghost`] or [`Mode::Standing`] |
//! | `check` | [`Warning`] of some [`Severity`], about a [`Subject`] |
//! | `summarize` | [`Stat`], over a [`View`] |
//!
//! The parser, command, validator and migration hooks have their types in
//! their own modules: see [`Reading`](crate::Reading),
//! [`Prepared`](crate::Prepared), [`Problem`](crate::Problem) and
//! [`Stored`](crate::Stored).
//!
//! It also holds [`SPAN_MIN`] and [`SPAN_MAX`], the window the host accepts
//! for the spans in that output, and [`in_span_window`], the one place that
//! window is checked (by the host's validation and stale-attachment cache and
//! by built-ins that stay inside it).
//!
//! The module is private; the items are re-exported from the crate root.

use diurna_core::{Date, Minutes, Span};
use serde::{Deserialize, Serialize};

use crate::types::{Collection, Field, FieldValue, Item};

/// Earliest span start or end the host accepts in plugin output (proposals,
/// attachments), in minutes from the item's midnight: two days before it.
pub const SPAN_MIN: i32 = -2 * 24 * 60;

/// Latest span start or end the host accepts in plugin output, in minutes
/// from the item's midnight: three days after it (two days after the end of
/// its date).
pub const SPAN_MAX: i32 = 3 * 24 * 60;

/// Whether both ends of `span` lie within [`SPAN_MIN`]..=[`SPAN_MAX`]. Does
/// not check that the span is well-formed (see [`Span::is_valid`]).
///
/// # Examples
///
/// ```
/// use diurna_sdk::{in_span_window, Span, SPAN_MAX, SPAN_MIN};
///
/// assert!(in_span_window(&Span::new(SPAN_MIN, SPAN_MAX)));
/// assert!(!in_span_window(&Span::new(SPAN_MIN - 1, 0)));
/// assert!(!in_span_window(&Span::new(0, SPAN_MAX + 1)));
/// ```
pub fn in_span_window(span: &Span) -> bool {
    span.start >= SPAN_MIN && span.end <= SPAN_MAX
}

/// Time an extension attaches to an item, e.g. a commute before it. Returned
/// by [`Plugin::timing`](crate::Plugin::timing). WIT: `extension.attachment`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attachment {
    /// What the time is for.
    pub label: String,
    /// The attached time, in minutes relative to the item's date (see
    /// [`Span`]).
    pub span: Span,
}

impl Attachment {
    /// Builds an attachment of `span`, labelled `label`.
    pub fn new(label: impl Into<String>, span: Span) -> Self {
        Attachment {
            label: label.into(),
            span,
        }
    }
}

/// How the host presents a [`Proposal`]. WIT: `planner.mode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// A suggestion the user can accept, edit or dismiss.
    Ghost,
    /// A suggestion that becomes a real item by itself, like a recurrence.
    Standing,
}

/// What the host passes to [`Plugin::plan`](crate::Plugin::plan),
/// [`check`](crate::Plugin::check) and
/// [`summarize`](crate::Plugin::summarize) (and inside an
/// [`Invocation`](crate::Invocation)). WIT: `types.context`.
///
/// Which items it carries depends on the hook: `plan` receives the plugin's
/// history request, `check` every plugin's items in the visible window plus
/// the plugin's own history request, and `summarize` the history request plus
/// the requested types over the [`View`]. `occupied` spans are filled in in
/// every case.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Context {
    /// The current local date.
    pub today: Date,
    /// The current local time, in minutes from midnight of `today`.
    pub now: Minutes,
    /// The last day (inclusive) the planner should propose for.
    pub horizon_end: Date,
    /// The items, see the type docs.
    pub items: Vec<Item>,
    /// The plugin's own settings: stored values merged over the declared
    /// defaults.
    pub settings: Vec<Field>,
    /// `plan` only: the plugin's own proposal keys dismissed in the history
    /// window, newest first, at most [`MAX_ENTRIES`](crate::MAX_ENTRIES).
    pub dismissed: Vec<String>,
    /// Snapshots of the plugin's own collections (always, even empty ones) plus
    /// those of the other plugins' collections it `reads` that are installed.
    /// Each holds at most [`MAX_SNAPSHOT_ENTRIES`](crate::MAX_SNAPSHOT_ENTRIES)
    /// entries, in the order the user arranged them.
    pub collections: Vec<Collection>,
}

impl Context {
    /// A context with no dismissed keys and no collections, which is all most
    /// hooks (and tests) need besides the first five fields.
    pub fn new(
        today: Date,
        now: Minutes,
        horizon_end: Date,
        items: Vec<Item>,
        settings: Vec<Field>,
    ) -> Self {
        Context {
            today,
            now,
            horizon_end,
            items,
            settings,
            dismissed: Vec::new(),
            collections: Vec::new(),
        }
    }
}

/// A suggested item, returned by [`Plugin::plan`](crate::Plugin::plan).
/// WIT: `planner.proposal`.
///
/// Build one with [`Proposal::new`], then add plan fields and a mode with the
/// chained methods.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Proposal {
    /// Stable across recomputes, e.g. `"run:2026-W43:long"`; the host uses it
    /// to keep dismissals and accepted items attached to the same proposal.
    pub key: String,
    /// Full type id of the item to create.
    pub type_id: String,
    /// Title of the item to create.
    pub title: String,
    /// Date of the item to create.
    pub date: Date,
    /// Planned time of the item to create.
    pub planned: Span,
    /// Plan-phase field values of the item to create.
    pub plan: Vec<Field>,
    /// Shown to the user, e.g. "Last week 31 km of 32 planned, +10%".
    pub reason: String,
    /// Ghost or standing.
    pub mode: Mode,
}

impl Proposal {
    /// Builds a [`Mode::Ghost`] proposal without plan fields. `key` must stay
    /// the same every time the plugin proposes the same thing, see
    /// [`Proposal::key`].
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let day = Date::new(2026, 10, 18).unwrap();
    /// let long_run = Proposal::new(
    ///     "run:2026-W42:long",
    ///     "running/run",
    ///     "Long run",
    ///     day,
    ///     Span::new(8 * 60, 10 * 60),
    ///     "Last week 31 km of 32 planned, +10%",
    /// )
    /// .field("distance", FieldValue::Number(34.0))
    /// .mode(Mode::Standing);
    ///
    /// assert_eq!(long_run.plan.len(), 1);
    /// assert_eq!(long_run.mode, Mode::Standing);
    /// ```
    pub fn new(
        key: impl Into<String>,
        type_id: impl Into<String>,
        title: impl Into<String>,
        date: Date,
        planned: Span,
        reason: impl Into<String>,
    ) -> Self {
        Proposal {
            key: key.into(),
            type_id: type_id.into(),
            title: title.into(),
            date,
            planned,
            plan: Vec::new(),
            reason: reason.into(),
            mode: Mode::Ghost,
        }
    }

    /// Adds a plan-phase field value, e.g. the planned distance. `key` is a
    /// field declared by the item type's manifest entry.
    #[must_use]
    pub fn field(mut self, key: impl Into<String>, value: FieldValue) -> Self {
        self.plan.push(Field::new(key, value));
        self
    }

    /// Sets the mode (the default is [`Mode::Ghost`]).
    #[must_use]
    pub fn mode(mut self, mode: Mode) -> Self {
        self.mode = mode;
        self
    }
}

/// How serious a [`Warning`] is. WIT: `rules.severity`. Ordered from least
/// ([`Severity::Info`]) to most ([`Severity::Conflict`]) serious.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Worth knowing.
    Info,
    /// Probably a problem.
    Warn,
    /// Two things cannot both happen.
    Conflict,
}

/// What a [`Warning`] is about. WIT: `rules.subject`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Subject {
    /// An item of the context, by id.
    Item(String),
    /// A day in the check window or the history range.
    Day(Date),
    /// The plugin itself, e.g. a setting that does not make sense.
    Plugin,
}

/// The field (and row of a rows field) a [`Warning`] points at. WIT:
/// `rules.field-ref`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FieldRef {
    /// The field key, one the plugin declares that applies to the item's type.
    pub key: String,
    /// The zero-based row of a rows field.
    pub row: Option<u32>,
}

impl FieldRef {
    /// A reference to the whole field `key`.
    pub fn new(key: impl Into<String>) -> Self {
        FieldRef {
            key: key.into(),
            row: None,
        }
    }

    /// A reference to row `row` of the rows field `key`.
    pub fn row(key: impl Into<String>, row: u32) -> Self {
        FieldRef {
            key: key.into(),
            row: Some(row),
        }
    }
}

/// A problem a rule found, returned by
/// [`Plugin::check`](crate::Plugin::check). WIT: `rules.warning`.
///
/// ```
/// use diurna_sdk::prelude::*;
///
/// let warning = Warning::item("i1", Severity::Warn, "Weekly distance up 40%")
///     .at(FieldRef::new("distance"));
/// assert_eq!(warning.item_id(), Some("i1"));
/// assert_eq!(warning.field, Some(FieldRef::new("distance")));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Warning {
    /// What the warning is about.
    pub subject: Subject,
    /// The field it points at; only with [`Subject::Item`].
    pub field: Option<FieldRef>,
    /// How serious it is.
    pub severity: Severity,
    /// Shown to the user.
    pub message: String,
}

impl Warning {
    /// A warning about `subject`, not pointing at a field.
    fn about(subject: Subject, severity: Severity, message: impl Into<String>) -> Self {
        Warning {
            subject,
            field: None,
            severity,
            message: message.into(),
        }
    }

    /// Builds a warning about the item with id `item_id`, not pointing at a
    /// field.
    pub fn item(
        item_id: impl Into<String>,
        severity: Severity,
        message: impl Into<String>,
    ) -> Self {
        Self::about(Subject::Item(item_id.into()), severity, message)
    }

    /// Builds a warning about a day.
    pub fn day(day: Date, severity: Severity, message: impl Into<String>) -> Self {
        Self::about(Subject::Day(day), severity, message)
    }

    /// Builds a warning about the plugin itself.
    pub fn plugin(severity: Severity, message: impl Into<String>) -> Self {
        Self::about(Subject::Plugin, severity, message)
    }

    /// Points the warning at a field (and row) of its item.
    #[must_use]
    pub fn at(mut self, field: FieldRef) -> Self {
        self.field = Some(field);
        self
    }

    /// The id of the item the warning is about, if it is about an item.
    pub fn item_id(&self) -> Option<&str> {
        match &self.subject {
            Subject::Item(id) => Some(id),
            _ => None,
        }
    }
}

/// The scale of a [`View`]. WIT: `stats.view-kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewKind {
    /// One day.
    Day,
    /// One week.
    Week,
    /// One month.
    Month,
}

/// The range on screen, passed to
/// [`Plugin::summarize`](crate::Plugin::summarize). WIT: `stats.view`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct View {
    /// Day, week or month.
    pub kind: ViewKind,
    /// First day shown.
    pub start: Date,
    /// Last day shown (inclusive).
    pub end: Date,
}

impl View {
    /// The ISO week containing `day`, Monday to Sunday.
    pub fn week_of(day: Date) -> Self {
        let week = crate::Week::containing(&day);
        View {
            kind: ViewKind::Week,
            start: week.start(),
            end: week.end(),
        }
    }

    /// Whether `day` is on screen: from [`start`](View::start) to
    /// [`end`](View::end), both included.
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let view = View::week_of(Date::new(2026, 10, 21).unwrap());
    /// assert!(view.contains(Date::new(2026, 10, 25).unwrap()));
    /// assert!(!view.contains(Date::new(2026, 10, 26).unwrap()));
    /// ```
    pub fn contains(&self, day: Date) -> bool {
        self.start <= day && day <= self.end
    }

    /// The range in words, to end a stat label or a sentence with: "today",
    /// "on Wed 14 Oct", "this week", "in the week of 12 Oct", "this month" or
    /// "in Sep 2026".
    /// `today` tells the current range from another one.
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let today = Date::new(2026, 10, 21).unwrap();
    /// assert_eq!(View::week_of(today).phrase(today), "this week");
    /// let last = View::week_of(Date::new(2026, 10, 14).unwrap());
    /// assert_eq!(last.phrase(today), "in the week of 12 Oct");
    /// let day = View { kind: ViewKind::Day, start: today, end: today };
    /// assert_eq!(day.phrase(today), "today");
    /// // A month view names its own month, whatever days the grid shows.
    /// let sep = View {
    ///     kind: ViewKind::Month,
    ///     start: Date::new(2026, 9, 1).unwrap(),
    ///     end: Date::new(2026, 9, 30).unwrap(),
    /// };
    /// assert_eq!(sep.phrase(today), "in Sep 2026");
    /// ```
    pub fn phrase(&self, today: Date) -> String {
        const MONTHS: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
        let month = |d: Date| MONTHS[usize::from(d.month().clamp(1, 12)) - 1];
        let current = self.contains(today);
        match self.kind {
            ViewKind::Day if current => "today".to_owned(),
            ViewKind::Day => {
                let weekday = DAYS[usize::from(self.start.weekday().number_from_monday() - 1) % 7];
                format!("on {weekday} {} {}", self.start.day(), month(self.start))
            }
            ViewKind::Week if current => "this week".to_owned(),
            ViewKind::Week => format!("in the week of {} {}", self.start.day(), month(self.start)),
            ViewKind::Month if current => "this month".to_owned(),
            ViewKind::Month => format!("in {} {}", month(self.start), self.start.year()),
        }
    }
}

/// One line of a plugin's summary, e.g. `("This week", "31 of 32 km")`.
/// Returned by [`Plugin::summarize`](crate::Plugin::summarize).
/// WIT: `stats.stat`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stat {
    /// What the number is.
    pub label: String,
    /// The number, already formatted.
    pub value: String,
}

impl Stat {
    /// Builds a stat line from a label and an already formatted value.
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Self {
        Stat {
            label: label.into(),
            value: value.into(),
        }
    }
}
