/**
 * The {@link Api} interface (every backend command as a method) and
 * {@link createApi}, which binds it to an `invoke` function.
 *
 * The command list and argument names mirror `app/src-tauri/src/lib.rs` and
 * `commands.rs`, and are pinned by the shared fixture `contract.json`, which
 * `client.test.ts` and the Rust test `tests/app/ipc_contract/` both read.
 */
import { invoke } from "@tauri-apps/api/core";
import type { DateString, Minutes } from "../dates";
import { normalizeError } from "./error";
import type {
  Accepted,
  AddedTask,
  Applied,
  Assignment,
  BlockLoad,
  DataInfo,
  Dismissed,
  Entry,
  Field,
  FieldValue,
  FillPlan,
  InstalledPlugin,
  Item,
  ItemEdit,
  LogLine,
  NewItem,
  Occurrence,
  OccurrenceRef,
  FieldSlot,
  Plugin,
  PluginData,
  PluginsUpdate,
  Proposal,
  QuickReading,
  SlashCommand,
  CommandPreview,
  CommandRun,
  CommandTarget,
  Rule,
  Scope,
  SearchPage,
  Span,
  StoppedTimer,
  TypeChanged,
  OccurrenceEdited,
  ItemDeleted,
  Copied,
  TaskFields,
  TaskLink,
  Todo,
  TodoGroups,
  TodoSettings,
  Undone,
  UnloadedList,
} from "./types";

/**
 * Every backend command as a method. Method names are the camelCase command
 * names; arguments follow the command's argument order. Every method rejects
 * with an {@link ApiError}.
 */
export interface Api {
  // Items and occurrences
  /** Occurrences in `from..=to` with actuals (includes a day of lookback before `from`). */
  occurrences(from: DateString, to: DateString): Promise<Occurrence[]>;
  /** The item or series with `id`, or `null` if there is none. */
  getItem(id: string): Promise<Item | null>;
  /** The item that has a running timer, if any. */
  runningItem(): Promise<Item | null>;
  /** Creates an item; returns its id. */
  createItem(item: NewItem): Promise<string>;
  /** Applies `edit` to the whole item or series. */
  updateItem(id: string, edit: ItemEdit): Promise<void>;
  /** Deletes the item or series with `id`; resolves to the undo step the deletion recorded (`undo_step`, D92, D98), for the Undo button of a toast. */
  deleteItem(id: string): Promise<ItemDeleted>;
  /**
   * Edits one occurrence with a scope; resolves to the edited item id and the undo step the edit recorded (`undo_step`, D92, D98).
   * With `newDate` (scope `this` only) the occurrence is also moved to that day, in the same step (D102): a drag to another day
   * and the detail panel's date field (D104); an empty `edit` only moves it.
   */
  editOccurrence(itemId: string, date: DateString, scope: Scope, edit: ItemEdit, newDate?: DateString): Promise<OccurrenceEdited>;
  /**
   * Changes the type of one occurrence with a scope, as one undo step. Open todos of a task block
   * that is converted go back to the pool; a night is filed or unfiled by the backend (D52).
   */
  setItemType(itemId: string, date: DateString, scope: Scope, typeId: string): Promise<TypeChanged>;
  /** Skips one occurrence of a series. */
  skip(seriesId: string, date: DateString): Promise<void>;
  /** Restores a detached copy into its series; resolves to the occurrence that is back. */
  restore(detachedId: string): Promise<OccurrenceRef>;
  /** Sets (or with `null` clears) the last day of a series. */
  setUntil(id: string, until: DateString | null): Promise<void>;
  /** Moves the first day of a series. */
  setSeriesStart(id: string, date: DateString): Promise<void>;
  /** Changes a series' rule, or with `null` ends it as a one-off (`occurrenceDate` addresses the occurrence). */
  setRecur(id: string, occurrenceDate: DateString, recur: Rule | null): Promise<void>;
  /** Copies an occurrence to another day; returns the new item id. */
  duplicate(itemId: string, date: DateString, target: DateString): Promise<string>;
  /**
   * Copies the one-off items of a day (`days` 1) or a week (`days` 7, Monday to Sunday; `from` and `to` are any day of their weeks)
   * onto the day or week `to`, as one undo step (D96). Series occurrences, nights, actuals, timers, notes and todo links are not copied.
   * Refused for the same day or week, or if an item's values are refused (nothing is copied then).
   */
  copyDays(from: DateString, to: DateString, days: 1 | 7): Promise<Copied>;
  /**
   * Copies the one-off items of the days `from` to `through` (1 to 31 days) onto the same number of days starting at `to`, as one
   * undo step "Copy days" (D124); each lands `to - from` days later. The same rules of what is copied as `copyDays`. Refused for a
   * range that ends before it starts, is longer than 31 days, or a target that is the range itself or overlaps it, and if an item's
   * values are refused (nothing is copied then).
   */
  copyRange(from: DateString, through: DateString, to: DateString): Promise<Copied>;

