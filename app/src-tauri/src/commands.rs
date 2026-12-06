//! Tauri command handlers: one-line wrappers over [`crate::api`].
//!
//! Every command is `async` and runs its store call through [`DbAsync::run`], so
//! the UI thread never waits on SQLite. Commands and their arguments are
//! `snake_case` (`rename_all = "snake_case"`); see the [crate docs](crate) for
//! the list. Each command has the [`api`] function of the same name and the
//! same arguments (with `&str` for `String`), and rejects with the same
//! [`ApiError`]. Their doc comments are therefore short; the api functions
//! document behaviour and errors.

use diurna_core::{Minutes, Span};
use diurna_sdk::{Entry, Field, FieldValue};
use tauri::State;

use crate::api::dto::{
    AcceptedDto, AddedTaskDto, AppliedDto, AssignmentInputDto, BlockLoadDto, CommandPreviewDto,
    CommandRunDto, CommandTargetDto, CopiedDto, DataInfoDto, DismissedDto, FieldSlotDto,
    FillPlanDto, InstalledPluginDto, ItemDeletedDto, ItemDto, ItemEditDto, LogLineDto, NewItemDto,
    OccurrenceDto, OccurrenceEditedDto, OccurrenceRefDto, PluginData, PluginDto, PluginsUpdateDto,
    ProposalDto, QuickReadingDto, SearchPageDto, SlashCommandDto, StoppedTimerDto, TaskFieldsDto,
    TaskLinkDto, TodoDto, TodoGroupsDto, TodoSettingsDto, TypeChangedDto, UndoneDto,
    UnloadedListDto,
};
use crate::api::{self, ApiError};

pub use crate::db::{DbAsync, DbPath};
pub use diurna_api::Db;

/// Occurrences in `from..=to` with actuals.
#[tauri::command(rename_all = "snake_case")]
pub async fn occurrences(
    db: State<'_, Db>,
    from: String,
    to: String,
) -> Result<Vec<OccurrenceDto>, ApiError> {
    db.run(move |s, _| api::occurrences(s, &from, &to)).await
}

/// The item or series with this id.
#[tauri::command(rename_all = "snake_case")]
pub async fn get_item(db: State<'_, Db>, id: String) -> Result<Option<ItemDto>, ApiError> {
    db.run(move |s, _| api::get_item(s, &id)).await
}

/// The item whose timer runs.
#[tauri::command(rename_all = "snake_case")]
pub async fn running_item(db: State<'_, Db>) -> Result<Option<ItemDto>, ApiError> {
    db.run(move |s, _| api::running_item(s)).await
}

/// Creates an item; returns its id.
#[tauri::command(rename_all = "snake_case")]
pub async fn create_item(db: State<'_, Db>, item: NewItemDto) -> Result<String, ApiError> {
    db.create_item_async(item).await
}

/// Edits the item row.
#[tauri::command(rename_all = "snake_case")]
pub async fn update_item(db: State<'_, Db>, id: String, edit: ItemEditDto) -> Result<(), ApiError> {
    db.run_changing(move |s, _, touch| {
        touch.item(s, &id);
        api::update_item(s, &id, edit)?;
        touch.item(s, &id);
        Ok(())
    })
    .await
}

/// Deletes an item or series and says which undo step it recorded (D92,
/// D98): `{ undo_step }`, for the Undo button of the toast that announces it.
#[tauri::command(rename_all = "snake_case")]
pub async fn delete_item(db: State<'_, Db>, id: String) -> Result<ItemDeletedDto, ApiError> {
    db.run_changing(move |s, _, touch| {
        touch.item_and_copies(s, &id);
        api::delete_item(s, &id)
    })
    .await
}

/// Edits one occurrence with a scope; returns the edited item id and the undo
/// step it recorded: `{ item_id, undo_step }` (D92, D98). With `new_date` (scope
/// `this` only) the occurrence is moved to that day as well, in the same step
/// (D102).
#[tauri::command(rename_all = "snake_case")]
pub async fn edit_occurrence(
    db: State<'_, Db>,
    item_id: String,
    date: String,
    scope: String,
    edit: ItemEditDto,
    new_date: Option<String>,
) -> Result<OccurrenceEditedDto, ApiError> {
    db.run_changing(move |s, _, touch| {
        touch.item(s, &item_id);
        let done = api::edit_occurrence(s, &item_id, &date, &scope, edit, new_date.as_deref())?;
        touch.item(s, &done.item_id);
        Ok(done)
    })
    .await
}

