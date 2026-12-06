//! Serde types that cross the Tauri boundary.
//!
//! Output DTOs (`*Dto` without an input role) are built from the store's types
//! with [`From`]. Input DTOs ([`NewItemDto`], [`ItemEditDto`],
//! [`QuickReadingDto`]) are converted into the store's input types, with
//! [`TryFrom`] where a string has to be parsed.
//!
//! Conventions: fields are `snake_case`; dates are `"YYYY-MM-DD"` strings;
//! times are integer minutes from local midnight of the item's date
//! (`start_min`, or the `start`/`end` of a [`Span`]); instants are epoch
//! milliseconds. Inputs carry dates, edit scopes (`"this"`, `"future"`,
//! `"all"`) and repeat rules (`"daily"`, `"weekdays"`, `"weekly"`) as strings,
//! so a bad one is reported as an `invalid` [`ApiError`]
//! rather than a decoding failure. Input DTOs refuse unknown fields, so a
//! misspelt field is a decoding failure instead of being dropped silently
//! (the IPC contract test relies on this). Outputs use the typed forms, which
//! serialise to the same strings.

use diurna_core::quick::QuickParse;
use diurna_core::{Date, Minutes, Occurrence, Rule, Span};
use diurna_store::{
    CoveringLink, ItemEdit, ItemHit, ItemHitKind, ItemOccurrence, NewItem, RunningTimer, SearchHit,
    SearchPage, Snippet, StoppedTimer, StoredItem, TaskFields, TextRange, Todo, TodoGroups,
    TodoHit, TodoLink, TodoNode, UndoneStep,
};
use serde::{Deserialize, Serialize};

use super::error::ApiError;
use super::parse;

mod fill;
mod plugins;

pub use fill::*;
pub use plugins::*;

/// Where the data lives (`data_info`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataInfoDto {
    /// The database file.
    pub db_path: String,
    /// A path for a backup made now that does not exist yet, in the `backups` folder next to the database.
    pub default_backup_path: String,
}

/// One item on one day (see `diurna_store::ItemOccurrence`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OccurrenceDto {
    /// Item id (the series id for a recurring occurrence).
    pub item_id: String,
    /// The date the occurrence starts on.
    pub date: Date,
    /// Display title.
    pub title: String,
    /// Item type id, such as `core/event`.
    pub type_id: String,
    /// Planned span in minutes from midnight of `date`; may end after 1440.
    pub planned: Span,
    /// Whether it is an occurrence of a recurring series.
    pub recurring: bool,
    /// What actually happened, if logged.
    pub actual: Option<Span>,
    /// For a one-off that replaced a series' occurrence ("Changed from its
    /// repeating series"): the series and the day it replaced.
    pub detached_from: Option<OccurrenceRefDto>,
}

impl From<ItemOccurrence> for OccurrenceDto {
    fn from(o: ItemOccurrence) -> Self {
        OccurrenceDto {
            item_id: o.item_id,
            date: o.date,
            title: o.title,
            type_id: o.type_id,
            planned: o.planned,
            recurring: o.recurring,
            actual: o.actual,
            detached_from: o.detached_from.map(Into::into),
        }
    }
}

/// A running timer on an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunningDto {
    /// The occurrence date the timer belongs to.
    pub date: Date,
    /// Start instant, epoch milliseconds.
    pub since_ms: i64,
}

impl From<RunningTimer> for RunningDto {
    fn from(r: RunningTimer) -> Self {
        RunningDto {
            date: r.date,
            since_ms: r.since_ms,
        }
    }
}

/// A stored item or series.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemDto {
    /// Unique id.
    pub id: String,
    /// Item type id.
    pub type_id: String,
    /// Display title.
    pub title: String,
    /// The item's date, or the first day of a series.
    pub date: Date,
    /// Planned start, minutes from midnight.
    pub start_min: Minutes,
    /// Planned duration in minutes.
    pub dur_min: Minutes,
    /// Repeat rule (`daily`, `weekdays`, `weekly`) for a series.
    pub recur: Option<Rule>,
    /// Last day of a series (inclusive).
    pub until: Option<Date>,
    /// `null` for user-created items, the proposal key otherwise.
    pub source: Option<String>,
    /// The live timer, if one runs on this item.
    pub running: Option<RunningDto>,
    /// For a one-off that replaced a series' occurrence: the series and the
    /// day it replaced.
    pub detached_from: Option<OccurrenceRefDto>,
}