  // Actuals and timers
  /** Logs what happened for an occurrence, in minutes from midnight of `date`. */
  setActual(itemId: string, date: DateString, startMin: Minutes, endMin: Minutes): Promise<void>;
  /** The logged span of an occurrence, if any. */
  getActual(itemId: string, date: DateString): Promise<Span | null>;
  /** Removes an actual; resolves to whether one existed. */
  clearActual(itemId: string, date: DateString): Promise<boolean>;
  /** Starts a timer; resolves to the actual of a timer it stopped, if any. */
  startTimer(itemId: string, date: DateString): Promise<StoppedTimer | null>;
  /** Stops the timer and logs its actual; resolves to that actual, if a timer was running. */
  stopTimer(itemId: string): Promise<StoppedTimer | null>;

  // Notes (`date` null addresses the series or item note)
  /** Stores a note body. */
  setNote(itemId: string, date: DateString | null, body: string): Promise<void>;
  /** The stored note, if any. */
  getNote(itemId: string, date: DateString | null): Promise<string | null>;
  /** Removes a note; resolves to whether one existed. */
  clearNote(itemId: string, date: DateString | null): Promise<boolean>;
  /** The note shown for an occurrence. */
  effectiveNote(itemId: string, date: DateString): Promise<string>;

  // Todos
  /** Adds an inbox todo; returns its id. */
  addTodo(text: string): Promise<string>;
  /** Adds a todo linked to a block; returns its id. */
  addTodoToBlock(text: string, itemId: string, date: DateString): Promise<string>;
  /**
   * Adds a todo with a due date, priority and estimate, optionally as a part of
   * `parentId` and linked to a block occurrence; returns its id. Adding an open
   * todo under a done parent reopens the done ancestors.
   */
  addTask(fields: TaskFields, parentId: string | null, link: TaskLink | null): Promise<string>;
  /**
   * Adds a todo from a typed line such as `Write report due fri !high 1h30`
   * (due date, `!high`/`!low`/`!`, an estimate; other words stay in the text),
   * optionally as a part of `parentId` and linked to a block occurrence. Returns
   * the id and any words that could not be used.
   */
  addTaskLine(text: string, parentId: string | null, link: TaskLink | null): Promise<AddedTask>;
  /** Replaces a todo's text, due date, priority and estimate; `null` fields are cleared. */
  updateTask(id: string, fields: TaskFields): Promise<void>;
  /** Moves a todo with its subtree under `parentId`, or to the root when `null`; refuses a cycle or more than 32 levels. */
  setTodoParent(id: string, parentId: string | null): Promise<void>;
  /** Every todo. */
  listTodos(): Promise<Todo[]>;
  /** Renames a todo. */
  setTodoText(id: string, text: string): Promise<void>;
  /** Marks a todo done or open. */
  setTodoDone(id: string, done: boolean): Promise<void>;
  /** Flips a todo; resolves to the new done flag. */
  toggleTodo(id: string): Promise<boolean>;
  /** Deletes a todo. */
  deleteTodo(id: string): Promise<void>;
  /** Deletes done todos; resolves to the count. */
  clearDoneTodos(): Promise<number>;
  /** Links a todo to a block. */
  linkTodo(id: string, itemId: string, date: DateString): Promise<void>;
  /** Detaches a todo from its block, back to the inbox. */
  unlinkTodo(id: string): Promise<void>;
  /** The todos linked to one occurrence. */
  todosForOccurrence(itemId: string, date: DateString): Promise<Todo[]>;
  /** The sidebar's todo lists. */
  todoGroups(): Promise<TodoGroups>;
  /** The todo preferences (the split threshold). */
  todoSettings(): Promise<TodoSettings>;
  /** Saves the "Split todos longer than" threshold: 15 to 480 minutes, or `null` for off. Not an undo step. Rejects with `invalid` for a value out of range. */
  setTodoSplitThreshold(minutes: number | null): Promise<void>;