/// Changes the type of one occurrence with a scope (one undo step).
#[tauri::command(rename_all = "snake_case")]
pub async fn set_item_type(
    db: State<'_, Db>,
    item_id: String,
    date: String,
    scope: String,
    type_id: String,
) -> Result<TypeChangedDto, ApiError> {
    db.run_host(move |s, c, h| api::set_item_type(s, h, c, &item_id, &date, &scope, &type_id))
        .await
}

/// Copies a day or a week onto another as one undo step (D96); returns how
/// many items it made and the undo step it recorded.
#[tauri::command(rename_all = "snake_case")]
pub async fn copy_days(
    db: State<'_, Db>,
    from: String,
    to: String,
    days: u32,
) -> Result<CopiedDto, ApiError> {
    db.run_host(move |s, c, h| api::copy_days(s, h, c, &from, &to, days))
        .await
}

/// Copies the days `from` to `through` onto the days starting at `to` as one
/// undo step (D124); returns how many items it made and the undo step it
/// recorded.
#[tauri::command(rename_all = "snake_case")]
pub async fn copy_range(
    db: State<'_, Db>,
    from: String,
    through: String,
    to: String,
) -> Result<CopiedDto, ApiError> {
    db.run_host(move |s, c, h| api::copy_range(s, h, c, &from, &through, &to))
        .await
}

/// Skips one occurrence of a series.
#[tauri::command(rename_all = "snake_case")]
pub async fn skip(db: State<'_, Db>, series_id: String, date: String) -> Result<(), ApiError> {
    db.run_changing(move |s, _, touch| {
        touch.item(s, &series_id);
        api::skip(s, &series_id, &date)
    })
    .await
}

/// Restores a detached copy into its series.
#[tauri::command(rename_all = "snake_case")]
pub async fn restore(db: State<'_, Db>, detached_id: String) -> Result<OccurrenceRefDto, ApiError> {
    db.run_changing(move |s, _, touch| {
        touch.item(s, &detached_id);
        let restored = api::restore(s, &detached_id)?;
        touch.item(s, &restored.series_id);
        Ok(restored)
    })
    .await
}

/// Sets or clears a series' last day.
#[tauri::command(rename_all = "snake_case")]
pub async fn set_until(
    db: State<'_, Db>,
    id: String,
    until: Option<String>,
) -> Result<(), ApiError> {
    db.run_changing(move |s, _, touch| {
        touch.item(s, &id);
        api::set_until(s, &id, until.as_deref())
    })
    .await
}

/// Moves a series' first day.
#[tauri::command(rename_all = "snake_case")]
pub async fn set_series_start(db: State<'_, Db>, id: String, date: String) -> Result<(), ApiError> {
    db.run_changing(move |s, _, touch| {
        touch.item(s, &id);
        api::set_series_start(s, &id, &date)
    })
    .await
}

/// Changes a series' rule or ends it as a one-off.
#[tauri::command(rename_all = "snake_case")]
pub async fn set_recur(
    db: State<'_, Db>,
    id: String,
    occurrence_date: String,
    recur: Option<String>,
) -> Result<(), ApiError> {
    db.run_changing(move |s, _, touch| {
        touch.item(s, &id);
        api::set_recur(s, &id, &occurrence_date, recur.as_deref())
    })
    .await
}

/// Logs an actual span.
#[tauri::command(rename_all = "snake_case")]
pub async fn set_actual(
    db: State<'_, Db>,
    item_id: String,
    date: String,
    start_min: Minutes,
    end_min: Minutes,
) -> Result<(), ApiError> {
    db.run_changing(move |s, _, touch| {
        touch.item(s, &item_id);
        api::set_actual(s, &item_id, &date, start_min, end_min)
    })
    .await
}

/// Reads an actual span.
#[tauri::command(rename_all = "snake_case")]
pub async fn get_actual(
    db: State<'_, Db>,
    item_id: String,
    date: String,
) -> Result<Option<Span>, ApiError> {
    db.run(move |s, _| api::get_actual(s, &item_id, &date))
        .await
}