impl From<StoredItem> for ItemDto {
    fn from(i: StoredItem) -> Self {
        ItemDto {
            id: i.id,
            type_id: i.type_id,
            title: i.title,
            date: i.date,
            start_min: i.start_min,
            dur_min: i.dur_min,
            recur: i.recur,
            until: i.until,
            source: i.source,
            running: i.running.map(RunningDto::from),
            detached_from: i.detached_from.map(Into::into),
        }
    }
}

/// A new item to create. A series when `recur` is set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewItemDto {
    /// Item type id, such as `core/event`.
    pub type_id: String,
    /// Display title.
    pub title: String,
    /// The item's date, or the first day of a series (`YYYY-MM-DD`).
    pub date: String,
    /// Planned start, minutes from midnight.
    pub start_min: Minutes,
    /// Planned duration in minutes.
    pub dur_min: Minutes,
    /// Repeat rule (`daily`, `weekdays`, `weekly`), for a series.
    #[serde(default)]
    pub recur: Option<String>,
    /// Last day of the series (`YYYY-MM-DD`, inclusive).
    #[serde(default)]
    pub until: Option<String>,
}

/// Field changes for an existing item; omitted or `null` fields stay as they are.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemEditDto {
    /// New title.
    #[serde(default)]
    pub title: Option<String>,
    /// New planned start, minutes from midnight.
    #[serde(default)]
    pub start_min: Option<Minutes>,
    /// New planned duration in minutes.
    #[serde(default)]
    pub dur_min: Option<Minutes>,
}

impl From<ItemEditDto> for ItemEdit {
    fn from(e: ItemEditDto) -> Self {
        ItemEdit {
            title: e.title,
            start_min: e.start_min,
            dur_min: e.dur_min,
        }
    }
}

impl TryFrom<NewItemDto> for NewItem {
    type Error = ApiError;

    /// Parses `date`, `until` and `recur`; a bad one is an `invalid` error.
    fn try_from(item: NewItemDto) -> Result<Self, ApiError> {
        Ok(NewItem {
            type_id: item.type_id,
            title: item.title,
            date: parse::date(&item.date)?,
            start_min: item.start_min,
            dur_min: item.dur_min,
            recur: parse::opt_rule(item.recur.as_deref())?,
            until: parse::opt_date(item.until.as_deref())?,
            source: None,
        })
    }
}

/// A day of a series, as returned by restore.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OccurrenceRefDto {
    /// The series id.
    pub series_id: String,
    /// The day.
    pub date: Date,
}

impl From<Occurrence> for OccurrenceRefDto {
    fn from(o: Occurrence) -> Self {
        OccurrenceRefDto {
            series_id: o.series_id,
            date: o.date,
        }
    }
}

/// What [`set_item_type`](super::set_item_type) did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypeChangedDto {
    /// The item that now has the new type: the item itself, or the new
    /// detached copy or split-off series (see `edit_occurrence`).
    pub item_id: String,
    /// The date of the converted occurrence now: where the UI should look for
    /// it. The date it was asked for, unless the item was filed or unfiled
    /// ([`filed_date`](Self::filed_date)).
    pub date: Date,
    /// How many open todos went back to the pool because the item stopped
    /// being a task block. Counts the todos linked directly to the block, not
    /// their subtasks.
    pub unlinked_todos: u32,
    /// The date the item was moved to when it was filed into or out of the
    /// night frame (D52), else `null`. Equals `date` then. A hint for the
    /// toast ("Filed under Mon 12"); the UI finds the item by `item_id` and
    /// `date`.
    pub filed_date: Option<Date>,
    /// The undo step this change recorded, for an Undo button that reverts
    /// exactly it (`undo_step`); `null` if it recorded none (it had nothing to
    /// change). Read under the store lock, so never another change's step.
    pub undo_step: Option<i64>,
}

/// What the `edit_occurrence` command did ([`edit_occurrence`](super::edit_occurrence), D98).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OccurrenceEditedDto {
    /// The id of the item that received the edit: a new id for `this` and
    /// `future` on a series (see `edit_occurrence`).
    pub item_id: String,
    /// The undo step this change recorded, for an Undo button that reverts
    /// exactly it (`undo_step`); `null` if it recorded none (the edit changed
    /// nothing). Read under the store lock, so never another change's step.
    pub undo_step: Option<i64>,
}

/// What the `delete_item` command did ([`delete_item`](super::delete_item), D98).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemDeletedDto {
    /// The undo step this change recorded, for an Undo button that reverts
    /// exactly it (`undo_step`); `null` if it recorded none. Read under the
    /// store lock, so never another change's step.
    pub undo_step: Option<i64>,
}

