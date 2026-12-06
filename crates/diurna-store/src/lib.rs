//! SQLite persistence for Diurna: the schema and the [`Store`] that owns the
//! database connection.
//!
//! # How the pieces fit
//!
//! - [`Store`] opens a database file (or an in-memory one for tests), turns
//!   on foreign keys and, for files, WAL, and then creates the schema if the
//!   database is new before handing the connection out.
//! - The schema is one baseline (`baseline.sql` plus the generated undo
//!   triggers), recorded as `PRAGMA user_version` = [`latest_version`]. There
//!   are no migrations (D66): a database from an older build is refused with
//!   [`StoreError::DatabaseTooOld`], one from a newer build with
//!   [`StoreError::SchemaTooNew`] and someone else's file with
//!   [`StoreError::NotADiurnaDatabase`]; the user deletes the first. A change
//!   to the schema is an edit of the baseline.
//!   [`Store::open_read_only`] opens an existing database for reading only
//!   (D105): the same header check, then no WAL switch, no schema and no
//!   repair, so it works beside a process that is writing.
//!   The one repair at open is the search row map of a database made before
//!   D77 (D99): [`StoreError::SearchRowMapRepair`] if it fails.
//! - Typed item operations live on [`Store`]: [`Store::create_item`],
//!   [`Store::get_item`], [`Store::update_item`] and [`Store::delete_item`];
//!   the range query [`Store::occurrences`]; the series structure setters
//!   [`Store::set_until`], [`Store::set_series_start`] and
//!   [`Store::set_recur`]; and the edits of single occurrences of a series
//!   ([`Store::edit_occurrence`] with an [`EditScope`], [`Store::move_single`],
//!   [`Store::move_occurrence`], [`Store::move_and_edit_occurrence`], [`Store::skip`] and
//!   [`Store::restore`]), and
//!   changing an item's type ([`Store::set_item_type`] with a [`TypeChange`]). See
//!   [`EditScope`] for what the scopes mean. Each multi-statement
//!   operation runs in one transaction. A stored row that is not a valid
//!   domain value fails with [`StoreError::MalformedRow`] instead of being
//!   skipped.
//! - Per-occurrence data has typed operations too. Actuals
//!   ([`Store::set_actual`], [`Store::get_actual`], [`Store::clear_actual`])
//!   and the live timer ([`Store::start_timer`], [`Store::stop_timer`]) keep
//!   the store free of clocks and time zones (callers pass "now" and a
//!   local-midnight function; see [`Store::start_timer`]). Notes are
//!   [`Store::set_note`], [`Store::get_note`], [`Store::clear_note`] and
//!   [`Store::effective_note`]; [`Store::duplicate_occurrence`] copies an
//!   occurrence to another day. Range queries return each occurrence's
//!   actual.
//! - Todos: [`Store::add_todo`], [`Store::add_todo_to_block`], the task
//!   writes [`Store::add_task`] and [`Store::update_task`] (due date,
//!   [`Priority`], estimate, parent),
//!   [`Store::list_todos`], [`Store::set_todo_text`], [`Store::set_todo_done`],
//!   [`Store::toggle_todo`], [`Store::delete_todo`] and
//!   [`Store::clear_done_todos`]; linking to an occurrence with
//!   [`Store::link_todo`], [`Store::unlink_todo`] and
//!   [`Store::todos_for_occurrence`]; nested todos with
//!   [`Store::set_todo_parent`], [`Store::todo_tree`] and [`Store::tasks`]
//!   (see [`TodoNode`] and [`TaskFilter`]); the sidebar lists from
//!   [`Store::todo_groups`]; the "Split todos longer than" threshold,
//!   [`Store::todo_split_threshold`] and [`Store::set_todo_split_threshold`];
//!   and the fill into open blocks: [`Store::fill_plan`],
//!   [`Store::apply_fill`], [`Store::skip_fill`] and [`Store::block_loads`].
//! - [`Store::search`] finds items (by title, series note or day note) and
//!   todos by case-insensitive substring and returns [`SearchHit`]s with
//!   highlight ranges; [`Store::search_page`] returns only the first hits and
//!   counts the rest (a [`SearchPage`]).
//! - Plugin data: field values on items ([`Store::set_field`],
//!   [`Store::clear_field`], and the merged reads [`Store::fields_for`] and
//!   [`Store::fields_for_occurrences`]), plugin settings ([`Store::set_setting`],
//!   [`Store::clear_setting`], [`Store::settings`]) and dismissed proposals
//!   ([`Store::dismiss_proposal`], [`Store::undismiss`], [`Store::dismissed`]);
//!   [`Store::accepted_sources`] says which proposal keys already are items.
//!   They use the plain data types of `diurna-sdk` (`FieldValue`, `Field`,
//!   `PluginData`, `Phase`), so the crate graph stays acyclic: `diurna-sdk`
//!   depends on `diurna-core`; `diurna-store` on both; `diurna-host` on
//!   `diurna-sdk`; the app on the store and the host. See "Plugin data" below
//!   for the model.
//! - Collection entries: the entries of the collections plugins own
//!   ([`Store::list_collection_entries`], [`Store::put_collection_entry`],
//!   [`Store::delete_collection_entry`], [`Store::move_collection_entry`]),
//!   kept in `collection_entries`, checked against the collection's
//!   [`CollectionRules`] (`unique` fields, `max_entries`). Each change is one
//!   undo step, and the entries stay when the owning plugin is uninstalled.
//! - [`Store::apply_edits`] applies a batch of plugin-data changes (what a
//!   plugin command returns) as one transaction and one undo step.
//! - [`Store::undo`] reverts the most recent mutation. Every mutating method
//!   is one undo step, however many rows it touches; triggers record the
//!   inverse SQL (see the `undo` module's design notes in the source), the
//!   last [`UNDO_HISTORY_LIMIT`] steps are kept, and [`UndoneStep`] says what
//!   was undone.
//! - [`Store::backup_to`] writes a consistent copy of the whole database to
//!   a new file (`VACUUM INTO`). [`Store::app_setting`] and
//!   [`Store::set_app_setting`] keep the application's own preferences (the
//!   theme), which are not undoable.
//! - [`StoreError`] is the error type for all of the above.
//!
//! # Plugin data
//!
//! A plugin keeps three kinds of state in the store, all under its own
//! namespace (its plugin id): **field values** on items, **settings**, and
//! **dismissed proposals**. Settings and dismissals belong to no item. The
//! rest of this section is the model of field values, which follow an item
//! through every structural edit.
//!
//! A field value is identified by `(item, date, plugin, key, phase)`. The
//! phase is `plan` or `actual`; the date is optional, and decides which of two
//! slots the value fills:
//!
//! | Item | Series-level slot (no date) | Per-day slot (a date) |
//! |---|---|---|
//! | series | the value every occurrence starts from | an override for one real occurrence |
//! | one-off | only a *base*: what a detach copied from its series, or what was left when a series was ended | the canonical slot, on the item's own date |
//!
//! - **Reading** ([`Store::fields_for`]) merges per `(plugin, key, phase)`: the
//!   value dated on the occurrence wins over the series-level one. Nothing
//!   else is inherited.
//! - **Writing** ([`Store::set_field`]) on a series takes a date only for a
//!   real occurrence. On a one-off, `None` and the item's own date mean the
//!   same slot, the own date, so the value moves with the item. Clearing
//!   ([`Store::clear_field`]) a one-off's value removes the own-date row and
//!   any base row.
//! - **Why the own date for one-offs** (DECISIONS D23): a value on a one-off
//!   describes that item, and a dated row is what detach, move and restore
//!   already carry along with the other per-day data. It also keeps the
//!   promotion below a plain re-key.
//!
//! What each structural operation does with the rows of the item it touches:
//!
//! | Operation | Series-level rows | Dated rows |
//! |---|---|---|
//! | detach ([`EditScope::This`], [`Store::move_occurrence`], [`Store::move_and_edit_occurrence`]) | copied to the new one-off as its base | the day's rows move to the one-off, which is dated the same day |
//! | split ([`EditScope::Future`]) | copied to the new series | rows on or after the cut move to the new series |
//! | [`Store::move_single`] | stay | the item's own-date rows move to the new date, replacing rows of the same field already there |
//! | [`Store::restore`] | the copy's base is dropped with the copy | the copy's own-date rows replace the series' rows of that day |
//! | [`Store::skip`] | stay | the day's rows are deleted |
//! | [`Store::duplicate_occurrence`] | `plan` rows are copied unless the day overrides them | the day's `plan` rows are copied; `actual` rows are not. All copies are dated with the new one-off's own date |
//! | [`Store::set_recur`] to a rule, on a one-off | stay, except that a plan value dated on the item's date replaces the undated one of the same field | plan rows on the item's date lose their date and become series-level; actual rows stay on that day |
//! | [`Store::set_recur`] to `None`, on a series | stay, as the one-off's base | other days' rows stay, never shown |
//! | [`Store::delete_item`] | deleted with the item | deleted with the item |
//!
//! The store checks only what it can without a manifest: names are not empty,
//! the phase is `plan` or `actual`, numbers are finite. Whether a key is
//! declared and a value fits its field-def is the host's job
//! (`diurna_host::validate_field_write`). Values of keys that are no longer
//! declared are kept and returned like any other.
//!
//! ```
//! use diurna_core::{Date, Rule};
//! use diurna_sdk::{FieldValue, Phase};
//! use diurna_store::{EditScope, ItemEdit, NewItem, Store};
//!
//! let mut store = Store::open_in_memory()?;
//! let (monday, next) = (Date::parse("2026-10-05")?, Date::parse("2026-10-12")?);
//! let series = store.create_item(&NewItem {
//!     type_id: "running/run".into(),
//!     title: "Run".into(),
//!     date: monday,
//!     start_min: 420,
//!     dur_min: 45,
//!     recur: Some(Rule::Weekly),
//!     until: None,
//!     source: None,
//! })?;
//! // 8 km on every occurrence, 12 km on the second one.
//! let plan = |store: &mut Store, day, km| {
//!     store.set_field(&series, day, "running", "distance", Phase::Plan, &FieldValue::Number(km))
//! };
//! plan(&mut store, None, 8.0)?;
//! plan(&mut store, Some(next), 12.0)?;
//!
//! // Detaching the second Monday hands its override to the new one-off,
//! // which also gets the series-level value as a base.
//! let copy = store.edit_occurrence(&series, next, EditScope::This, &ItemEdit::default())?;
//! assert_eq!(store.fields_for(&copy, next)?[0].plan[0].value, FieldValue::Number(12.0));
//! assert_eq!(store.fields_for(&series, next)?[0].plan[0].value, FieldValue::Number(8.0));
//!
//! // Restoring gives the override back to the series.
//! store.restore(&copy)?;
//! assert_eq!(store.fields_for(&series, next)?[0].plan[0].value, FieldValue::Number(12.0));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! # Schema and invariants
//!
//! The data model follows `docs/plugin-architecture.md`. The schema enforces
//! its invariants itself, so a bug in calling code cannot persist an invalid
//! row:
//!
//! - **Dates** are `YYYY-MM-DD` text, checked with a `GLOB` pattern wherever a
//!   date column exists (the calendar itself is validated by
//!   `diurna_core::Date`). Times are integer minutes from local midnight.
//! - **`items`** holds one row per one-off item or recurring series. Ids and
//!   type ids are non-empty, `start_min` and `dur_min` are non-negative,
//!   `recur` is one of `daily`, `weekdays`, `weekly`, and at most one item
//!   can be running at a time (a partial unique index). The running timer's
//!   date and start time are both set or both null.
//! - **`item_exceptions`** has one row per series and date. A `skip` has no
//!   `detached_id`; a `detached` row must have one. It deliberately has no
//!   foreign key on `detached_id`, so deleting the detached copy does not
//!   resurrect the occurrence.
//! - **`item_actuals`, `item_fields`, `item_notes`** belong to an item and are
//!   deleted with it (`ON DELETE CASCADE`). Actual spans must have
//!   `end_min > start_min`; field and settings values must be valid JSON;
//!   per-item rows are unique per optional date (null dates are folded so
//!   they cannot duplicate).
//! - **`todos`** may be attached to a block. `block_id` and `block_date` are
//!   set together or not at all, and deleting the block detaches the todo
//!   instead of deleting it (a trigger). `position` is the creation order,
//!   unique and assigned by a trigger when a row is inserted. The task
//!   fields `due`, `priority` (NULL inherits), `estimate_min` (1 to 1440) and
//!   `done_at` (an open todo has none) are checked, and `parent_id` makes a
//!   tree: deleting a parent deletes its subtree. The store keeps the trees
//!   acyclic and within 32 levels on every write; the triggers only refuse
//!   two todos being each other's parent (deeper SQL would not parse in older
//!   SQLite versions).
//! - **`todo_fill_skips`** records the occurrences a todo was refused for,
//!   deleted with the todo or the item. It is a per-day table: it follows its
//!   occurrence through detach, split, move and restore, and goes with a
//!   skipped occurrence.
//! - **`search_fts`** is the full-text index behind [`Store::search`]: an
//!   FTS5 table (trigram tokenizer) with a row per item title, note and todo,
//!   maintained by triggers on `items`, `item_notes` and `todos`. It is
//!   derived data; never write to it directly. The ordinary table
//!   `search_fts_rows` maps each index row's rowid to its `(ref_id, kind,
//!   day)`, behind a B-tree index, so the triggers find the row to update or
//!   delete by an index search instead of scanning the FTS table. [`Store`]
//!   turns on `PRAGMA recursive_triggers`, so rows removed by
//!   `INSERT OR REPLACE` leave the index too; code using its own connection
//!   must do the same or avoid REPLACE on those tables.
//!
//! - **`collection_entries`** holds one row per entry of a plugin collection:
//!   the collection id, the entry key (unique within the collection), the
//!   owning plugin, the entry's fields as JSON and its place in the list.
//!   Which fields exist and which are unique is the manifest's business; the
//!   store enforces the `unique` fields and `max_entries` it is given when an
//!   entry is put.
//! - **`undo_steps`, `undo_log`, `undo_state`** hold the undo history,
//!   written by triggers on every table above except `search_fts` and
//!   `search_fts_rows` while a step is open. They are internal; never write
//!   to them directly.
//!
//! # Example
//!
//! ```
//! use diurna_store::{latest_version, Store};
//!
//! let store = Store::open_in_memory()?;
//! assert_eq!(store.schema_version()?, latest_version());
//! # Ok::<(), diurna_store::StoreError>(())
//! ```