/// Removes an actual.
#[tauri::command(rename_all = "snake_case")]
pub async fn clear_actual(
    db: State<'_, Db>,
    item_id: String,
    date: String,
) -> Result<bool, ApiError> {
    db.run_changing(move |s, _, touch| {
        touch.item(s, &item_id);
        api::clear_actual(s, &item_id, &date)
    })
    .await
}

/// Starts a timer; returns the actual of a timer it stopped.
#[tauri::command(rename_all = "snake_case")]
pub async fn start_timer(
    db: State<'_, Db>,
    item_id: String,
    date: String,
) -> Result<Option<StoppedTimerDto>, ApiError> {
    db.run_changing(move |s, c, touch| {
        // Starting a timer stops the one that runs, which may be on another item.
        if let Some(running) = api::running_item(s)? {
            touch.item(s, &running.id);
        }
        touch.item(s, &item_id);
        api::start_timer(s, c, &item_id, &date)
    })
    .await
}

/// Stops the timer and logs its actual.
#[tauri::command(rename_all = "snake_case")]
pub async fn stop_timer(
    db: State<'_, Db>,
    item_id: String,
) -> Result<Option<StoppedTimerDto>, ApiError> {
    db.run_changing(move |s, c, touch| {
        touch.item(s, &item_id);
        api::stop_timer(s, c, &item_id)
    })
    .await
}

/// Sets a series/item note or a day note.
#[tauri::command(rename_all = "snake_case")]
pub async fn set_note(
    db: State<'_, Db>,
    item_id: String,
    date: Option<String>,
    body: String,
) -> Result<(), ApiError> {
    db.run(move |s, _| api::set_note(s, &item_id, date.as_deref(), &body))
        .await
}

/// Reads a note.
#[tauri::command(rename_all = "snake_case")]
pub async fn get_note(
    db: State<'_, Db>,
    item_id: String,
    date: Option<String>,
) -> Result<Option<String>, ApiError> {
    db.run(move |s, _| api::get_note(s, &item_id, date.as_deref()))
        .await
}

/// Removes a note.
#[tauri::command(rename_all = "snake_case")]
pub async fn clear_note(
    db: State<'_, Db>,
    item_id: String,
    date: Option<String>,
) -> Result<bool, ApiError> {
    db.run(move |s, _| api::clear_note(s, &item_id, date.as_deref()))
        .await
}

/// The note shown for an occurrence.
#[tauri::command(rename_all = "snake_case")]
pub async fn effective_note(
    db: State<'_, Db>,
    item_id: String,
    date: String,
) -> Result<String, ApiError> {
    db.run(move |s, _| api::effective_note(s, &item_id, &date))
        .await
}

/// Copies an occurrence to another day.
#[tauri::command(rename_all = "snake_case")]
pub async fn duplicate(
    db: State<'_, Db>,
    item_id: String,
    date: String,
    target: String,
) -> Result<String, ApiError> {
    db.run_changing(move |s, _, touch| {
        touch.item(s, &item_id);
        api::duplicate(s, &item_id, &date, &target)
    })
    .await
}

/// Adds an inbox todo.
#[tauri::command(rename_all = "snake_case")]
pub async fn add_todo(db: State<'_, Db>, text: String) -> Result<String, ApiError> {
    db.run(move |s, _| api::add_todo(s, &text)).await
}

/// Adds a todo linked to an occurrence.
#[tauri::command(rename_all = "snake_case")]
pub async fn add_todo_to_block(
    db: State<'_, Db>,
    text: String,
    item_id: String,
    date: String,
) -> Result<String, ApiError> {
    db.run(move |s, _| api::add_todo_to_block(s, &text, &item_id, &date))
        .await
}

/// Adds a todo with its fields, optionally under a parent and linked.
#[tauri::command(rename_all = "snake_case")]
pub async fn add_task(
    db: State<'_, Db>,
    fields: TaskFieldsDto,
    parent_id: Option<String>,
    link: Option<TaskLinkDto>,
) -> Result<String, ApiError> {
    db.run(move |s, _| api::add_task(s, fields, parent_id.as_deref(), link))
        .await
}