/// What [`copy_days`](super::copy_days) did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopiedDto {
    /// How many new items the copy made; 0 if there was nothing to copy.
    pub copied: u32,
    /// The undo step the copy recorded (one for all the items), for an Undo
    /// button that reverts exactly it (`undo_step`); `null` if it copied
    /// nothing. Read under the store lock, so never another change's step.
    pub undo_step: Option<i64>,
}

/// An actual that a timer produced when it stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoppedTimerDto {
    /// The occurrence date the actual was logged on.
    pub date: Date,
    /// The logged actual.
    pub actual: Span,
}

impl From<StoppedTimer> for StoppedTimerDto {
    fn from(s: StoppedTimer) -> Self {
        StoppedTimerDto {
            date: s.date,
            actual: s.actual,
        }
    }
}

/// Where a todo is linked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TodoLinkDto {
    /// The linked item id.
    pub item_id: String,
    /// The occurrence date.
    pub date: Date,
}

impl From<TodoLink> for TodoLinkDto {
    fn from(l: TodoLink) -> Self {
        TodoLinkDto {
            item_id: l.item_id,
            date: l.date,
        }
    }
}

/// A todo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TodoDto {
    /// Unique id.
    pub id: String,
    /// The text.
    pub text: String,
    /// Whether it is done.
    pub done: bool,
    /// The occurrence it is linked to, if any.
    pub link: Option<TodoLinkDto>,
    /// The todo it is a part of, or `null` for a root.
    pub parent_id: Option<String>,
    /// When it is due, if at all.
    pub due: Option<Date>,
    /// Its own priority (`"low"`, `"normal"` or `"high"`); `null` inherits.
    pub priority: Option<String>,
    /// The estimate in minutes, if given.
    pub estimate_min: Option<u32>,
    /// When it was completed, in epoch milliseconds; `null` while open (and
    /// for todos completed before the task fields existed).
    pub done_at: Option<i64>,
}

impl From<Todo> for TodoDto {
    fn from(t: Todo) -> Self {
        TodoDto {
            id: t.id,
            text: t.text,
            done: t.done,
            link: t.link.map(TodoLinkDto::from),
            parent_id: t.parent_id,
            due: t.due,
            priority: t.priority.map(|p| p.to_string()),
            estimate_min: t.estimate_min,
            done_at: t.done_at,
        }
    }
}

/// The editable fields of a todo, as `add_task` and `update_task` receive
/// them. The date and the priority arrive as strings so that a bad one is an
/// `invalid` error (see the module overview).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskFieldsDto {
    /// The text; must not be blank.
    pub text: String,
    /// When it is due (`YYYY-MM-DD`), or `null`.
    pub due: Option<String>,
    /// `"low"`, `"normal"` or `"high"`; `null` inherits.
    pub priority: Option<String>,
    /// The estimate in minutes, 1 to 1440, or `null`.
    pub estimate_min: Option<u32>,
}

impl TryFrom<TaskFieldsDto> for TaskFields {
    type Error = ApiError;

    /// Parses `due` and `priority`; a bad one is an `invalid` error.
    fn try_from(f: TaskFieldsDto) -> Result<Self, ApiError> {
        Ok(TaskFields {
            text: f.text,
            due: parse::opt_date(f.due.as_deref())?,
            priority: parse::opt_priority(f.priority.as_deref())?,
            estimate_min: f.estimate_min,
        })
    }
}

impl From<TaskFields> for TaskFieldsDto {
    fn from(f: TaskFields) -> Self {
        TaskFieldsDto {
            text: f.text,
            due: f.due.map(|d| d.to_string()),
            priority: f.priority.map(|p| p.to_string()),
            estimate_min: f.estimate_min,
        }
    }
}

/// A todo created from a typed line (`add_task_line`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddedTaskDto {
    /// The new todo's id.
    pub id: String,
    /// Words of the line that could not be used and stayed in the text, in
    /// plain words; empty for a clean line.
    pub warnings: Vec<String>,
    /// The undo step this change recorded, for an Undo button that reverts
    /// exactly it (`undo_step`); `null` if it recorded none (it had nothing to
    /// change). Read under the store lock, so never another change's step.
    pub undo_step: Option<i64>,
}

/// Several items and todos created at once (`add_planned`), as one undo step.
/// Not an IPC command: the command line's `--lines` is its only caller (D121).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddedManyDto {
    /// The new ids, items and todos together, in the order the lines were
    /// given.
    pub ids: Vec<String>,
    /// The one undo step they recorded, for `undo_step`; `null` if nothing was
    /// added. Read under the store lock, so never another change's step.
    pub undo_step: Option<i64>,
}

