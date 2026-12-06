//! Todos, their links to occurrences, their tree structure and the sidebar
//! groups.
//!
//! A todo is either in the inbox or linked to one occurrence (an item id and a
//! `YYYY-MM-DD` date), may carry a due date, priority and estimate, and may be
//! a part of another todo ([`add_task`], [`update_task`], [`set_todo_parent`]).
//! Functions return [`TodoDto`]s; [`todo_groups`] is the
//! one that needs the [`Clock`], because "carried" and "scheduled" are
//! relative to the current time. The todo preferences ([`todo_settings`],
//! [`set_todo_split_threshold`]) are app settings, not calendar edits. See
//! the [module overview](super) for the error contract; a todo that does not
//! exist is `not_found`.
//!
//! # Examples
//!
//! ```
//! use diurna_api::{self as api, SystemClock};
//! use diurna_store::Store;
//!
//! # fn main() -> Result<(), diurna_api::ApiError> {
//! let mut store = Store::open_in_memory().expect("in-memory store");
//! let id = api::add_todo(&mut store, "  Buy milk ")?;
//! assert!(api::toggle_todo(&mut store, &SystemClock, &id)?); // now done
//!
//! let todos = api::list_todos(&store)?;
//! assert_eq!(todos[0].text, "Buy milk"); // trimmed
//! assert!(todos[0].done && todos[0].link.is_none());
//! # Ok(())
//! # }
//! ```

use diurna_core::tasks::{parse_task_line, TaskFields};
use diurna_store::{NewTask, Store};

use super::clock::Clock;
use super::dto::{
    AddedTaskDto, TaskFieldsDto, TaskLinkDto, TodoDto, TodoGroupsDto, TodoSettingsDto,
};
use super::error::ApiError;
use super::parse::date;

/// A [`NewTask`] from its fields and the wire form of its parent and link.
///
/// # Errors
///
/// `invalid` if the link's date is malformed.
pub(crate) fn new_task(
    fields: TaskFields,
    parent_id: Option<&str>,
    link: Option<TaskLinkDto>,
) -> Result<NewTask, ApiError> {
    Ok(NewTask {
        fields,
        parent_id: parent_id.map(str::to_string),
        link: link
            .map(|l| Ok::<_, ApiError>((l.item_id, date(&l.date)?)))
            .transpose()?,
    })
}

/// Adds an inbox todo and returns its id.
///
/// # Errors
///
/// `invalid` if the text is blank.
pub fn add_todo(store: &mut Store, text: &str) -> Result<String, ApiError> {
    Ok(store.add_todo(text)?)
}

/// Adds a todo linked to an occurrence and returns its id.
///
/// # Errors
///
/// `invalid` for blank text or a malformed date; `not_found` if there is no
/// such item; `not_an_occurrence` if the item does not occur on that day.
pub fn add_todo_to_block(
    store: &mut Store,
    text: &str,
    item_id: &str,
    date_str: &str,
) -> Result<String, ApiError> {
    Ok(store.add_todo_to_block(text, item_id, date(date_str)?)?)
}

/// Adds a todo with a due date, priority and estimate, optionally as a part
/// of another todo and linked to an occurrence, and returns its id. Adding an
/// open todo under a done parent reopens the done ancestors, in the same undo
/// step.
///
/// # Errors
///
/// `invalid` for blank text, a malformed date, an unknown priority, an
/// estimate outside 1 to 1440 or a parent already 32 levels deep;
/// `not_found` if the parent or the item does not exist;
/// `not_an_occurrence` if the item does not occur on the link's day.
pub fn add_task(
    store: &mut Store,
    fields: TaskFieldsDto,
    parent_id: Option<&str>,
    link: Option<TaskLinkDto>,
) -> Result<String, ApiError> {
    let task = new_task(fields.try_into()?, parent_id, link)?;
    Ok(store.add_task(&task)?)
}

/// Adds a todo from a typed line such as `Write report due fri !high 1h30`,
/// read against the clock's today (see
/// [`parse_task_line`]), optionally as a part of another todo and linked to
/// an occurrence. Words the line cannot use stay in the text and come back as
/// warnings. One undo step, like [`add_task`].
///
/// # Errors
///
/// `invalid` if nothing is left of the text once the fields are taken out, or
/// the link's date is malformed; `not_found` if the parent or the item does
/// not exist; `not_an_occurrence` if the item does not occur on the link's
/// day; `internal` if the clock's today is out of range.
pub fn add_task_line(
    store: &mut Store,
    clock: &dyn Clock,
    text: &str,
    parent_id: Option<&str>,
    link: Option<TaskLinkDto>,
) -> Result<AddedTaskDto, ApiError> {
    super::tools::recording(store, |store| {
        let line = parse_task_line(text, clock.today()?);
        let task = new_task(line.fields, parent_id, link)?;
        Ok(AddedTaskDto {
            id: store.add_task(&task)?,
            warnings: line.warnings,
            undo_step: None,
        })
    })
}