  // The fill
  /** Proposes where the pool's todos go in the open blocks, as of now. Reads only. */
  fillPlan(): Promise<FillPlan>;
  /** Links the assignments the current plan still proposes, as one undo step; resolves to what was linked and what was left alone. Rejects with `invalid` for a malformed date. */
  applyFill(assignments: Assignment[]): Promise<Applied>;
  /** "Not in this block": the fill stops offering that occurrence to the todo. One undo step. */
  skipFill(todoId: string, itemId: string, date: DateString): Promise<void>;
  /** The load of every block occurrence in `from..=to`, open or not. */
  blockLoads(from: DateString, to: DateString): Promise<BlockLoad[]>;

  // Search, undo and quick-add
  /** The first hits (at most 200, D128) among the items and todos matching `query`, and how many there are in all. */
  search(query: string): Promise<SearchPage>;
  /** Reverts the latest change; resolves to what was reverted, or `null` if there was nothing. */
  undo(): Promise<Undone | null>;
  /**
   * Reverts the latest change only if it is `step` (the `undo_step` of the result of the change it names), so an Undo button
   * reverts that change and never a later one. Resolves to what was reverted; rejects with `undo_superseded` (nothing changed) when a later
   * change came first, `step` was undone already or there is nothing to undo.
   */
  undoStep(step: number): Promise<Undone>;
  /** Label of the change the next undo would revert. */
  nextUndoLabel(): Promise<string | null>;
  /** The readings of a quick-add line, with dates resolved against `selectedDate`. */
  parseReadings(input: string, selectedDate: DateString): Promise<QuickReading[]>;
  /** Creates the item a reading describes (a todo for a `/todo` reading); resolves to its id and the words of a todo line that could not be used (empty for an item). */
  quickAdd(reading: QuickReading): Promise<AddedTask>;
  /** The slash commands of the quick-add line: built-ins first, then the types of the plugins that are on and not paused. */
  slashCommands(): Promise<SlashCommand[]>;

  // Plugins. The backend pushes the results of recomputes as `plugins:update` events (see `listenPluginsUpdate`).
  /** Every plugin with its manifest summary, health and last call time. */
  listPlugins(): Promise<Plugin[]>;
  /** The whole current plugin state in the shape of one update: for a view that opens after the last event. */
  pluginState(): Promise<PluginsUpdate>;
  /** Lets a degraded or paused plugin run again. */
  reEnablePlugin(plugin: string): Promise<void>;
  /**
   * Installs the plugin component at the absolute file `path` into the plugins folder and runs it; a running
   * plugin of the same id is replaced. Rejects with `invalid` (and the reason) for a file that is not a valid plugin.
   */
  installPlugin(path: string): Promise<InstalledPlugin>;
  /** Removes an installed (WASM) plugin: its file, proposals and log. Its stored data stays. Built-in plugins reject with `invalid`. */
  uninstallPlugin(plugin: string): Promise<void>;
  /** Switches a plugin off or on; the choice is kept. A plugin that is off is not called. */
  setPluginEnabled(plugin: string, enabled: boolean): Promise<void>;
  /** The log of a plugin, oldest line first (the last 200): what it logged and its failed calls. */
  pluginLogs(plugin: string): Promise<LogLine[]>;
  /** The files of the plugins folder that are not running (broken, refused or duplicate), with the reason, and the folder. */
  unloadedPlugins(): Promise<UnloadedList>;
  /** Reports the days on screen (inclusive); warnings and occupancy are computed for them. */
  setVisibleWindow(from: DateString, to: DateString): Promise<void>;
  /** The proposals on offer. */
  listProposals(): Promise<Proposal[]>;
  /** Accepts a proposal: it becomes an item with `source` set to its key. With `actual`, that span is logged in the same undo step (a standing proposal becomes real when the user logs an actual). */
  acceptProposal(plugin: string, key: string, actual: Span | null): Promise<Accepted>;
  /** Dismisses a proposal for good. */
  dismissProposal(plugin: string, key: string): Promise<Dismissed>;
  /** Editing a proposal accepts it first, then applies the edit (and logs `actual`, if given). The type cannot change. */
  editProposal(plugin: string, key: string, edit: ItemEdit, actual: Span | null): Promise<Accepted>;
  /**
   * The plugin field values of an occurrence, per plugin (a day's value over
   * the series-level one). With a `null` date, only the series-level values:
   * the panel compares the two to show which values a day overrides.
   */
  pluginFields(itemId: string, date: DateString | null): Promise<PluginData[]>;
  /** Writes a plugin field value (`slot.date` null is the series-level value), validated against the plugin's manifest. */
  setPluginField(slot: FieldSlot, value: FieldValue): Promise<void>;
  /**
   * Removes a plugin field value (`slot.date` null is the series-level value); a
   * cleared day value brings the series value back. Validated like
   * `setPluginField`; clearing what is not stored is fine.
   */
  clearPluginField(slot: FieldSlot): Promise<void>;
  /** A plugin's stored settings; settings never set are absent. */
  pluginSettings(plugin: string): Promise<Field[]>;
  /** Writes a plugin setting, validated against the plugin's manifest (`core-overhead/presets` also as a presets list). */
  setPluginSetting(plugin: string, key: string, value: FieldValue): Promise<void>;
  /** Clear a plugin setting: it reads as the default the plugin declares for it (or unset) again. */
  clearPluginSetting(plugin: string, key: string): Promise<void>;