/// The occurrence a new task is linked to, as `add_task` receives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskLinkDto {
    /// The item id.
    pub item_id: String,
    /// The occurrence date (`YYYY-MM-DD`).
    pub date: String,
}

/// The link that places a todo (its own or a covering ancestor's), with the
/// block's title, start and end.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoveringLinkDto {
    /// The linked item id.
    pub item_id: String,
    /// The occurrence date.
    pub date: Date,
    /// Title of the linked block.
    pub block_title: String,
    /// Planned start of the linked block, minutes from midnight.
    pub block_start_min: Minutes,
    /// Planned end of the linked block, minutes from midnight of `date` (past
    /// 1440 if it runs over midnight). The link stops covering the todo once
    /// this moment has passed.
    pub block_end_min: Minutes,
}

impl From<CoveringLink> for CoveringLinkDto {
    fn from(l: CoveringLink) -> Self {
        CoveringLinkDto {
            item_id: l.link.item_id,
            date: l.link.date,
            block_title: l.block_title,
            block_start_min: l.block_start_min,
            block_end_min: l.block_end_min,
        }
    }
}

/// A todo with its subtree and the values that depend on the tree around it
/// (see `diurna_store::TodoNode`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TodoNodeDto {
    /// The todo itself.
    pub todo: TodoDto,
    /// Its children in creation order, done ones included.
    pub children: Vec<TodoNodeDto>,
    /// The earliest of its own due date and its ancestors'.
    pub effective_due: Option<Date>,
    /// Its own priority, else the nearest ancestor's, else `"normal"`.
    pub effective_priority: String,
    /// The sum of the estimates of the open leaves below it, if any has one.
    pub parts_min: Option<u32>,
    /// How many open leaves below it have no estimate.
    pub unestimated_parts: u32,
    /// The link that places it: its own, or the closest linked ancestor's.
    pub covered_by: Option<CoveringLinkDto>,
}

impl From<TodoNode> for TodoNodeDto {
    fn from(n: TodoNode) -> Self {
        TodoNodeDto {
            todo: n.todo.into(),
            children: n.children.into_iter().map(Into::into).collect(),
            effective_due: n.effective_due,
            effective_priority: n.effective_priority.to_string(),
            parts_min: n.parts_min,
            unestimated_parts: n.unestimated_parts,
            covered_by: n.covered_by.map(Into::into),
        }
    }
}

/// The sidebar's todo lists: one tree per root todo, placed as the store
/// describes (a child covered by its parent's link is not "inbox").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TodoGroupsDto {
    /// Number of open todos.
    pub open_count: usize,
    /// Number of todos in done root trees (what Clear removes).
    pub done_count: usize,
    /// Root trees with an open leaf linked to a block before today.
    pub carried_trees: Vec<TodoNodeDto>,
    /// Root trees with a leaf still to place (and nothing carried over), in
    /// fill order.
    pub inbox_trees: Vec<TodoNodeDto>,
    /// Root trees whose open leaves are all linked to a block today or later,
    /// by the earliest open leaf's day and block start.
    pub scheduled_trees: Vec<TodoNodeDto>,
    /// The five done root trees finished most recently (latest `done_at` in
    /// the tree), in creation order.
    pub done_recent_trees: Vec<TodoNodeDto>,
}

impl From<TodoGroups> for TodoGroupsDto {
    fn from(g: TodoGroups) -> Self {
        TodoGroupsDto {
            open_count: g.open_count,
            done_count: g.done_count,
            carried_trees: g.carried_trees.into_iter().map(Into::into).collect(),
            inbox_trees: g.inbox_trees.into_iter().map(Into::into).collect(),
            scheduled_trees: g.scheduled_trees.into_iter().map(Into::into).collect(),
            done_recent_trees: g.done_recent_trees.into_iter().map(Into::into).collect(),
        }
    }
}

/// The todo preferences (`todo_settings`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TodoSettingsDto {
    /// "Split todos longer than", in minutes; `null` when it is off.
    pub split_threshold_min: Option<u32>,
}

/// A half-open character range inside a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextRangeDto {
    /// First matched character.
    pub start: usize,
    /// One past the last matched character.
    pub end: usize,
}

impl From<TextRange> for TextRangeDto {
    fn from(r: TextRange) -> Self {
        TextRangeDto {
            start: r.start,
            end: r.end,
        }
    }
}