/// Adds a todo from a typed line (`Write report due fri !high 1h30`),
/// optionally under a parent and linked.
#[tauri::command(rename_all = "snake_case")]
pub async fn add_task_line(
    db: State<'_, Db>,
    text: String,
    parent_id: Option<String>,
    link: Option<TaskLinkDto>,
) -> Result<AddedTaskDto, ApiError> {
    db.run(move |s, c| api::add_task_line(s, c, &text, parent_id.as_deref(), link))
        .await
}

/// Replaces a todo's text, due date, priority and estimate.
#[tauri::command(rename_all = "snake_case")]
pub async fn update_task(
    db: State<'_, Db>,
    id: String,
    fields: TaskFieldsDto,
) -> Result<(), ApiError> {
    db.run(move |s, _| api::update_task(s, &id, fields)).await
}

/// Moves a todo, with its subtree, under a parent or to the root.
#[tauri::command(rename_all = "snake_case")]
pub async fn set_todo_parent(
    db: State<'_, Db>,
    id: String,
    parent_id: Option<String>,
) -> Result<(), ApiError> {
    db.run(move |s, _| api::set_todo_parent(s, &id, parent_id.as_deref()))
        .await
}

/// All todos.
#[tauri::command(rename_all = "snake_case")]
pub async fn list_todos(db: State<'_, Db>) -> Result<Vec<TodoDto>, ApiError> {
    db.run(move |s, _| api::list_todos(s)).await
}

/// Changes a todo's text.
#[tauri::command(rename_all = "snake_case")]
pub async fn set_todo_text(db: State<'_, Db>, id: String, text: String) -> Result<(), ApiError> {
    db.run(move |s, _| api::set_todo_text(s, &id, &text)).await
}

/// Sets a todo's done flag.
#[tauri::command(rename_all = "snake_case")]
pub async fn set_todo_done(db: State<'_, Db>, id: String, done: bool) -> Result<(), ApiError> {
    db.run(move |s, c| api::set_todo_done(s, c, &id, done))
        .await
}

/// Flips a todo; returns the new done flag.
#[tauri::command(rename_all = "snake_case")]
pub async fn toggle_todo(db: State<'_, Db>, id: String) -> Result<bool, ApiError> {
    db.run(move |s, c| api::toggle_todo(s, c, &id)).await
}

/// Deletes a todo.
#[tauri::command(rename_all = "snake_case")]
pub async fn delete_todo(db: State<'_, Db>, id: String) -> Result<(), ApiError> {
    db.run(move |s, _| api::delete_todo(s, &id)).await
}

/// Deletes done todos; returns the count.
#[tauri::command(rename_all = "snake_case")]
pub async fn clear_done_todos(db: State<'_, Db>) -> Result<usize, ApiError> {
    db.run(move |s, _| api::clear_done_todos(s)).await
}

/// Links a todo to an occurrence.
#[tauri::command(rename_all = "snake_case")]
pub async fn link_todo(
    db: State<'_, Db>,
    id: String,
    item_id: String,
    date: String,
) -> Result<(), ApiError> {
    db.run(move |s, _| api::link_todo(s, &id, &item_id, &date))
        .await
}

/// Unlinks a todo.
#[tauri::command(rename_all = "snake_case")]
pub async fn unlink_todo(db: State<'_, Db>, id: String) -> Result<(), ApiError> {
    db.run(move |s, _| api::unlink_todo(s, &id)).await
}

/// Todos linked to an occurrence.
#[tauri::command(rename_all = "snake_case")]
pub async fn todos_for_occurrence(
    db: State<'_, Db>,
    item_id: String,
    date: String,
) -> Result<Vec<TodoDto>, ApiError> {
    db.run(move |s, _| api::todos_for_occurrence(s, &item_id, &date))
        .await
}

/// The sidebar todo lists as of today.
#[tauri::command(rename_all = "snake_case")]
pub async fn todo_groups(db: State<'_, Db>) -> Result<TodoGroupsDto, ApiError> {
    db.run(move |s, c| api::todo_groups(s, c)).await
}

