//! Todos: free-standing tasks that can be linked to one occurrence of a block.
//!
//! # The todo model
//!
//! A [`Todo`] has trimmed, non-empty text, a done flag and an optional
//! [`TodoLink`]. Without a link it sits in the *inbox*; with one it belongs to
//! a day of an item (`block_id` and `block_date`; the schema keeps the two
//! set or null together). Linking checks that the item really occurs on that
//! day, so a link can only point at an occurrence that exists when it is made.
//! Later changes keep links honest: skipping an occurrence or deleting its
//! item unlinks the todo (the prototype's "orphan sweep"; the latter is the
//! `todos_unattach_deleted_block` trigger), and moving an
//! item moves its todos along.
//!
//! Any item can hold todos, whatever its type. The prototype only offers the
//! "Todos for this block" section in the detail panel of block items, but its
//! data layer does not check, so that restriction belongs to the UI.
//!
//! # Task fields and trees
//!
//! Beyond its text a todo carries the task fields: an optional `due` date, an
//! optional [`Priority`] (`None` inherits from the parent and means normal at
//! the root), an optional estimate in minutes (1 to 1440) and `parent_id`, the
//! todo it is a part of. [`TaskFields`] groups the text with the due date,
//! priority and estimate (not the parent); [`Store::add_task`] creates a todo
//! with them and [`Store::update_task`] replaces them in one undo step.
//! `done_at` is the epoch-millisecond time of completion:
//! [`Store::set_todo_done`] and [`Store::toggle_todo`] take the caller's clock
//! reading (the store has no clock) and set it on completing and clear it on
//! reopening. A done todo may have no `done_at` (the schema allows it); an
//! open one never has.
//!
//! # Trees
//!
//! A todo may be created under a parent ([`NewTask::parent_id`]) and moved
//! with [`Store::set_todo_parent`], so todos nest up to 32 levels (a root is
//! level 1). The store keeps the trees acyclic and within the cap: a move that
//! would make a cycle is [`StoreError::TodoCycle`], one that would go past the
//! cap is [`StoreError::TodoTooDeep`]. The schema is only a second line of
//! defence: flat triggers refuse two todos being each other's parent (see
//! `baseline.sql` for why they are not deeper).
//!
//! The write rules that keep a tree consistent:
//!
//! - **Completing** a todo completes its open descendants with the same
//!   `done_at`; **reopening** it reopens its done ancestors. A done todo never
//!   has an open descendant. Completing the last open child does not complete
//!   the parent. Adding an open child, or moving an open todo under a done
//!   parent, reopens the done ancestors.
//! - **Deleting** a todo deletes its subtree (foreign key cascade); one undo
//!   step restores all of it. [`Store::clear_done_todos`] deletes done *root*
//!   trees only.
//! - A **link** covers the todo's subtree, so [`Store::link_todo`] refuses a
//!   todo with open children ([`StoreError::HasOpenChildren`]).
//!
//! Reading trees, with effective due dates and priorities, is in the
//! `todo_tree` module: [`Store::todo_tree`], [`Store::tasks`] and
//! [`Store::todo_groups`].
//!
//! # Order
//!
//! Todos have a creation order, kept in the `position` column
//! and assigned by a trigger, so every list is ordered by it unless stated
//! otherwise. Editing, completing or relinking a todo never reorders it.
//!
//! # Sidebar groups
//!
//! [`Store::todo_groups`] turns the todos into the sidebar's lists as of one
//! moment: *carried over* (open, linked to an occurrence that has ended: an
//! earlier day, or a block that ended earlier today), *inbox* (open,
//! unlinked), *scheduled* (open, linked to an occurrence that has not ended)
//! and *done* (a count plus the most recent few), as root trees. The store
//! keeps no clock, so the caller passes today's date and the minutes since
//! its midnight.
//!
//! # Examples
//!
//! ```
//! use diurna_core::Date;
//! use diurna_store::Store;
//!
//! let mut store = Store::open_in_memory()?;
//! let id = store.add_todo("Buy milk")?;
//! assert_eq!(store.todo_groups(Date::parse("2026-10-11")?, 480)?.open_count, 1);
//!
//! store.set_todo_done(&id, true, 1_760_000_000_000)?;
//! let groups = store.todo_groups(Date::parse("2026-10-11")?, 480)?;
//! assert_eq!((groups.open_count, groups.done_count), (0, 1));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use diurna_core::tasks::{Priority, TaskFields, MAX_ESTIMATE_MIN, MIN_ESTIMATE_MIN};
use diurna_core::{Date, Minutes};
use rusqlite::types::FromSql;
use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::columns::{collect_rows, opt_date_col, SqlDate};
use crate::items::new_id;
use crate::occurrences::require_occurrence;
use crate::{Store, StoreError};