/// A note excerpt around a match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnippetDto {
    /// The text to show.
    pub text: String,
    /// The match inside `text`.
    pub highlight: TextRangeDto,
}

impl From<Snippet> for SnippetDto {
    fn from(s: Snippet) -> Self {
        SnippetDto {
            text: s.text,
            highlight: s.highlight.into(),
        }
    }
}

/// What an item hit points at; serialised with a `type` tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ItemHitKindDto {
    /// A one-off item on its own date.
    OneOff,
    /// A recurring series shown at its next or last occurrence.
    Series {
        /// The series' rule.
        rule: Rule,
        /// `true` for the next occurrence, `false` for the last one.
        upcoming: bool,
    },
    /// A day note of a series.
    DayNote,
}

impl From<ItemHitKind> for ItemHitKindDto {
    fn from(k: ItemHitKind) -> Self {
        match k {
            ItemHitKind::OneOff => ItemHitKindDto::OneOff,
            ItemHitKind::Series { rule, upcoming } => ItemHitKindDto::Series { rule, upcoming },
            ItemHitKind::DayNote => ItemHitKindDto::DayNote,
        }
    }
}

/// A search hit on an item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemHitDto {
    /// Item id (series id for a series).
    pub item_id: String,
    /// Item type id.
    pub type_id: String,
    /// Title.
    pub title: String,
    /// The occurrence the hit opens.
    pub date: Date,
    /// Planned start, minutes from midnight.
    pub start_min: Minutes,
    /// Planned duration in minutes.
    pub dur_min: Minutes,
    /// What kind of occurrence this is.
    pub kind: ItemHitKindDto,
    /// Where the query occurs in the title.
    pub title_match: Option<TextRangeDto>,
    /// The matching note excerpt.
    pub note: Option<SnippetDto>,
    /// Whether the occurrence the hit opens has an actual.
    pub has_actual: bool,
}

impl From<ItemHit> for ItemHitDto {
    fn from(h: ItemHit) -> Self {
        ItemHitDto {
            item_id: h.item_id,
            type_id: h.type_id,
            title: h.title,
            date: h.date,
            start_min: h.start_min,
            dur_min: h.dur_min,
            kind: h.kind.into(),
            title_match: h.title_match.map(Into::into),
            note: h.note.map(Into::into),
            has_actual: h.has_actual,
        }
    }
}

/// A search hit on a todo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TodoHitDto {
    /// The todo.
    pub todo: TodoDto,
    /// Where the query occurs in the todo text.
    pub text_match: TextRangeDto,
    /// Title of the linked block, if linked.
    pub block_title: Option<String>,
    /// Planned start of the linked block, if linked.
    pub block_start_min: Option<Minutes>,
    /// The texts of the todo's ancestors, root first; empty for a root.
    pub path: Vec<String>,
    /// The nearest link, the todo's own or a covering ancestor's.
    pub covered_by: Option<CoveringLinkDto>,
}

impl From<TodoHit> for TodoHitDto {
    fn from(h: TodoHit) -> Self {
        TodoHitDto {
            todo: h.todo.into(),
            text_match: h.text_match.into(),
            block_title: h.block_title,
            block_start_min: h.block_start_min,
            path: h.path,
            covered_by: h.covered_by.map(Into::into),
        }
    }
}

/// One search result; serialised with a `type` tag of `item` or `todo`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SearchHitDto {
    /// A match in an item's title or notes.
    Item(ItemHitDto),
    /// A match in a todo's text.
    Todo(TodoHitDto),
}

impl From<SearchHit> for SearchHitDto {
    fn from(h: SearchHit) -> Self {
        match h {
            SearchHit::Item(i) => SearchHitDto::Item(i.into()),
            SearchHit::Todo(t) => SearchHitDto::Todo(t.into()),
        }
    }
}

/// The hits of a capped search (D128) and how many there are in all.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchPageDto {
    /// The first hits, in the order of a full search.
    pub hits: Vec<SearchHitDto>,
    /// How many hits the query has in all; more than `hits.len()` when some
    /// were left out.
    pub total: usize,
}

impl From<SearchPage> for SearchPageDto {
    fn from(p: SearchPage) -> Self {
        SearchPageDto {
            hits: p.hits.into_iter().map(Into::into).collect(),
            total: p.total,
        }
    }
}