#![warn(missing_docs)]

mod actuals;
mod app_settings;
mod batch;
mod collections;
mod columns;
mod day_tables;
mod duplicate;
mod edits;
mod error;
mod fields;
mod fill;
mod items;
mod notes;
mod occurrences;
mod plugin_state;
mod retype;
mod rewrite;
mod schema;
mod scoped;
mod search;
mod store;
mod todo_settings;
mod todo_tree;
mod todos;
mod undo;

pub use actuals::StoppedTimer;
pub use batch::{NewEntry, PlannedItem};
pub use collections::CollectionRules;
pub use diurna_core::tasks::{
    ParsePriorityError, Priority, TaskFields, MAX_ESTIMATE_MIN, MIN_ESTIMATE_MIN,
};
pub use edits::{EditFailure, EditsApplied, StoreEdit};
pub use error::StoreError;
pub use fill::{Applied, Assignment, BlockLoad, FillPlan, NotPlaced, Unplaced};
pub use items::{
    ItemEdit, NewItem, RunningTimer, StoredItem, MAX_DUR_MIN, MAX_END_MIN, MAX_START_MIN,
};
pub use occurrences::ItemOccurrence;
pub use retype::{TypeChange, TypeChanged};
pub use rewrite::{StoredValue, ValuePlace};
pub use schema::latest_version;
pub use scoped::EditScope;
pub use search::{ItemHit, ItemHitKind, SearchHit, SearchPage, Snippet, TextRange, TodoHit};
pub use store::Store;
pub use todo_tree::{CoveringLink, TaskFilter, TodoGroups, TodoNode};
pub use todos::{NewTask, Todo, TodoLink};
pub use undo::{UndoneStep, UNDO_HISTORY_LIMIT};