/// The integer a priority is stored as in the `priority` column.
fn priority_to_db(priority: Priority) -> i64 {
    match priority {
        Priority::Low => 0,
        Priority::Normal => 1,
        Priority::High => 2,
    }
}

/// The priority stored as `value`, or `None` if it is none of the three.
fn priority_from_db(value: i64) -> Option<Priority> {
    match value {
        0 => Some(Priority::Low),
        1 => Some(Priority::Normal),
        2 => Some(Priority::High),
        _ => None,
    }
}

/// How many levels a todo tree may have. Only the store enforces it
/// ([`Store::add_task`] and [`Store::set_todo_parent`] check); the schema's
/// triggers are too shallow to count levels.
pub(crate) const TODO_DEPTH_CAP: usize = 32;

/// A todo to create with [`Store::add_task`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewTask {
    /// Its text, due date, priority and estimate.
    pub fields: TaskFields,
    /// The todo it is a part of, or `None` for a root.
    pub parent_id: Option<String>,
    /// The occurrence to link it to: an item id and one of its days.
    pub link: Option<(String, Date)>,
}

/// The occurrence a todo is linked to: an item and one of its days.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoLink {
    /// The item (a series id for a recurring block).
    pub item_id: String,
    /// The day of the occurrence.
    pub date: Date,
}

/// A todo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Todo {
    /// Unique id (a random UUID).
    pub id: String,
    /// The text, trimmed and never empty.
    pub text: String,
    /// Whether it is done.
    pub done: bool,
    /// The occurrence it is linked to, or `None` for the inbox.
    pub link: Option<TodoLink>,
    /// The todo it is a part of, or `None` for a root.
    pub parent_id: Option<String>,
    /// When it is due, if at all.
    pub due: Option<Date>,
    /// Its own priority; `None` inherits (normal at the root).
    pub priority: Option<Priority>,
    /// The estimate in minutes (1 to 1440), if given.
    pub estimate_min: Option<u32>,
    /// When it was completed, in epoch milliseconds. `None` while it is open
    /// (and possibly for a done todo whose time was not recorded).
    pub done_at: Option<i64>,
}

/// Columns of a todo read together with its block's title, start and length.
const TODO_SELECT: &str =
    "SELECT t.id, t.text, t.done, t.block_id, t.block_date, i.title, i.start_min, i.dur_min,
            t.parent_id, t.due, t.priority, t.estimate_min, t.done_at
     FROM todos t LEFT JOIN items i ON i.id = t.block_id";

/// What a linked todo knows about its block: enough to label the link and to
/// tell when the occurrence it points at ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BlockLabel {
    /// Title of the linked item.
    pub(crate) title: String,
    /// Planned start, in minutes from midnight of the occurrence's day.
    pub(crate) start_min: Minutes,
    /// Planned end, in minutes from midnight of the occurrence's day. It may
    /// be past 1440 for a block that runs over midnight.
    pub(crate) end_min: Minutes,
}

/// A todo and, if it is linked, its block.
type TodoWithBlock = (Todo, Option<BlockLabel>);

/// A todo row with its dates read but its other columns not yet checked.
struct RawTodo {
    id: String,
    text: String,
    done: bool,
    block_id: Option<String>,
    block_date: Option<Date>,
    block_title: Option<String>,
    block_start_min: Option<Minutes>,
    block_dur_min: Option<Minutes>,
    parent_id: Option<String>,
    due: Option<Date>,
    priority: Option<i64>,
    estimate_min: Option<i64>,
    done_at: Option<i64>,
}

impl RawTodo {
    /// Reads a row selected with [`TODO_SELECT`].
    ///
    /// # Errors
    ///
    /// [`StoreError::MalformedRow`] if a date is not a real day.
    fn from_row(row: &Row<'_>) -> Result<Self, StoreError> {
        let id: String = row.get(0)?;
        Ok(RawTodo {
            text: row.get(1)?,
            done: row.get(2)?,
            block_id: row.get(3)?,
            block_date: opt_date_col(row, 4, "todos", &id)?,
            block_title: row.get(5)?,
            block_start_min: row.get(6)?,
            block_dur_min: row.get(7)?,
            parent_id: row.get(8)?,
            due: opt_date_col(row, 9, "todos", &id)?,
            priority: row.get(10)?,
            estimate_min: row.get(11)?,
            done_at: row.get(12)?,
            id,
        })
    }