  // Collections
  /** The entries of a plugin collection in the user's order. Rejects with `not_found` for a collection no installed plugin declares. */
  listCollectionEntries(collection: string): Promise<Entry[]>;
  /**
   * Adds an entry to a collection (`key` null) or replaces the entry `key`, which keeps its place; resolves to the stored entry. Checked against the
   * collection's field definitions, its `unique` fields and the plugin's validator; a refusal is `invalid` with `problems` that name the `field` of
   * each. One undo step.
   */
  putCollectionEntry(collection: string, key: string | null, fields: Field[]): Promise<Entry>;
  /** Deletes an entry. References to it are kept and read as missing. One undo step. */
  deleteCollectionEntry(collection: string, key: string): Promise<void>;
  /** Moves an entry to place `to` (0 is first; past the end is last). One undo step. */
  moveCollectionEntry(collection: string, key: string, to: number): Promise<void>;

  // Commands
  /**
   * What the plugin's command would do, for the palette; nothing is written (D55). `target` is `{ item_id, date }` for a command on an item, `{ date }` for one
   * on a day, `null` otherwise. Rejects with `invalid` when the plugin declines (its message) or an edit would be refused.
   */
  previewCommand(plugin: string, command: string, target: CommandTarget | null): Promise<CommandPreview>;
  /**
   * Applies the command's edits as one undo step labelled with the command (D55). `token` is the preview's; if it is no longer the current one (or the
   * preview is no longer held), the plugin is asked again and the new answer is applied (`rerun`).
   */
  runCommand(plugin: string, command: string, target: CommandTarget | null, token: string): Promise<CommandRun>;

  // The app itself
  /** The saved theme mode (`"light"`, `"dark"` or `"system"`; validate it with `isThemeMode`). */
  getTheme(): Promise<string>;
  /** Saves the theme mode, which the next start applies before first paint. Rejects with `invalid` for an unknown mode. */
  setTheme(mode: string): Promise<void>;
  /** How many daily backups are kept (7 until another number is saved). */
  getBackupsKept(): Promise<number>;
  /** Saves how many daily backups are kept, 1 to 60; the next daily backup applies it. Rejects with `invalid` outside that range. */
  setBackupsKept(count: number): Promise<void>;
  /** Whether the daily backup is made (D119): `true` until it is switched off. */
  getDailyBackupOn(): Promise<boolean>;
  /** Switches the daily backup on or off. Off, the app makes no daily copy and deletes none. */
  setDailyBackupOn(on: boolean): Promise<void>;
  /** The last `maxLines` lines of the app log (`logs/diurna.log`, D86), oldest first; the backend returns at most 500. No log file gives `[]` (D120). */
  readLogTail(maxLines: number): Promise<string[]>;
  /** The database path and a default path for a backup made now. */
  dataInfo(): Promise<DataInfo>;
  /** Copies the database to the new absolute file `path` (directories are created); resolves to the path. Rejects with `invalid` if the path is relative or the file exists. */
  backupDb(path: string): Promise<string>;
}