/// Replaces a todo's text, due date, priority and estimate. Fields that are
/// `null` are cleared.
///
/// # Errors
///
/// `invalid` for blank text, a malformed date, an unknown priority or an
/// estimate outside 1 to 1440; `not_found` if there is no such todo.
pub fn update_task(store: &mut Store, id: &str, fields: TaskFieldsDto) -> Result<(), ApiError> {
    Ok(store.update_task(id, &fields.try_into()?)?)
}

/// Makes a todo a part of another todo (`Some`), or a root again (`None`),
/// moving its subtree with it.
///
/// # Errors
///
/// `invalid` if the move would make a cycle or nest deeper than 32 levels;
/// `not_found` if the todo or the parent does not exist.
pub fn set_todo_parent(
    store: &mut Store,
    id: &str,
    parent_id: Option<&str>,
) -> Result<(), ApiError> {
    Ok(store.set_todo_parent(id, parent_id)?)
}

/// All todos in creation order.
///
/// # Errors
///
/// `internal` if a stored row is corrupt.
pub fn list_todos(store: &Store) -> Result<Vec<TodoDto>, ApiError> {
    Ok(store.list_todos()?.into_iter().map(Into::into).collect())
}

/// Changes a todo's text.
///
/// # Errors
///
/// `invalid` if the text is blank; `not_found` if there is no such todo.
pub fn set_todo_text(store: &mut Store, id: &str, text: &str) -> Result<(), ApiError> {
    Ok(store.set_todo_text(id, text)?)
}

/// Marks a todo done or open; completing records the clock's time as when it
/// was done.
///
/// # Errors
///
/// `not_found` if there is no such todo.
pub fn set_todo_done(
    store: &mut Store,
    clock: &dyn Clock,
    id: &str,
    done: bool,
) -> Result<(), ApiError> {
    Ok(store.set_todo_done(id, done, clock.now_ms())?)
}

/// Flips a todo's done flag and returns the new value; completing records the
/// clock's time as when it was done.
///
/// # Errors
///
/// `not_found` if there is no such todo.
pub fn toggle_todo(store: &mut Store, clock: &dyn Clock, id: &str) -> Result<bool, ApiError> {
    Ok(store.toggle_todo(id, clock.now_ms())?)
}

/// Deletes a todo.
///
/// # Errors
///
/// `not_found` if there is no such todo.
pub fn delete_todo(store: &mut Store, id: &str) -> Result<(), ApiError> {
    Ok(store.delete_todo(id)?)
}

/// Deletes every done todo and returns how many were removed.
///
/// # Errors
///
/// `internal` on a database failure.
pub fn clear_done_todos(store: &mut Store) -> Result<usize, ApiError> {
    Ok(store.clear_done_todos()?)
}

/// Links a todo to an occurrence.
///
/// # Errors
///
/// `invalid` for a malformed date or a todo with open parts (link those
/// instead); `not_found` if there is no such todo or item;
/// `not_an_occurrence` if the item does not occur on that day.
pub fn link_todo(
    store: &mut Store,
    id: &str,
    item_id: &str,
    date_str: &str,
) -> Result<(), ApiError> {
    Ok(store.link_todo(id, item_id, date(date_str)?)?)
}

/// Detaches a todo from its block.
///
/// # Errors
///
/// `not_found` if there is no such todo.
pub fn unlink_todo(store: &mut Store, id: &str) -> Result<(), ApiError> {
    Ok(store.unlink_todo(id)?)
}

/// The todos linked to one occurrence.
///
/// # Errors
///
/// `invalid` for a malformed date.
pub fn todos_for_occurrence(
    store: &Store,
    item_id: &str,
    date_str: &str,
) -> Result<Vec<TodoDto>, ApiError> {
    Ok(store
        .todos_for_occurrence(item_id, date(date_str)?)?
        .into_iter()
        .map(Into::into)
        .collect())
}

/// The sidebar lists (carried, inbox, scheduled, done) as of the clock's today
/// and current time, as one tree per root todo. A block that ended earlier
/// today counts as past, so its todos are carried over.
///
/// # Errors
///
/// `internal` if the clock's today is out of range or a stored row is corrupt.
pub fn todo_groups(store: &Store, clock: &dyn Clock) -> Result<TodoGroupsDto, ApiError> {
    let (today, now) = clock.today_and_now_min()?;
    Ok(store.todo_groups(today, now)?.into())
}

/// The todo preferences: the "Split todos longer than" threshold, 90 minutes
/// until one is chosen, and `None` when it is off. A stored value that is not
/// `off` or a number in range counts as unset (the store's rules).
///
/// # Errors
///
/// `internal` on a database failure.
pub fn todo_settings(store: &Store) -> Result<TodoSettingsDto, ApiError> {
    Ok(TodoSettingsDto {
        split_threshold_min: store.todo_split_threshold()?,
    })
}

/// Saves the "Split todos longer than" threshold in minutes, or `None` for
/// off. Not an undo step: a preference is not a calendar edit.
///
/// # Errors
///
/// `invalid` unless `minutes` is 15 to 480 (or `None`); `internal` on a
/// database failure.
pub fn set_todo_split_threshold(store: &mut Store, minutes: Option<u32>) -> Result<(), ApiError> {
    Ok(store.set_todo_split_threshold(minutes)?)
}