    /// Parses the link, if any, and splits off the block's label data.
    fn into_todo(self) -> Result<TodoWithBlock, StoreError> {
        let link = match (self.block_id, self.block_date) {
            (Some(item_id), Some(date)) => Some(TodoLink { date, item_id }),
            // The schema keeps the two columns null together.
            _ => None,
        };
        let block = match (self.block_title, self.block_start_min, self.block_dur_min) {
            (Some(title), Some(start_min), Some(dur_min)) => Some(BlockLabel {
                title,
                start_min,
                end_min: start_min.saturating_add(dur_min),
            }),
            _ => None,
        };
        let malformed = |detail: String| StoreError::MalformedValue {
            table: "todos",
            key: self.id.clone(),
            detail,
        };
        let priority = self
            .priority
            .map(|p| priority_from_db(p).ok_or_else(|| malformed(format!("priority {p}"))))
            .transpose()?;
        let estimate_min = self
            .estimate_min
            .map(|m| u32::try_from(m).map_err(|_| malformed(format!("estimate_min {m}"))))
            .transpose()?;
        let todo = Todo {
            id: self.id,
            text: self.text,
            done: self.done,
            link,
            parent_id: self.parent_id,
            due: self.due,
            priority,
            estimate_min,
            done_at: self.done_at,
        };
        Ok((todo, block))
    }
}

/// Reads todos matching `where_sql` (a `WHERE ...` clause or empty) in
/// creation order, each with its block's label data.
pub(crate) fn query_todos_with_block(
    conn: &Connection,
    where_sql: &str,
    params: impl rusqlite::Params,
) -> Result<Vec<TodoWithBlock>, StoreError> {
    let mut stmt =
        conn.prepare_cached(&format!("{TODO_SELECT} {where_sql} ORDER BY t.position"))?;
    collect_rows(&mut stmt, params, |row| RawTodo::from_row(row)?.into_todo())
}

/// Like [`query_todos_with_block`], for callers that do not label the todos.
fn query_todos(
    conn: &Connection,
    where_sql: &str,
    params: impl rusqlite::Params,
) -> Result<Vec<Todo>, StoreError> {
    Ok(query_todos_with_block(conn, where_sql, params)?
        .into_iter()
        .map(|(todo, _)| todo)
        .collect())
}

/// Trims `text`, rejecting it if nothing is left.
pub(crate) fn clean_text(text: &str) -> Result<&str, StoreError> {
    let text = text.trim();
    if text.is_empty() {
        Err(StoreError::EmptyTodo)
    } else {
        Ok(text)
    }
}

/// Checks the estimate of a task: when given, it is 1 to 1440 minutes.
pub(crate) fn check_estimate(estimate_min: Option<u32>) -> Result<(), StoreError> {
    match estimate_min {
        Some(m) if !(MIN_ESTIMATE_MIN..=MAX_ESTIMATE_MIN).contains(&m) => {
            Err(StoreError::InvalidEstimate(m))
        }
        _ => Ok(()),
    }
}

/// The undo step label for setting a todo's done state to `done`.
fn done_label(done: bool) -> &'static str {
    if done {
        "Complete todo"
    } else {
        "Reopen todo"
    }
}

/// Fails with [`StoreError::TodoNotFound`] unless the todo `id` exists.
pub(crate) fn require_todo(conn: &Connection, id: &str) -> Result<(), StoreError> {
    let exists = conn
        .query_row("SELECT 1 FROM todos WHERE id = ?1", [id], |_| Ok(()))
        .optional()?
        .is_some();
    if exists {
        Ok(())
    } else {
        Err(StoreError::TodoNotFound(id.to_string()))
    }
}