/// The todo preferences: the "Split todos longer than" threshold.
#[tauri::command(rename_all = "snake_case")]
pub async fn todo_settings(db: State<'_, Db>) -> Result<TodoSettingsDto, ApiError> {
    db.run(|s, _| api::todo_settings(s)).await
}

/// Saves the split threshold in minutes (15 to 480), or `null` for off.
#[tauri::command(rename_all = "snake_case")]
pub async fn set_todo_split_threshold(
    db: State<'_, Db>,
    minutes: Option<u32>,
) -> Result<(), ApiError> {
    db.run(move |s, _| api::set_todo_split_threshold(s, minutes))
        .await
}

/// The fill's proposal of todos for the open blocks, as of now.
#[tauri::command(rename_all = "snake_case")]
pub async fn fill_plan(db: State<'_, Db>) -> Result<FillPlanDto, ApiError> {
    db.run(move |s, c| api::fill_plan(s, c)).await
}

/// Links the given assignments that the plan still proposes, as one undo step.
#[tauri::command(rename_all = "snake_case")]
pub async fn apply_fill(
    db: State<'_, Db>,
    assignments: Vec<AssignmentInputDto>,
) -> Result<AppliedDto, ApiError> {
    db.run(move |s, c| api::apply_fill(s, c, assignments)).await
}

/// Records "Not in this block": the fill stops offering that occurrence.
#[tauri::command(rename_all = "snake_case")]
pub async fn skip_fill(
    db: State<'_, Db>,
    todo_id: String,
    item_id: String,
    date: String,
) -> Result<(), ApiError> {
    db.run(move |s, _| api::skip_fill(s, &todo_id, &item_id, &date))
        .await
}

/// How full the block occurrences in `from..=to` are.
#[tauri::command(rename_all = "snake_case")]
pub async fn block_loads(
    db: State<'_, Db>,
    from: String,
    to: String,
) -> Result<Vec<BlockLoadDto>, ApiError> {
    db.run(move |s, c| api::block_loads(s, c, &from, &to)).await
}

/// Searches items and todos: the first [`api::SEARCH_LIMIT`] hits and the
/// total (D128).
#[tauri::command(rename_all = "snake_case")]
pub async fn search(db: State<'_, Db>, query: String) -> Result<SearchPageDto, ApiError> {
    db.run(move |s, c| api::search_page(s, c, &query, api::SEARCH_LIMIT))
        .await
}

/// Reverts the latest change.
#[tauri::command(rename_all = "snake_case")]
pub async fn undo(db: State<'_, Db>) -> Result<Option<UndoneDto>, ApiError> {
    db.run_changing(move |s, _, touch| {
        let undone = api::undo(s)?;
        if undone.is_some() {
            // Anything may have been reverted: items, fields, settings.
            touch.everything();
        }
        Ok(undone)
    })
    .await
}

/// Reverts the latest change only if it is the step `step`.
#[tauri::command(rename_all = "snake_case")]
pub async fn undo_step(db: State<'_, Db>, step: i64) -> Result<UndoneDto, ApiError> {
    db.run_changing(move |s, _, touch| {
        let undone = api::undo_step(s, step)?;
        // Anything may have been reverted: items, fields, settings.
        touch.everything();
        Ok(undone)
    })
    .await
}

/// Label of the change undo would revert.
#[tauri::command(rename_all = "snake_case")]
pub async fn next_undo_label(db: State<'_, Db>) -> Result<Option<String>, ApiError> {
    db.run(move |s, _| api::next_undo_label(s)).await
}

/// Parses a quick-add line into readings.
#[tauri::command(rename_all = "snake_case")]
pub async fn parse_readings(
    db: State<'_, Db>,
    input: String,
    selected_date: String,
) -> Result<Vec<QuickReadingDto>, ApiError> {
    db.parse_readings_async(input, selected_date).await
}

/// Creates the item a reading describes (a todo for a `/todo` reading); the
/// id comes back with the warnings of a todo.
#[tauri::command(rename_all = "snake_case")]
pub async fn quick_add(
    db: State<'_, Db>,
    reading: QuickReadingDto,
) -> Result<AddedTaskDto, ApiError> {
    db.run_host(move |s, c, h| api::quick_add(s, h, c, reading))
        .await
}