/// The payload of the `data:changed` event (D106): another process (the
/// command line) committed to the database. The UI reloads what it shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataChangedDto {
    /// The id of the newest undo step at the time of the change, `null` if
    /// the history is empty. The UI compares it with the step an undo reverts,
    /// to say that the undone change came from outside.
    pub newest_step: Option<i64>,
}

/// What an undo reverted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UndoneDto {
    /// The step id.
    pub id: i64,
    /// A short description such as `Edit item`.
    pub label: String,
}

impl From<UndoneStep> for UndoneDto {
    fn from(u: UndoneStep) -> Self {
        UndoneDto {
            id: u.id,
            label: u.label,
        }
    }
}

/// One reading of a quick-add line. Pass the chosen one back to `quick_add`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuickReadingDto {
    /// Item type id.
    pub type_id: String,
    /// Title.
    pub title: String,
    /// The date (`YYYY-MM-DD`).
    pub date: String,
    /// Start, minutes from midnight.
    pub start_min: Minutes,
    /// Duration in minutes.
    pub dur_min: Minutes,
    /// Repeat rule (`daily`, `weekdays`, `weekly`), if the line named one.
    #[serde(default)]
    pub recur: Option<String>,
    /// The last day of the series (`YYYY-MM-DD`), if the line gave one
    /// (`until fri`); only with `recur`.
    #[serde(default)]
    pub until: Option<String>,
    /// Name of the overhead preset the line selected, if any.
    #[serde(default)]
    pub preset: Option<String>,
    /// The plugin whose parser made this reading; `null` for the core's.
    #[serde(default)]
    pub plugin: Option<String>,
    /// The plan fields of the item to create, of `plugin`; empty for the core's.
    #[serde(default)]
    pub plan: Vec<diurna_sdk::Field>,
    /// The plugin's one-line description of the reading; `null` for the core's.
    #[serde(default)]
    pub summary: Option<String>,
    /// Whether the block to create is open for todos (`+todos`); only a
    /// `core/block` reading may set it.
    #[serde(default)]
    pub open: bool,
    /// Parts of the line that were understood but not used (`+todos` on
    /// something that is not a block); empty for a clean line.
    #[serde(default)]
    pub warnings: Vec<String>,
    /// Set by `/todo`: the todo the line reads as, from the task-line parser.
    /// Then `type_id` is empty, `title` is the task line as typed after the
    /// command (what `quick_add` hands to `add_task_line`), and the other
    /// fields are unused.
    #[serde(default)]
    pub todo: Option<TaskFieldsDto>,
}

/// What a slash command makes, see [`SlashCommandDto`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlashKind {
    /// An item of an item type.
    Type,
    /// A todo in the inbox (`/todo`).
    Todo,
}

/// One slash command of the quick-add line (`slash_commands`), for the
/// command list and the type picker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlashCommandDto {
    /// The primary name, lower case, without the slash.
    pub name: String,
    /// Other names that run the command: aliases and the plugin's parse
    /// keywords.
    pub aliases: Vec<String>,
    /// What the command makes.
    pub kind: SlashKind,
    /// The full item type id, for a `type` command.
    pub type_id: Option<String>,
    /// The id of the plugin that provides the type; `null` for the built-in
    /// commands (`/event`, `/block`, `/todo`).
    pub plugin: Option<String>,
    /// The type's label, such as `Sleep`; `Todo` for `/todo`.
    pub label: String,
    /// A short description for the command list.
    pub description: String,
    /// The manifest colour of the type, if it has one.
    pub color: Option<String>,
}

impl From<QuickParse> for QuickReadingDto {
    fn from(q: QuickParse) -> Self {
        QuickReadingDto {
            type_id: q.type_id,
            title: q.title,
            date: q.date.to_string(),
            start_min: q.start,
            dur_min: q.dur,
            recur: q.recur.map(|r| r.to_string()),
            until: q.until.map(|u| u.to_string()),
            preset: q.preset,
            open: q.open,
            warnings: q.warnings,
            ..QuickReadingDto::default()
        }
    }
}

impl TryFrom<QuickReadingDto> for NewItem {
    type Error = ApiError;

    /// Parses `date`, `until` and `recur`; a bad one is an `invalid` error.
    fn try_from(reading: QuickReadingDto) -> Result<Self, ApiError> {
        Ok(NewItem {
            type_id: reading.type_id,
            title: reading.title,
            date: parse::date(&reading.date)?,
            start_min: reading.start_min,
            dur_min: reading.dur_min,
            recur: parse::opt_rule(reading.recur.as_deref())?,
            until: parse::opt_date(reading.until.as_deref())?,
            source: None,
        })
    }
}