/// Reads the first column of the todo `id` selected by `sql` (one `?1`
/// parameter, the id).
///
/// # Errors
///
/// [`StoreError::TodoNotFound`] if there is no such todo.
fn todo_column<T: FromSql>(conn: &Connection, sql: &str, id: &str) -> Result<T, StoreError> {
    conn.query_row(sql, [id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| StoreError::TodoNotFound(id.to_string()))
}

/// Fails with [`StoreError::TodoNotFound`] unless a statement changed a row.
fn require_changed(changed: usize, id: &str) -> Result<(), StoreError> {
    if changed == 0 {
        Err(StoreError::TodoNotFound(id.to_string()))
    } else {
        Ok(())
    }
}

/// The validated values of a todo to insert; every text is already trimmed.
struct TaskRow<'a> {
    text: &'a str,
    due: Option<Date>,
    priority: Option<Priority>,
    estimate_min: Option<u32>,
    parent_id: Option<&'a str>,
    link: Option<(&'a str, Date)>,
}

/// Inserts a todo and returns its id. The caller has validated the values,
/// the link and that the parent exists.
fn insert_todo(conn: &Connection, row: &TaskRow<'_>) -> Result<String, StoreError> {
    let id = new_id();
    conn.execute(
        "INSERT INTO todos (id, text, block_id, block_date, due, priority, estimate_min, parent_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            id,
            row.text,
            row.link.map(|(item_id, _)| item_id),
            row.link.map(|(_, date)| SqlDate(date)),
            row.due.map(SqlDate),
            row.priority.map(priority_to_db),
            row.estimate_min,
            row.parent_id,
        ],
    )?;
    Ok(id)
}

/// Inserts the todo `task` inside an open step and returns its id: the checks
/// that need the database (the parent exists and is not on the last level, the
/// link names an occurrence), a done parent reopened, then the row. The text
/// and the estimate are checked here too, so a caller that has not run
/// [`NewEntry::check`] is safe.
///
/// [`NewEntry::check`]: crate::NewEntry::check
pub(crate) fn insert_task(conn: &Connection, task: &NewTask) -> Result<String, StoreError> {
    let text = clean_text(&task.fields.text)?;
    check_estimate(task.fields.estimate_min)?;
    if let Some(parent) = &task.parent_id {
        require_todo(conn, parent)?;
        if depth_of(conn, parent)? >= TODO_DEPTH_CAP {
            return Err(StoreError::TodoTooDeep(parent.clone()));
        }
        reopen_done_ancestors(conn, parent)?;
    }
    let link = task
        .link
        .as_ref()
        .map(|(item_id, date)| (item_id.as_str(), *date));
    if let Some((item_id, date)) = link {
        require_occurrence(conn, item_id, date)?;
    }
    insert_todo(
        conn,
        &TaskRow {
            text,
            due: task.fields.due,
            priority: task.fields.priority,
            estimate_min: task.fields.estimate_min,
            parent_id: task.parent_id.as_deref(),
            link,
        },
    )
}

/// Reopens `id` and every ancestor of it that is done, clearing their
/// `done_at`: a done todo never has an open descendant. (`UNION` rather than
/// `UNION ALL`, so a cycle written outside the store ends the walk.)
fn reopen_done_ancestors(conn: &Connection, id: &str) -> Result<(), StoreError> {
    conn.execute(
        "WITH RECURSIVE up(id) AS (
             SELECT ?1
             UNION
             SELECT t.parent_id FROM todos t JOIN up ON t.id = up.id WHERE t.parent_id IS NOT NULL
         )
         UPDATE todos SET done = 0, done_at = NULL
         WHERE done = 1 AND id IN (SELECT id FROM up)",
        [id],
    )?;
    Ok(())
}

/// Completes `id` and every open todo below it, all with `done_at = now_ms`.
/// Todos that are already done keep their time. (`UNION`, so a cycle written
/// outside the store ends the walk.)
fn complete_subtree(conn: &Connection, id: &str, now_ms: i64) -> Result<(), StoreError> {
    conn.execute(
        "WITH RECURSIVE sub(id) AS (
             SELECT ?1
             UNION
             SELECT t.id FROM todos t JOIN sub ON t.parent_id = sub.id
         )
         UPDATE todos SET done = 1, done_at = ?2
         WHERE done = 0 AND id IN (SELECT id FROM sub)",
        params![id, now_ms],
    )?;
    Ok(())
}

/// Completes `id` with its open subtree (as of `now_ms`) if `done`, else
/// reopens `id` with its done ancestors.
fn apply_done(conn: &Connection, id: &str, done: bool, now_ms: i64) -> Result<(), StoreError> {
    if done {
        complete_subtree(conn, id, now_ms)
    } else {
        reopen_done_ancestors(conn, id)
    }
}