/// The slash commands of the quick-add line: built-ins, then the item types
/// of the plugins that are on and not paused.
#[tauri::command(rename_all = "snake_case")]
pub async fn slash_commands(db: State<'_, Db>) -> Result<Vec<SlashCommandDto>, ApiError> {
    Ok(api::slash_commands(db.host()))
}

/// The plugins with their manifest summary, health and last call time.
#[tauri::command(rename_all = "snake_case")]
pub async fn list_plugins(db: State<'_, Db>) -> Result<Vec<PluginDto>, ApiError> {
    Ok(api::list_plugins(db.host()))
}

/// The accumulated plugin state (what the `plugins:update` events carry).
#[tauri::command(rename_all = "snake_case")]
pub async fn plugin_state(db: State<'_, Db>) -> Result<PluginsUpdateDto, ApiError> {
    Ok(api::plugin_state(db.host()))
}

/// Installs a plugin component from an absolute file path.
#[tauri::command(rename_all = "snake_case")]
pub async fn install_plugin(
    db: State<'_, Db>,
    path: String,
) -> Result<InstalledPluginDto, ApiError> {
    // Reading and compiling the component takes a while: do it before the
    // store is locked, and lock only to put it in place.
    let loaded = db
        .run_plugins(move |h, _| api::load_plugin_file(h, &path))
        .await?;
    db.run_host(move |s, c, h| api::install_loaded(s, h, c, loaded))
        .await
}

/// Uninstalls a WASM plugin.
#[tauri::command(rename_all = "snake_case")]
pub async fn uninstall_plugin(db: State<'_, Db>, plugin: String) -> Result<(), ApiError> {
    // Looking at the plugin's files may compile one that changed on disk:
    // do it before the store is locked, as install does (D100).
    let prepared = db
        .run_plugins(move |h, _| Ok(api::prepare_uninstall_plugin(h, &plugin)))
        .await?;
    db.run_host(move |s, c, h| api::uninstall_prepared(s, h, c, prepared))
        .await
}

/// Switches a plugin off or on.
#[tauri::command(rename_all = "snake_case")]
pub async fn set_plugin_enabled(
    db: State<'_, Db>,
    plugin: String,
    enabled: bool,
) -> Result<(), ApiError> {
    db.run_host(move |s, c, h| api::set_plugin_enabled(s, h, c, &plugin, enabled))
        .await
}

/// The log of a plugin, oldest line first.
#[tauri::command(rename_all = "snake_case")]
pub async fn plugin_logs(db: State<'_, Db>, plugin: String) -> Result<Vec<LogLineDto>, ApiError> {
    api::plugin_logs(db.host(), &plugin)
}

/// The files of the plugins folder that are not running, with the reason.
#[tauri::command(rename_all = "snake_case")]
pub async fn unloaded_plugins(db: State<'_, Db>) -> Result<UnloadedListDto, ApiError> {
    Ok(api::unloaded_plugins(db.host()))
}

/// Lets a degraded or paused plugin run again.
#[tauri::command(rename_all = "snake_case")]
pub async fn re_enable_plugin(db: State<'_, Db>, plugin: String) -> Result<(), ApiError> {
    db.run_host(move |s, c, h| api::re_enable_plugin(s, h, c, &plugin))
        .await
}

/// Reports the days on screen (`from..=to`).
#[tauri::command(rename_all = "snake_case")]
pub async fn set_visible_window(
    db: State<'_, Db>,
    from: String,
    to: String,
) -> Result<(), ApiError> {
    api::set_visible_window(db.host(), db.clock(), &from, &to)
}

/// The proposals on offer.
#[tauri::command(rename_all = "snake_case")]
pub async fn list_proposals(db: State<'_, Db>) -> Result<Vec<ProposalDto>, ApiError> {
    Ok(api::list_proposals(db.host()))
}

/// Accepts a proposal; returns the new item's id and the change.
#[tauri::command(rename_all = "snake_case")]
pub async fn accept_proposal(
    db: State<'_, Db>,
    plugin: String,
    key: String,
    actual: Option<Span>,
) -> Result<AcceptedDto, ApiError> {
    db.run_host(move |s, c, h| api::accept_proposal(s, h, c, &plugin, &key, actual))
        .await
}