/** The part of Tauri's `invoke` the client needs; tests inject their own. */
export type InvokeFn = (command: string, args?: Record<string, unknown>) => Promise<unknown>;

/**
 * Build an {@link Api} over any `invoke` function. Arguments are sent under
 * their snake_case backend names and rejections are normalised with
 * {@link normalizeError}. The table below follows the order of {@link Api}.
 */
export function createApi(rawInvoke: InvokeFn): Api {
  const call = async <T>(command: string, args?: Record<string, unknown>): Promise<T> => {
    try {
      return (await rawInvoke(command, args)) as T;
    } catch (error) {
      throw normalizeError(error);
    }
  };
  return {
    // Items and occurrences
    occurrences: (from, to) => call("occurrences", { from, to }),
    getItem: (id) => call("get_item", { id }),
    runningItem: () => call("running_item"),
    createItem: (item) => call("create_item", { item }),
    updateItem: (id, edit) => call("update_item", { id, edit }),
    deleteItem: (id) => call("delete_item", { id }),
    editOccurrence: (itemId, date, scope, edit, newDate) =>
      call("edit_occurrence", { item_id: itemId, date, scope, edit, ...(newDate === undefined ? {} : { new_date: newDate }) }),
    setItemType: (itemId, date, scope, typeId) =>
      call("set_item_type", { item_id: itemId, date, scope, type_id: typeId }),
    skip: (seriesId, date) => call("skip", { series_id: seriesId, date }),
    restore: (detachedId) => call("restore", { detached_id: detachedId }),
    setUntil: (id, until) => call("set_until", { id, until }),
    setSeriesStart: (id, date) => call("set_series_start", { id, date }),
    setRecur: (id, occurrenceDate, recur) =>
      call("set_recur", { id, occurrence_date: occurrenceDate, recur }),
    duplicate: (itemId, date, target) => call("duplicate", { item_id: itemId, date, target }),
    copyDays: (from, to, days) => call("copy_days", { from, to, days }),
    copyRange: (from, through, to) => call("copy_range", { from, through, to }),

    // Actuals and timers
    setActual: (itemId, date, startMin, endMin) =>
      call("set_actual", { item_id: itemId, date, start_min: startMin, end_min: endMin }),
    getActual: (itemId, date) => call("get_actual", { item_id: itemId, date }),
    clearActual: (itemId, date) => call("clear_actual", { item_id: itemId, date }),
    startTimer: (itemId, date) => call("start_timer", { item_id: itemId, date }),
    stopTimer: (itemId) => call("stop_timer", { item_id: itemId }),

    // Notes
    setNote: (itemId, date, body) => call("set_note", { item_id: itemId, date, body }),
    getNote: (itemId, date) => call("get_note", { item_id: itemId, date }),
    clearNote: (itemId, date) => call("clear_note", { item_id: itemId, date }),
    effectiveNote: (itemId, date) => call("effective_note", { item_id: itemId, date }),

    // Todos
    addTodo: (text) => call("add_todo", { text }),
    addTodoToBlock: (text, itemId, date) =>
      call("add_todo_to_block", { text, item_id: itemId, date }),
    addTask: (fields, parentId, link) => call("add_task", { fields, parent_id: parentId, link }),
    addTaskLine: (text, parentId, link) => call("add_task_line", { text, parent_id: parentId, link }),
    updateTask: (id, fields) => call("update_task", { id, fields }),
    setTodoParent: (id, parentId) => call("set_todo_parent", { id, parent_id: parentId }),
    listTodos: () => call("list_todos"),
    setTodoText: (id, text) => call("set_todo_text", { id, text }),
    setTodoDone: (id, done) => call("set_todo_done", { id, done }),
    toggleTodo: (id) => call("toggle_todo", { id }),
    deleteTodo: (id) => call("delete_todo", { id }),
    clearDoneTodos: () => call("clear_done_todos"),
    linkTodo: (id, itemId, date) => call("link_todo", { id, item_id: itemId, date }),
    unlinkTodo: (id) => call("unlink_todo", { id }),
    todosForOccurrence: (itemId, date) =>
      call("todos_for_occurrence", { item_id: itemId, date }),
    todoGroups: () => call("todo_groups"),
    todoSettings: () => call("todo_settings"),
    setTodoSplitThreshold: (minutes) => call("set_todo_split_threshold", { minutes }),

    // The fill
    fillPlan: () => call("fill_plan"),
    // Only the assignment's own keys: the backend refuses unknown fields, and the objects may be a richer view's.
    applyFill: (assignments) =>
      call("apply_fill", {
        assignments: assignments.map(({ todo_id, item_id, date, minutes, late }) => ({ todo_id, item_id, date, minutes, late })),
      }),
    skipFill: (todoId, itemId, date) => call("skip_fill", { todo_id: todoId, item_id: itemId, date }),
    blockLoads: (from, to) => call("block_loads", { from, to }),

    // Search, undo and quick-add
    search: (query) => call("search", { query }),
    undo: () => call("undo"),
    undoStep: (step) => call("undo_step", { step }),
    nextUndoLabel: () => call("next_undo_label"),
    parseReadings: (input, selectedDate) =>
      call("parse_readings", { input, selected_date: selectedDate }),
    quickAdd: (reading) => call("quick_add", { reading }),
    slashCommands: () => call("slash_commands"),

    // Plugins
    listPlugins: () => call("list_plugins"),
    pluginState: () => call("plugin_state"),
    reEnablePlugin: (plugin) => call("re_enable_plugin", { plugin }),
    installPlugin: (path) => call("install_plugin", { path }),
    uninstallPlugin: (plugin) => call("uninstall_plugin", { plugin }),
    setPluginEnabled: (plugin, enabled) => call("set_plugin_enabled", { plugin, enabled }),
    pluginLogs: (plugin) => call("plugin_logs", { plugin }),
    unloadedPlugins: () => call("unloaded_plugins"),
    setVisibleWindow: (from, to) => call("set_visible_window", { from, to }),
    listProposals: () => call("list_proposals"),
    acceptProposal: (plugin, key, actual) => call("accept_proposal", { plugin, key, actual }),
    dismissProposal: (plugin, key) => call("dismiss_proposal", { plugin, key }),
    editProposal: (plugin, key, edit, actual) => call("edit_proposal", { plugin, key, edit, actual }),
    pluginFields: (itemId, date) => call("plugin_fields", { item_id: itemId, date }),
    setPluginField: (slot, value) => call("set_plugin_field", { slot, value }),
    clearPluginField: (slot) => call("clear_plugin_field", { slot }),
    pluginSettings: (plugin) => call("plugin_settings", { plugin }),
    setPluginSetting: (plugin, key, value) => call("set_plugin_setting", { plugin, key, value }),
    clearPluginSetting: (plugin, key) => call("clear_plugin_setting", { plugin, key }),
    listCollectionEntries: (collection) => call("list_collection_entries", { collection }),
    putCollectionEntry: (collection, key, fields) => call("put_collection_entry", { collection, key, fields }),
    deleteCollectionEntry: (collection, key) => call("delete_collection_entry", { collection, key }),
    moveCollectionEntry: (collection, key, to) => call("move_collection_entry", { collection, key, to }),
    previewCommand: (plugin, command, target) => call("preview_command", { plugin, command, target }),
    runCommand: (plugin, command, target, token) => call("run_command", { plugin, command, target, token }),
    getTheme: () => call("get_theme"),
    setTheme: (mode) => call("set_theme", { mode }),
    getBackupsKept: () => call("get_backups_kept"),
    setBackupsKept: (count) => call("set_backups_kept", { count }),
    getDailyBackupOn: () => call("get_daily_backup_on"),
    setDailyBackupOn: (on) => call("set_daily_backup_on", { on }),
    readLogTail: (maxLines) => call("read_log_tail", { max_lines: maxLines }),
    dataInfo: () => call("data_info"),
    backupDb: (path) => call("backup_db", { path }),
  };
}

/** The {@link Api} bound to the real Tauri backend. */
export function createTauriApi(): Api {
  return createApi((command, args) => invoke(command, args));
}