/// `id` and the ids of its ancestors, in no particular order. Empty if `id`
/// does not exist. At most [`TODO_DEPTH_CAP`] long, since the store keeps the
/// trees within the cap; `UNION` ends the walk on a cycle written outside the
/// store, so it is never longer than the number of todos.
fn self_and_ancestors(conn: &Connection, id: &str) -> Result<Vec<String>, StoreError> {
    let mut stmt = conn.prepare_cached(
        "WITH RECURSIVE up(id) AS (
             SELECT id FROM todos WHERE id = ?1
             UNION
             SELECT t.parent_id FROM todos t JOIN up ON t.id = up.id WHERE t.parent_id IS NOT NULL
         )
         SELECT id FROM up",
    )?;
    let ids = stmt.query_map([id], |r| r.get(0))?;
    Ok(ids.collect::<Result<_, _>>()?)
}

/// How many todos are on the way from the root down to `id`, both ends
/// included: 1 for a root, 0 if `id` does not exist.
fn depth_of(conn: &Connection, id: &str) -> Result<usize, StoreError> {
    Ok(self_and_ancestors(conn, id)?.len())
}

/// How many levels the tree below `id` has, `id` itself counting as one. The
/// walk stops one level past [`TODO_DEPTH_CAP`], which already means "too
/// deep" and keeps a cycle written outside the store from running forever.
fn subtree_height(conn: &Connection, id: &str) -> Result<usize, StoreError> {
    let height: i64 = conn.query_row(
        "WITH RECURSIVE sub(id, depth) AS (
             SELECT ?1, 1
             UNION ALL
             SELECT t.id, sub.depth + 1 FROM todos t JOIN sub ON t.parent_id = sub.id
             WHERE sub.depth <= ?2
         )
         SELECT MAX(depth) FROM sub",
        params![id, TODO_DEPTH_CAP as i64],
        |r| r.get(0),
    )?;
    Ok(usize::try_from(height).unwrap_or(usize::MAX))
}

/// Whether `ancestor` is `id` itself or one of its ancestors.
fn is_self_or_ancestor(conn: &Connection, ancestor: &str, id: &str) -> Result<bool, StoreError> {
    Ok(self_and_ancestors(conn, id)?.iter().any(|a| a == ancestor))
}

/// The writes of [`Store::link_todo`], inside a step the caller has opened
/// (so that [`Store::apply_fill`] can link many todos in one step).
pub(crate) fn link_in(
    conn: &Connection,
    id: &str,
    item_id: &str,
    date: Date,
) -> Result<(), StoreError> {
    require_occurrence(conn, item_id, date)?;
    let has_open_children: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM todos WHERE parent_id = ?1 AND done = 0)",
        [id],
        |r| r.get(0),
    )?;
    if has_open_children {
        return Err(StoreError::HasOpenChildren(id.to_string()));
    }
    let changed = conn.execute(
        "UPDATE todos SET block_id = ?2, block_date = ?3 WHERE id = ?1",
        params![id, item_id, SqlDate(date)],
    )?;
    require_changed(changed, id)
}

impl Store {
    /// Adds a todo to the inbox and returns its id (a random UUID). The text
    /// is trimmed. It goes last in creation order.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::EmptyTodo`] if the text is empty after trimming
    /// and [`StoreError::Sqlite`] on database failure.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_store::Store;
    ///
    /// let mut store = Store::open_in_memory()?;
    /// let id = store.add_todo("  Buy milk ")?;
    /// assert_eq!(store.get_todo(&id)?.map(|t| t.text), Some("Buy milk".into()));
    /// # Ok::<(), diurna_store::StoreError>(())
    /// ```
    pub fn add_todo(&mut self, text: &str) -> Result<String, StoreError> {
        self.add_task(&NewTask {
            fields: TaskFields::new(text),
            parent_id: None,
            link: None,
        })
    }

    /// Adds a todo already linked to the occurrence of `item_id` on `date`
    /// (the detail panel's "Add a todo to this block") and returns its id.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::EmptyTodo`] for blank text,
    /// [`StoreError::ItemNotFound`] for an unknown item and
    /// [`StoreError::NotAnOccurrence`] if the item does not occur on `date`
    /// (see [`Store::link_todo`]). Database failures give
    /// [`StoreError::Sqlite`]. On error nothing is added.
    pub fn add_todo_to_block(
        &mut self,
        text: &str,
        item_id: &str,
        date: Date,
    ) -> Result<String, StoreError> {
        self.add_task(&NewTask {
            fields: TaskFields::new(text),
            parent_id: None,
            link: Some((item_id.to_string(), date)),
        })
    }