/// Dismisses a proposal for good.
#[tauri::command(rename_all = "snake_case")]
pub async fn dismiss_proposal(
    db: State<'_, Db>,
    plugin: String,
    key: String,
) -> Result<DismissedDto, ApiError> {
    db.run_host(move |s, c, h| api::dismiss_proposal(s, h, c, &plugin, &key))
        .await
}

/// Accepts a proposal with an edit applied.
#[tauri::command(rename_all = "snake_case")]
pub async fn edit_proposal(
    db: State<'_, Db>,
    plugin: String,
    key: String,
    edit: ItemEditDto,
    actual: Option<Span>,
) -> Result<AcceptedDto, ApiError> {
    db.run_host(move |s, c, h| api::edit_proposal(s, h, c, &plugin, &key, edit, actual))
        .await
}

/// The plugin field values of an occurrence; without a date, only the series-level values.
#[tauri::command(rename_all = "snake_case")]
pub async fn plugin_fields(
    db: State<'_, Db>,
    item_id: String,
    date: Option<String>,
) -> Result<Vec<PluginData>, ApiError> {
    db.run(move |s, _| api::plugin_fields(s, &item_id, date.as_deref()))
        .await
}

/// Writes a plugin field value, validated against the plugin's manifest.
#[tauri::command(rename_all = "snake_case")]
pub async fn set_plugin_field(
    db: State<'_, Db>,
    slot: FieldSlotDto,
    value: FieldValue,
) -> Result<(), ApiError> {
    db.run_host(move |s, c, h| api::set_plugin_field(s, h, c, &slot, value))
        .await
}

/// Removes a plugin field value (a day's, or the series-level one).
#[tauri::command(rename_all = "snake_case")]
pub async fn clear_plugin_field(db: State<'_, Db>, slot: FieldSlotDto) -> Result<(), ApiError> {
    db.run_host(move |s, c, h| api::clear_plugin_field(s, h, c, &slot))
        .await
}

/// A plugin's stored settings.
#[tauri::command(rename_all = "snake_case")]
pub async fn plugin_settings(db: State<'_, Db>, plugin: String) -> Result<Vec<Field>, ApiError> {
    db.run_host(move |s, _, h| api::plugin_settings(s, h, &plugin))
        .await
}

/// Writes a plugin setting, validated against the plugin's manifest.
#[tauri::command(rename_all = "snake_case")]
pub async fn set_plugin_setting(
    db: State<'_, Db>,
    plugin: String,
    key: String,
    value: FieldValue,
) -> Result<(), ApiError> {
    db.run_host(move |s, c, h| api::set_plugin_setting(s, h, c, &plugin, &key, value))
        .await
}

/// Clears a plugin setting, so the plugin sees the default its manifest
/// declares for it (or none).
#[tauri::command(rename_all = "snake_case")]
pub async fn clear_plugin_setting(
    db: State<'_, Db>,
    plugin: String,
    key: String,
) -> Result<(), ApiError> {
    db.run_host(move |s, c, h| api::clear_plugin_setting(s, h, c, &plugin, &key))
        .await
}

/// What a plugin command would do; the token goes to `run_command`.
#[tauri::command(rename_all = "snake_case")]
pub async fn preview_command(
    db: State<'_, Db>,
    plugin: String,
    command: String,
    target: Option<CommandTargetDto>,
) -> Result<CommandPreviewDto, ApiError> {
    db.run_host(move |s, c, h| api::preview_command(s, h, c, &plugin, &command, target))
        .await
}

/// Runs a plugin command as one undo step.
#[tauri::command(rename_all = "snake_case")]
pub async fn run_command(
    db: State<'_, Db>,
    plugin: String,
    command: String,
    target: Option<CommandTargetDto>,
    token: String,
) -> Result<CommandRunDto, ApiError> {
    db.run_host(move |s, c, h| api::run_command(s, h, c, &plugin, &command, target, &token))
        .await
}

/// The entries of a plugin collection, in the user's order.
#[tauri::command(rename_all = "snake_case")]
pub async fn list_collection_entries(
    db: State<'_, Db>,
    collection: String,
) -> Result<Vec<Entry>, ApiError> {
    db.run_host(move |s, _, h| api::list_collection_entries(s, h, &collection))
        .await
}