    /// Adds a todo with its task fields, under a parent and linked to an
    /// occurrence if given, and returns its id (a random UUID). One undo step,
    /// "Add todo". The text is trimmed, and the todo goes last in creation
    /// order. A new todo is open, so a done parent (and any done ancestor)
    /// is reopened in the same step.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::EmptyTodo`] for blank text,
    /// [`StoreError::InvalidEstimate`] for an estimate outside 1 to 1440,
    /// [`StoreError::TodoNotFound`] if the parent does not exist,
    /// [`StoreError::ItemNotFound`] for an unknown linked item and
    /// [`StoreError::NotAnOccurrence`] if it does not occur on the linked day
    /// (see [`Store::link_todo`]), [`StoreError::TodoTooDeep`] if the parent
    /// is already on the 32nd level, and [`StoreError::Sqlite`] on database
    /// failure. (A new todo has no children, so [`StoreError::HasOpenChildren`]
    /// cannot happen here.) On error nothing is added.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::Date;
    /// use diurna_store::{NewTask, Priority, Store, TaskFields};
    ///
    /// let mut store = Store::open_in_memory()?;
    /// let parent = store.add_todo("Write report")?;
    /// let id = store.add_task(&NewTask {
    ///     fields: TaskFields {
    ///         text: " Draft ".into(),
    ///         due: Some(Date::parse("2026-10-16")?),
    ///         priority: Some(Priority::High),
    ///         estimate_min: Some(45),
    ///     },
    ///     parent_id: Some(parent.clone()),
    ///     link: None,
    /// })?;
    /// let todo = store.get_todo(&id)?.expect("just added");
    /// assert_eq!(todo.text, "Draft");
    /// assert_eq!(todo.parent_id, Some(parent));
    /// assert_eq!(todo.estimate_min, Some(45));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn add_task(&mut self, task: &NewTask) -> Result<String, StoreError> {
        let tx = self.begin_step("Add todo")?;
        let id = insert_task(&tx, task)?;
        tx.commit()?;
        Ok(id)
    }

    /// Replaces a todo's text, due date, priority and estimate with `fields`,
    /// as one undo step, "Edit todo". Fields that are `None` are cleared.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::EmptyTodo`] for blank text,
    /// [`StoreError::InvalidEstimate`] for an estimate outside 1 to 1440,
    /// [`StoreError::TodoNotFound`] for an unknown id and
    /// [`StoreError::Sqlite`] on database failure. On error the todo is left
    /// as it was.
    pub fn update_task(&mut self, id: &str, fields: &TaskFields) -> Result<(), StoreError> {
        let text = clean_text(&fields.text)?;
        check_estimate(fields.estimate_min)?;
        let tx = self.begin_step("Edit todo")?;
        let changed = tx.execute(
            "UPDATE todos SET text = ?2, due = ?3, priority = ?4, estimate_min = ?5 WHERE id = ?1",
            params![
                id,
                text,
                fields.due.map(SqlDate),
                fields.priority.map(priority_to_db),
                fields.estimate_min,
            ],
        )?;
        require_changed(changed, id)?;
        tx.commit()
    }

    /// Reads one todo by id.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::MalformedRow`] if its stored date is not a real
    /// day, [`StoreError::MalformedValue`] if its stored priority or estimate
    /// is out of range and [`StoreError::Sqlite`] on database failure.
    pub fn get_todo(&self, id: &str) -> Result<Option<Todo>, StoreError> {
        Ok(query_todos(&self.conn, "WHERE t.id = ?1", [id])?.pop())
    }

    /// Lists every todo, done or not, in creation order (the search source).
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::MalformedRow`] if a stored date is not a real
    /// day, [`StoreError::MalformedValue`] if a stored priority or estimate is
    /// out of range and [`StoreError::Sqlite`] on database failure.
    pub fn list_todos(&self) -> Result<Vec<Todo>, StoreError> {
        query_todos(&self.conn, "", [])
    }

    /// Changes a todo's text (trimmed).
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::EmptyTodo`] for blank text,
    /// [`StoreError::TodoNotFound`] for an unknown id and
    /// [`StoreError::Sqlite`] on database failure.
    pub fn set_todo_text(&mut self, id: &str, text: &str) -> Result<(), StoreError> {
        let text = clean_text(text)?;
        let tx = self.begin_step("Edit todo")?;
        let changed = tx.execute(
            "UPDATE todos SET text = ?2 WHERE id = ?1",
            params![id, text],
        )?;
        require_changed(changed, id)?;
        tx.commit()
    }

    /// Marks a todo done or not done, as one undo step.
    ///
    /// - **Completing** also completes every open todo below it, all with
    ///   `now_ms` (epoch milliseconds, read from the caller's clock) as their
    ///   `done_at`. A todo that is already done keeps its original time.
    ///   Completing the last open child does not complete its parent.
    /// - **Reopening** also reopens the done todos above it, clearing their
    ///   `done_at`, so a done todo never has an open descendant. Todos below
    ///   it keep their state.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::TodoNotFound`] for an unknown id and
    /// [`StoreError::Sqlite`] on database failure.
    pub fn set_todo_done(&mut self, id: &str, done: bool, now_ms: i64) -> Result<(), StoreError> {
        let tx = self.begin_step(done_label(done))?;
        require_todo(&tx, id)?;
        apply_done(&tx, id, done, now_ms)?;
        tx.commit()
    }

    /// Flips a todo between done and not done and returns the new state.
    /// Completing and reopening cascade as in [`Store::set_todo_done`]: the
    /// subtree is completed with `now_ms`, or the done ancestors are
    /// reopened.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::TodoNotFound`] for an unknown id and
    /// [`StoreError::Sqlite`] on database failure.
    pub fn toggle_todo(&mut self, id: &str, now_ms: i64) -> Result<bool, StoreError> {
        let tx = self.begin_step("Toggle todo")?;
        let was_done: bool = todo_column(&tx, "SELECT done FROM todos WHERE id = ?1", id)?;
        let done = !was_done;
        apply_done(&tx, id, done, now_ms)?;
        tx.set_label(done_label(done))?;
        tx.commit()?;
        Ok(done)
    }

    /// Moves a todo, with its whole subtree, under `parent_id`, or to the top
    /// level if that is `None`. The todo keeps its place in creation order.
    /// One undo step, "Move todo". Moving a todo where it already is does
    /// nothing.
    ///
    /// Because a done todo never has an open descendant, moving an open todo
    /// under a done parent reopens that parent and its done ancestors in the
    /// same step (as [`Store::add_task`] does).
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::TodoNotFound`] if the todo or the parent does
    /// not exist, [`StoreError::TodoCycle`] if the parent is the todo itself
    /// or one of its descendants, [`StoreError::TodoTooDeep`] if the parent's
    /// depth plus the height of the moved subtree would exceed 32 levels, and
    /// [`StoreError::Sqlite`] on database failure. On error nothing changes.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_store::{Store, StoreError};
    ///
    /// let mut store = Store::open_in_memory()?;
    /// let a = store.add_todo("a")?;
    /// let b = store.add_todo("b")?;
    /// store.set_todo_parent(&b, Some(&a))?;
    /// assert_eq!(store.get_todo(&b)?.and_then(|t| t.parent_id), Some(a.clone()));
    /// assert!(matches!(
    ///     store.set_todo_parent(&a, Some(&b)),
    ///     Err(StoreError::TodoCycle(_))
    /// ));
    /// # Ok::<(), StoreError>(())
    /// ```
    pub fn set_todo_parent(&mut self, id: &str, parent_id: Option<&str>) -> Result<(), StoreError> {
        let tx = self.begin_step("Move todo")?;
        let current: Option<String> =
            todo_column(&tx, "SELECT parent_id FROM todos WHERE id = ?1", id)?;
        if current.as_deref() == parent_id {
            return Ok(());
        }
        if let Some(parent) = parent_id {
            require_todo(&tx, parent)?;
            if is_self_or_ancestor(&tx, id, parent)? {
                return Err(StoreError::TodoCycle(id.to_string()));
            }
            if depth_of(&tx, parent)? + subtree_height(&tx, id)? > TODO_DEPTH_CAP {
                return Err(StoreError::TodoTooDeep(id.to_string()));
            }
            let open: bool =
                tx.query_row("SELECT done = 0 FROM todos WHERE id = ?1", [id], |r| {
                    r.get(0)
                })?;
            if open {
                reopen_done_ancestors(&tx, parent)?;
            }
        }
        tx.execute(
            "UPDATE todos SET parent_id = ?2 WHERE id = ?1",
            params![id, parent_id],
        )?;
        tx.commit()
    }

    /// Deletes a todo and everything below it, whether or not they are done
    /// or linked. One undo step restores the whole subtree.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::TodoNotFound`] for an unknown id and
    /// [`StoreError::Sqlite`] on database failure.
    pub fn delete_todo(&mut self, id: &str) -> Result<(), StoreError> {
        let tx = self.begin_step("Delete todo")?;
        let changed = tx.execute("DELETE FROM todos WHERE id = ?1", [id])?;
        require_changed(changed, id)?;
        tx.commit()
    }

    /// Deletes the done root trees (the sidebar's "Clear"): every root that
    /// is done together with its whole subtree, which is done as well. Done
    /// todos under an open root stay in their tree. Returns how many todos
    /// were removed, the cascaded ones included. One undo step.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] on database failure.
    pub fn clear_done_todos(&mut self) -> Result<usize, StoreError> {
        let tx = self.begin_step("Clear done todos")?;
        // A done root with an open descendant cannot arise through the store;
        // if it ever does (outside writes), it is kept rather than losing open
        // work.
        let trees: Vec<(String, i64)> = {
            let mut stmt = tx.prepare(
                "WITH RECURSIVE tree(root, id, done) AS (
                     SELECT id, id, done FROM todos WHERE parent_id IS NULL AND done = 1
                     UNION ALL
                     SELECT tree.root, t.id, t.done FROM todos t JOIN tree ON t.parent_id = tree.id
                 )
                 SELECT root, COUNT(*) FROM tree GROUP BY root HAVING MIN(done) = 1",
            )?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<Result<_, _>>()?
        };
        let mut removed = 0;
        for (root, count) in &trees {
            tx.execute("DELETE FROM todos WHERE id = ?1", [root])?;
            removed += usize::try_from(*count).unwrap_or(0);
        }
        tx.commit()?;
        Ok(removed)
    }

    /// Links a todo to the occurrence of `item_id` on `date`, replacing any
    /// earlier link. Done todos can be linked too.
    ///
    /// A link *covers* the todo's subtree (see [`TodoNode`](crate::TodoNode)),
    /// so a todo with open children cannot be newly linked; link its children
    /// instead. A link it already has stays, and a todo that already has a
    /// link can be re-linked only once its children are done or gone.
    ///
    /// The date must be a real occurrence: a one-off item's own date, or a day
    /// the series occurs on (its rule matches, it is within range, and the
    /// day was neither skipped nor detached). Any item type can hold todos.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::TodoNotFound`] for an unknown todo,
    /// [`StoreError::ItemNotFound`] for an unknown item,
    /// [`StoreError::NotAnOccurrence`] if the item does not occur on `date`,
    /// [`StoreError::HasOpenChildren`] if the todo has open children, and
    /// [`StoreError::Sqlite`] on database failure. On error the todo is left
    /// as it was.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::Date;
    /// use diurna_store::{NewItem, Store};
    ///
    /// let mut store = Store::open_in_memory()?;
    /// let day = Date::parse("2026-10-12")?;
    /// let block = store.create_item(&NewItem {
    ///     type_id: "core/block".into(),
    ///     title: "Deep work".into(),
    ///     date: day,
    ///     start_min: 540,
    ///     dur_min: 120,
    ///     recur: None,
    ///     until: None,
    ///     source: None,
    /// })?;
    /// let todo = store.add_todo("Write report")?;
    /// store.link_todo(&todo, &block, day)?;
    /// assert_eq!(store.todos_for_occurrence(&block, day)?.len(), 1);
    /// assert!(store.link_todo(&todo, &block, Date::parse("2026-10-13")?).is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn link_todo(&mut self, id: &str, item_id: &str, date: Date) -> Result<(), StoreError> {
        let tx = self.begin_step("Link todo")?;
        link_in(&tx, id, item_id, date)?;
        tx.commit()
    }

    /// Detaches a todo from its block, back to the inbox. A todo that is not
    /// linked stays as it is.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::TodoNotFound`] for an unknown id and
    /// [`StoreError::Sqlite`] on database failure.
    pub fn unlink_todo(&mut self, id: &str) -> Result<(), StoreError> {
        let tx = self.begin_step("Unlink todo")?;
        let changed = tx.execute(
            "UPDATE todos SET block_id = NULL, block_date = NULL WHERE id = ?1",
            [id],
        )?;
        require_changed(changed, id)?;
        tx.commit()
    }

    /// Lists the todos linked to one occurrence, done ones included, in
    /// creation order (the detail panel's list). Empty when there are none,
    /// or the item or date does not exist.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] on database failure.
    pub fn todos_for_occurrence(&self, item_id: &str, date: Date) -> Result<Vec<Todo>, StoreError> {
        query_todos(
            &self.conn,
            "WHERE t.block_id = ?1 AND t.block_date = ?2",
            params![item_id, SqlDate(date)],
        )
    }
}