/// Adds an entry to a collection or replaces the entry `key`; returns it.
#[tauri::command(rename_all = "snake_case")]
pub async fn put_collection_entry(
    db: State<'_, Db>,
    collection: String,
    key: Option<String>,
    fields: Vec<Field>,
) -> Result<Entry, ApiError> {
    db.run_host(move |s, c, h| {
        api::put_collection_entry(s, h, c, &collection, key.as_deref(), fields)
    })
    .await
}

/// Deletes an entry of a collection.
#[tauri::command(rename_all = "snake_case")]
pub async fn delete_collection_entry(
    db: State<'_, Db>,
    collection: String,
    key: String,
) -> Result<(), ApiError> {
    db.run_host(move |s, c, h| api::delete_collection_entry(s, h, c, &collection, &key))
        .await
}

/// Moves an entry to place `to` (0 is first) in its collection.
#[tauri::command(rename_all = "snake_case")]
pub async fn move_collection_entry(
    db: State<'_, Db>,
    collection: String,
    key: String,
    to: usize,
) -> Result<(), ApiError> {
    db.run_host(move |s, c, h| api::move_collection_entry(s, h, c, &collection, &key, to))
        .await
}

/// The saved theme: `"light"`, `"dark"` or `"system"`.
#[tauri::command(rename_all = "snake_case")]
pub async fn get_theme(db: State<'_, Db>) -> Result<String, ApiError> {
    db.run(|s, _| api::get_theme(s)).await
}

/// Saves the theme; the next start applies it before first paint.
#[tauri::command(rename_all = "snake_case")]
pub async fn set_theme(db: State<'_, Db>, mode: String) -> Result<(), ApiError> {
    db.run(move |s, _| api::set_theme(s, &mode)).await
}

/// How many daily backups are kept (7 unless the user chose another number).
#[tauri::command(rename_all = "snake_case")]
pub async fn get_backups_kept(db: State<'_, Db>) -> Result<usize, ApiError> {
    db.run(|s, _| api::get_backups_kept(s)).await
}

/// Saves how many daily backups are kept (1 to 60); the next daily backup
/// applies it. A number outside that range is refused as `invalid`; a negative
/// or fractional one does not get that far, since `count` is a `usize` and
/// Tauri fails to deserialise it (the UI checks first and never sends one).
#[tauri::command(rename_all = "snake_case")]
pub async fn set_backups_kept(db: State<'_, Db>, count: usize) -> Result<(), ApiError> {
    db.run(move |s, _| api::set_backups_kept(s, count)).await
}

/// Whether the daily backup is made (D119): `true` until it is switched off.
#[tauri::command(rename_all = "snake_case")]
pub async fn get_daily_backup_on(db: State<'_, Db>) -> Result<bool, ApiError> {
    db.run(|s, _| api::get_daily_backup_on(s)).await
}

/// Switches the daily backup on or off (D119). Off, the app makes no daily
/// copy and deletes none; not an undo step.
#[tauri::command(rename_all = "snake_case")]
pub async fn set_daily_backup_on(db: State<'_, Db>, on: bool) -> Result<(), ApiError> {
    db.run(move |s, _| api::set_daily_backup_on(s, on)).await
}

/// The last `max_lines` lines of the app log (`logs/diurna.log`, D86), oldest
/// first, at most 500 (D120). No log file gives no lines.
#[tauri::command(rename_all = "snake_case")]
pub async fn read_log_tail(db: State<'_, Db>, max_lines: usize) -> Result<Vec<String>, ApiError> {
    db.run_plugins(move |h, _| api::read_log_tail(h, max_lines))
        .await
}

/// The database path and a default path for a backup made now.
#[tauri::command(rename_all = "snake_case")]
pub async fn data_info(
    db: State<'_, Db>,
    path: State<'_, DbPath>,
) -> Result<DataInfoDto, ApiError> {
    let path = path.0.clone();
    db.run(move |_, c| api::data_info(&path, c)).await
}

/// Writes a copy of the database to the new file `path`; resolves to the path.
#[tauri::command(rename_all = "snake_case")]
pub async fn backup_db(db: State<'_, Db>, path: String) -> Result<String, ApiError> {
    db.run(move |s, _| api::backup_db(s, &path)).await
}
