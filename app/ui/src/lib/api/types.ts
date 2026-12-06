/**
 * Wire types of the backend commands, mirroring `crates/diurna-api/src/dto.rs`.
 *
 * Dates are `"YYYY-MM-DD"` strings, times are integer minutes from local
 * midnight, instants are epoch milliseconds.
 */
import type { DateString, Minutes } from "../dates";

// Field names are the backend's snake_case ones, so values pass through
// `invoke` unchanged.

// Occurrences and items

/** A span of minutes from midnight of an item's date; `end` may exceed 1440, `start` may be negative. */
export interface Span {
  start: Minutes;
  end: Minutes;
}

/** Repeat rule of a series. */
export type Rule = "daily" | "weekdays" | "weekly";

/** Which occurrences of a series an edit applies to. */
export type Scope = "this" | "future" | "all";

/** A day of a series, identifying one occurrence. */
export interface OccurrenceRef {
  /** Id of the series the occurrence belongs to. */
  series_id: string;
  date: DateString;
}

/** One item on one day. */
export interface Occurrence {
  /** Item id (the series id for a recurring occurrence). */
  item_id: string;
  /** The date the occurrence starts on. */
  date: DateString;
  /** Display title. */
  title: string;
  /** Item type id, such as `core/event`. */
  type_id: string;
  /** Planned span in minutes from midnight of `date`; may end after 1440. */
  planned: Span;
  /** Whether the occurrence belongs to a series. */
  recurring: boolean;
  /** What actually happened, if logged. */
  actual: Span | null;
  /** For a one-off that replaced a series' occurrence. */
  detached_from: OccurrenceRef | null;
}

/** A running timer on an item. */
export interface Running {
  /** The occurrence date the timer was started on. */
  date: DateString;
  /** Start instant, epoch milliseconds. */
  since_ms: number;
}

/** A stored item or series. */
export interface Item {
  id: string;
  /** Item type id, such as `core/event`. */
  type_id: string;
  title: string;
  /** The item's date, or the first day of a series. */
  date: DateString;
  /** Planned start, minutes from midnight of `date`. */
  start_min: Minutes;
  /** Planned duration in minutes. */
  dur_min: Minutes;
  /** Repeat rule when this is a series. */
  recur: Rule | null;
  /** Last day of a series (inclusive). */
  until: DateString | null;
  /** `null` for user-created items, the proposal key otherwise. */
  source: string | null;
  /** The timer running on this item, if any. */
  running: Running | null;
  /** For a one-off that replaced a series' occurrence. */
  detached_from: OccurrenceRef | null;
}

/** A new item to create; a series when `recur` is set. */
export interface NewItem {
  type_id: string;
  title: string;
  /** The item's date, or the first day of a series. */
  date: DateString;
  /** Planned start, minutes from midnight of `date`. */
  start_min: Minutes;
  /** Planned duration in minutes. */
  dur_min: Minutes;
  recur?: Rule | null;
  until?: DateString | null;
}

/** Field changes for an existing item; omitted or `null` fields stay as they are. */
export interface ItemEdit {
  title?: string | null;
  start_min?: Minutes | null;
  dur_min?: Minutes | null;
}

/** What `setItemType` did (D65). */
export interface TypeChanged {
  /** The item that now has the new type: the item itself, or the detached copy or split-off series. */
  item_id: string;
  /** The date of the converted occurrence now; the filed date when the item was filed. */
  date: DateString;
  /** How many open todos went back to the pool because the item stopped being a task block. */
  unlinked_todos: number;
  /** The date the item was moved to when filed into or out of the night frame (D52), else `null`. */
  filed_date: DateString | null;
  /** The undo step this change recorded, for `undoStep`; `null` if it recorded none (so no Undo is offered). */
  undo_step: number | null;
}

/** What `editOccurrence` did (D92, D98). */
export interface OccurrenceEdited {
  /** The item that received the edit: a new id for `this` and `future` on a series. */
  item_id: string;
  /** The undo step this change recorded, for `undoStep`; `null` if it recorded none (so no Undo is offered). */
  undo_step: number | null;
}

/** What `deleteItem` did (D92, D98). */
export interface ItemDeleted {
  /** The undo step this change recorded, for `undoStep`; `null` if it recorded none (so no Undo is offered). */
  undo_step: number | null;
}

/** What `copyDays` or `copyRange` did (D96, D124). */
export interface Copied {
  /** How many new items the copy made; 0 if there was nothing to copy. */
  copied: number;
  /** The one undo step for all of them, for `undoStep`; `null` if nothing was copied (so no Undo is offered). */
  undo_step: number | null;
}

// Timers

/** An actual that a timer produced when it stopped. */
export interface StoppedTimer {
  /** The occurrence date the actual belongs to. */
  date: DateString;
  actual: Span;
}

// Todos

/** Where a todo is linked. */
export interface TodoLink {
  item_id: string;
  date: DateString;
}

/** How much a todo matters. */
export type Priority = "low" | "normal" | "high";

/** A todo. */
export interface Todo {
  id: string;
  text: string;
  done: boolean;
  /** The block the todo is attached to, if any. */
  link: TodoLink | null;
  /** The todo this one is a part of; `null` for a root. */
  parent_id: string | null;
  /** When it is due, if at all. */
  due: DateString | null;
  /** Its own priority; `null` inherits the parent's (normal at the root). */
  priority: Priority | null;
  /** The estimate in minutes (1 to 1440), if given. */
  estimate_min: number | null;
  /** When it was completed, in epoch milliseconds; `null` while open and for todos completed before the task fields existed. */
  done_at: number | null;
}

/** The editable fields of a todo, written together by `addTask` and `updateTask`; a `null` field is cleared. */
export interface TaskFields {
  text: string;
  due: DateString | null;
  priority: Priority | null;
  estimate_min: number | null;
}

/** A todo created from a typed line (`addTaskLine`). */
export interface AddedTask {
  id: string;
  /** Words of the line that could not be used and stayed in the text, in plain words; empty for a clean line. */
  warnings: string[];
  /** The undo step this change recorded, for `undoStep`; `null` if it recorded none (so no Undo is offered). */
  undo_step: number | null;
}

/** The block occurrence a new task is linked to: the same shape as a {@link TodoLink}. */
export type TaskLink = TodoLink;

/** The link that places a todo (its own or a covering ancestor's), with the block's title, start and end. */
export interface CoveringLink {
  item_id: string;
  date: DateString;
  block_title: string;
  /** Start of the block, minutes from midnight of the link's date. */
  block_start_min: Minutes;
  /** End of the block, minutes from midnight of the link's date (past 1440 if it runs over midnight). The link stops covering the todo once this has passed. */
  block_end_min: Minutes;
}

/** A todo with its subtree and the values that depend on the tree around it. */
export interface TodoNode {
  todo: Todo;
  /** Its children in creation order, done ones included. */
  children: TodoNode[];
  /** The earliest of its own due date and its ancestors'. */
  effective_due: DateString | null;
  /** Its own priority, else the nearest ancestor's, else normal. */
  effective_priority: Priority;
  /** The sum of the estimates of the open leaves below it; `null` if none has one. */
  parts_min: number | null;
  /** How many open leaves below it have no estimate. */
  unestimated_parts: number;
  /** The link that places it: its own, or the closest linked ancestor's. */
  covered_by: CoveringLink | null;
}

/** The todo preferences. */
export interface TodoSettings {
  /** "Split todos longer than", in minutes (15 to 480); `null` when it is off. 90 until chosen. */
  split_threshold_min: number | null;
}

/**
 * The sidebar's todo lists: one tree per root todo, placed as a whole (a child
 * covered by its parent's link is not "inbox").
 */
export interface TodoGroups {
  /** How many todos are open, at any depth. */
  open_count: number;
  /** How many todos are in done root trees (what Clear removes). */
  done_count: number;
  /** Root trees with an open leaf linked to a block on an earlier day. */
  carried_trees: TodoNode[];
  /** Root trees with a leaf still to place and nothing carried over, in fill order. */
  inbox_trees: TodoNode[];
  /** Root trees whose open leaves are all linked to a block today or later, by the earliest open leaf's day and block start. */
  scheduled_trees: TodoNode[];
  /** The five done root trees finished most recently (latest `done_at` in the tree), in creation order. */
  done_recent_trees: TodoNode[];
}

// The fill

/** A proposal to link a todo to an occurrence of an open block. Never stored until it is applied. */
export interface Assignment {
  todo_id: string;
  /** The block item (the series id for a recurring block). */
  item_id: string;
  /** The day of the occurrence. */
  date: DateString;
  /** Minutes it takes in the block: the todo's estimate. */
  minutes: number;
  /** Whether the day is after the todo's due date. */
  late: boolean;
}

/** Why the fill left a todo out: bigger than every block, no room before its due date, or no room at all. */
export type UnplacedReason = "too_big" | "no_space_before_due" | "no_space";

/** A todo with an estimate that the fill could not place. */
export interface NotPlaced {
  todo_id: string;
  reason: UnplacedReason;
}

/** How full one occurrence of a block is. */
export interface BlockLoad {
  /** The block item (the series id for a recurring block). */
  item_id: string;
  title: string;
  date: DateString;
  /** Planned start, minutes from midnight of `date`. */
  start_min: Minutes;
  /** Planned end, minutes from midnight of `date` (may pass 1440). */
  end_min: Minutes;
  /** Whether the occurrence is open for todos. */
  open: boolean;
  /** Open leaves it covers: its own linked leaves and those under linked parents. */
  linked_open: number;
  /** Done leaves it covers, counted the same way. */
  linked_done: number;
  /** The planned length. */
  planned_min: number;
  /** What is left of the planned length as of now (0 once it has ended). */
  remaining_min: number;
  /** The remaining estimate of the open todos linked to it. */
  assigned_min: number;
  /** `remaining_min - assigned_min`, never below zero. */
  free_min: number;
}

/** The fill as of now: what it proposes, what it could not place and the open blocks it looked at. */
export interface FillPlan {
  /** Proposed links, most urgent todo first. */
  assignments: Assignment[];
  /** Todos with an estimate that got no block, most urgent first. */
  unplaced: NotPlaced[];
  /** The open blocks from today to 14 days ahead that have not ended, in date and start order. */
  blocks: BlockLoad[];
}

/** What `applyFill` did with the assignments it was given. */
export interface Applied {
  /** The ones that were linked, as the current plan has them. */
  linked: Assignment[];
  /** The ones left alone because the current plan no longer proposes them. */
  skipped: Assignment[];
  /** The undo step this change recorded, for `undoStep`; `null` if it recorded none (so no Undo is offered). */
  undo_step: number | null;
}

// Search

/** A half-open character range inside a text. */
export interface TextRange {
  /** Offset of the first character. */
  start: number;
  /** Offset after the last character. */
  end: number;
}

/** A note excerpt around a match. */
export interface Snippet {
  text: string;
  /** The matching part of `text`. */
  highlight: TextRange;
}

/** What an item search hit points at. */
export type ItemHitKind =
  | { type: "one_off" }
  | { type: "series"; rule: Rule; upcoming: boolean }
  | { type: "day_note" };

/** A search hit on an item. */
export interface ItemHit {
  item_id: string;
  type_id: string;
  title: string;
  date: DateString;
  start_min: Minutes;
  dur_min: Minutes;
  kind: ItemHitKind;
  title_match: TextRange | null;
  note: Snippet | null;
  /** Whether the occurrence the hit opens has an actual. */
  has_actual: boolean;
}

/** A search hit on a todo. */
export interface TodoHit {
  todo: Todo;
  text_match: TextRange;
  block_title: string | null;
  block_start_min: Minutes | null;
  /** The texts of the todo's ancestors, root first; empty for a root. */
  path: string[];
  /** The nearest link, the todo's own or a covering ancestor's. */
  covered_by: CoveringLink | null;
}

/** One search result, tagged with `type`. */
export type SearchHit = ({ type: "item" } & ItemHit) | ({ type: "todo" } & TodoHit);

/** The answer to a search: the first hits and how many there are in all (D128). */
export interface SearchPage {
  /** The first hits (at most 200), in the order of a full search: items (upcoming ascending, then past newest first), then todos. */
  hits: SearchHit[];
  /** How many hits the query has in all; more than `hits.length` when some were left out. */
  total: number;
}

// Undo and quick-add

/** What an undo reverted. */
export interface Undone {
  id: number;
  /** Description of the reverted change, for the toast. */
  label: string;
}

/**
 * The payload of the `data:changed` event (D106): another process (the command
 * line) committed to the database.
 */
export interface DataChanged {
  /** The newest undo step at the time of the change, or `null` for an empty history. An undo that reverts this step reverts the outside change. */
  newest_step: number | null;
}

/** One reading of a quick-add line. Pass the chosen one back to `quickAdd`. */
export interface QuickReading {
  type_id: string;
  title: string;
  date: DateString;
  /** Planned start, minutes from midnight of `date`. */
  start_min: Minutes;
  /** Planned duration in minutes. */
  dur_min: Minutes;
  recur?: Rule | null;
  /** The last day of the series (`until fri`), inclusive; only with `recur`. Absent means no end. */
  until?: DateString | null;
  /** Name of the overhead preset the line selected, if any. */
  preset?: string | null;
  /** The plugin whose parser made this reading; `null` or absent for the core's. */
  plugin?: string | null;
  /** The plan fields the new item gets, of `plugin`; absent for the core's. */
  plan?: Field[];
  /** The plugin's one-line description of the reading; `null` or absent for the core's. */
  summary?: string | null;
  /** The block is created open for todos (`+todos`); only a `core/block` reading has it. Absent means not open. */
  open?: boolean;
  /** Parts of the line that were understood but not used (`+todos` on something that is not a block); absent or empty for a clean line. */
  warnings?: string[];
  /**
   * Set by `/todo`: the todo the line reads as. Then `type_id` is empty, `title` is the task line as typed after
   * the command, and `quickAdd` adds a todo and returns its id. Absent or `null` for an item.
   */
  todo?: TaskFields | null;
}

/** What a slash command makes: `type` an item of an item type, `todo` a todo (`/todo`). */
export type SlashKind = "type" | "todo";

/** One slash command of the quick-add line (`slashCommands`). */
export interface SlashCommand {
  /** The primary name, lower case, without the slash. */
  name: string;
  /** Other names that run the command: aliases and the plugin's parse keywords. */
  aliases: string[];
  /** `type` makes an item of `type_id`; `todo` adds a todo (`/todo`). */
  kind: SlashKind;
  /** The full item type id, for a `type` command. */
  type_id?: string | null;
  /** The plugin that provides the type; `null` or absent for the built-in commands. */
  plugin?: string | null;
  /** The type's label, such as `Sleep`; `Todo` for `/todo`. */
  label: string;
  /** A short description for the command list. */
  description: string;
  /** The manifest colour of the type, if it has one. */
  color?: string | null;
}

// Plugins

/** One labelled piece of time in a `segments` field value. */
export interface Segment {
  label: string;
  /** Length in minutes. */
  minutes: number;
}

/**
 * A plugin field or setting value, externally tagged by kind. `duration` is
 * in seconds; `day` is a date.
 */
export type FieldValue = CellValue | { rows: RowValue[] };

/** A value in one cell of a row: a {@link FieldValue} without `rows`. */
export type CellValue =
  | { number: number }
  | { text: string }
  | { duration: number }
  | { choice: string }
  | { choices: string[] }
  | { flag: boolean }
  | { day: DateString }
  | { time: number }
  | { segments: Segment[] }
  | { ref: string };

/** A row of a `rows` value: an object of cells keyed by column. */
export type RowValue = Record<string, CellValue>;

/** A named {@link FieldValue}. */
export interface Field {
  /** The key the plugin declares the field under. */
  key: string;
  value: FieldValue;
}

/** The phase a field value is written in. */
export type Phase = "plan" | "actual";

/** Where one plugin field value lives: the argument of `setPluginField` and `clearPluginField`. */
export interface FieldSlot {
  /** The item or series. */
  item_id: string;
  /** The occurrence a series' value is for; `null` for the series-level value. */
  date: DateString | null;
  plugin: string;
  /** The field's key. */
  key: string;
  phase: Phase;
}

/** The field values one plugin stores on an item. */
export interface PluginData {
  plugin: string;
  plan: Field[];
  actual: Field[];
}

/** `ghost`: a suggestion to accept, edit or dismiss; `standing`: becomes an item by itself. */
export type ProposalMode = "ghost" | "standing";

/** A proposal on offer. */
export interface Proposal {
  /** The proposing plugin's id. */
  plugin: string;
  /** Unique within the plugin. */
  key: string;
  /** The id the proposal has as an item in plugin contexts: the `context_id` of warnings and occupancy entries about it. */
  context_id: string;
  /** The item type it would create. */
  type_id: string;
  title: string;
  date: DateString;
  /** Planned time, minutes from midnight of `date`. */
  planned: Span;
  /** Plan field values of the item, under the proposing plugin. */
  plan: Field[];
  /** Why the plugin proposes it. */
  reason: string;
  mode: ProposalMode;
  /** True if the plugin failed since, so this is its last good proposal. */
  stale: boolean;
}

/** Identifies a proposal. */
export interface ProposalRef {
  plugin: string;
  key: string;
}

/** What changed in the proposals, by key. */
export interface ProposalDiff {
  added: Proposal[];
  /** The new value of proposals whose content or stale flag changed. */
  updated: Proposal[];
  removed: ProposalRef[];
}

/** The result of accepting (or editing) a proposal. */
export interface Accepted {
  /** The id of the item the proposal became. */
  item_id: string;
  /** The accepted proposal is in `removed`. */
  diff: ProposalDiff;
  /** The host revision this reflects; see {@link PluginsUpdate.revision}. */
  revision: number;
  /** The undo step this change recorded, for `undoStep`; `null` if it recorded none (so no Undo is offered). */
  undo_step: number | null;
}

/** The result of dismissing a proposal. */
export interface Dismissed {
  /** The dismissed proposal is in `removed`. */
  diff: ProposalDiff;
  /** The host revision this reflects; see {@link PluginsUpdate.revision}. */
  revision: number;
  /** The undo step this change recorded, for `undoStep`; `null` if it recorded none (so no Undo is offered). */
  undo_step: number | null;
}

/**
 * An item id as plugins see it, split so the UI never parses the scheme
 * (stored id, `<id>@<date>` for a series occurrence, `proposal:<plugin>:<key>`
 * for a standing proposal).
 */
export interface ItemRefFields {
  /** The raw id, as in plugin contexts. */
  context_id: string;
  /** The stored item id; `null` for a standing proposal. */
  item_id: string | null;
  /** The day of the occurrence, for an occurrence of a series. */
  occurrence_date: DateString | null;
  /** The proposal, for a standing proposal shown as an item. */
  proposal: ProposalRef | null;
}

/** How serious a warning is. */
export type Severity = "info" | "warn" | "conflict";

/** The field of an item (and the row of a `rows` field) a warning points at. */
export interface FieldRef {
  /** The key of a field the warning's plugin declares. */
  key: string;
  /** The zero-based row of a `rows` field. */
  row: number | null;
}

/** A warning of a plugin's rule about an item. */
export interface Warning extends ItemRefFields {
  plugin: string;
  /** The field (and row) of the item it points at, shown under it; `null` for the item as a whole. */
  field: FieldRef | null;
  severity: Severity;
  message: string;
  /** True if the plugin's `check` failed and this is its last good output. */
  stale: boolean;
}

/** A warning of a plugin's rule about a day (shown in the day's header). */
export interface DayWarning {
  plugin: string;
  /** The day, inside the visible window or the plugin's history ranges. */
  day: DateString;
  severity: Severity;
  message: string;
  /** True if the plugin's `check` failed and this is its last good output. */
  stale: boolean;
}

/** A warning of a plugin's rule about the plugin itself (shown in its block in Settings). */
export interface PluginWarning {
  plugin: string;
  severity: Severity;
  message: string;
  /** True if the plugin's `check` failed and this is its last good output. */
  stale: boolean;
}

/** One line of a plugin's stats. */
export interface Stat {
  label: string;
  value: string;
}

/** The stats of one plugin. */
export interface PluginStats {
  plugin: string;
  stats: Stat[];
  /** True if `summarize` failed and these are its last good lines. */
  stale: boolean;
}

/** The hooks that can be stale. */
export type StaleHook = "plan" | "check" | "summarize";

/** A plugin with stale output. */
export interface StalePlugin {
  plugin: string;
  hooks: StaleHook[];
  error: string | null;
}

/** An extension whose attachments came from its cache. */
export interface StaleTiming {
  plugin: string;
  extension: string;
  error: string | null;
}

/** A piece of time an extension attached to an item. */
export interface Attachment {
  plugin: string;
  /** `<plugin>/<extension>`. */
  extension: string;
  /** What the time is for. */
  label: string;
  /** Minutes from midnight of the item's date: negative before it, past 1440 after midnight. */
  span: Span;
  /** True if the extension failed and this comes from its cache. */
  stale: boolean;
}

/** The occupied time of one item: its plan plus the attachments. Overhead is drawn from `attachments`, never from field values. */
export interface ItemOccupancy extends ItemRefFields {
  /** The item's date; spans are in its frame. */
  date: DateString;
  /**
   * The plan the attachments were computed against. If the item was moved or
   * resized since, the UI adjusts the attachments to its current plan until
   * the next update (D24; see `followPlan`).
   */
  planned: Span;
  /**
   * The logged actual `occupied` was computed with. When it is apart from the
   * plan, the attachments were moved with it. An occurrence whose actual
   * differs is looking at an entry that is out of date.
   */
  actual: Span | null;
  /**
   * The hull of the plan and every attachment, plus the logged actual: one
   * that overlaps or touches the plan joins it, one apart from the plan
   * replaces it (and takes the attachments with it).
   */
  occupied: Span;
  attachments: Attachment[];
}

/**
 * The occupancy of every item (proposals included) of a window of days. It
 * carries its own `from` and `to`: match them against the window on screen. A
 * run that started before the window changed commits the old window, and the
 * next run replaces it.
 */
export interface Occupancy {
  from: DateString;
  to: DateString;
  items: ItemOccupancy[];
}

/** How a plugin is doing. */
export type HealthState = "healthy" | "degraded" | "paused";

/** A plugin's health; anything but healthy means its outputs are shown stale. */
export interface Health {
  state: HealthState;
  error: string | null;
  consecutive_failures: number;
}

/** The layer an item type is drawn on. */
export type Layer = "block" | "background" | "marker";

/** A phase a field is declared for. */
export type FieldPhase = "plan" | "actual" | "both";

/** Unit, bounds and step of a number field or column (the SDK's `NumberSpec`). */
export interface NumberSpec {
  unit: string | null;
  min: number | null;
  max: number | null;
  /** Valid values are `min` (or 0) plus a whole number of steps; `null` or absent for no step. */
  step?: number | null;
}

/** How a duration is written: `5:40` (`seconds`) or `45m`, `1h 20m` (`minutes`). */
export type DurationPrecision = "seconds" | "minutes";

/** Suffix, bounds (in seconds) and precision of a duration field or column (the SDK's `DurationSpec`). */
export interface DurationSpec {
  unit: string | null;
  min: number | null;
  max: number | null;
  precision?: DurationPrecision;
}

/** Presentation of a text field or column. */
export interface TextSpec {
  /** The editor offers several lines. */
  multiline: boolean;
}

/**
 * What a cell of a row holds: the field kinds without `rows` (the SDK's
 * serde shape: a unit kind is its name, the others an object with one key).
 */
export type CellKind =
  | "flag"
  | "day"
  | "time"
  | "segments"
  | { text: TextSpec }
  | { duration: DurationSpec }
  | { number: NumberSpec }
  | { choice: string[] }
  | { choices: string[] }
  /** The id of the collection the cell points into; the cell holds the key of one of its entries, picked by title. */
  | { ref: string };

/** One column of a `rows` field. */
export interface ColumnDef {
  key: string;
  label: string;
  kind: CellKind;
  /** Every row must have a value in this column. */
  required: boolean;
  help?: string | null;
  placeholder?: string | null;
  /** Prefill of a new row in the editor. */
  default?: CellValue | null;
}

/** The columns and limits of a `rows` field. */
export interface RowsSpec {
  columns: ColumnDef[];
  /** Most rows; the SDK's own limit applies if absent. */
  max_rows: number | null;
  /** Column keys whose values must differ between rows. */
  unique: string[];
}

/** What a field holds, as the manifest declares it (the SDK's serde shape). */
export type FieldKind = CellKind | { rows: RowsSpec };

/**
 * A field or setting as the plugin declares it: enough to render an empty
 * form control (kind with bounds and options, label, phase). A setting that
 * was never set has no value; the plugin applies its own default.
 */
export interface FieldDef {
  key: string;
  label: string;
  kind: FieldKind;
  /** Where the field is set; settings use `plan` (their phase is irrelevant). */
  phase: FieldPhase;
  help?: string | null;
  placeholder?: string | null;
  /** The value of a setting nobody set (settings only). */
  default?: FieldValue | null;
}

/** An item type a plugin provides. */
export interface ItemTypeInfo {
  id: string;
  label: string;
  color: string;
  layer: Layer;
  default_minutes: number;
  /** The type's own fields. */
  fields: FieldDef[];
}

/** The `applies_to` entry that stands for every item type. */
export const ALL_TYPES = "*";

/** An extension a plugin provides. */
export interface ExtensionInfo {
  id: string;
  /** Type ids it applies to, or `"*"`. */
  applies_to: string[];
  /** The fields it adds. */
  fields: FieldDef[];
}

/** Whether `ext` applies to items of `typeId`. */
export function appliesTo(ext: ExtensionInfo, typeId: string): boolean {
  return ext.applies_to.includes(ALL_TYPES) || ext.applies_to.includes(typeId);
}

/** A collection a plugin owns: a list of entries the user keeps, each with the declared fields. */
export interface CollectionDef {
  /** Full id, `<plugin>/<local>`. */
  id: string;
  label: string;
  /** The fields of an entry; their phase is ignored. */
  fields: FieldDef[];
  /** Key of the field that names an entry in lists and pickers. */
  title: string;
  /** Keys of the fields whose values must differ between entries. */
  unique: string[];
  max_entries: number;
}

/** One entry of a collection: a stable key and its field values. */
export interface Entry {
  key: string;
  fields: Field[];
}

/** What a plugin adds to the app. */
export interface Provides {
  item_types: ItemTypeInfo[];
  extensions: ExtensionInfo[];
  settings: FieldDef[];
  /** The collections it owns. */
  collections: CollectionDef[];
  /** The commands it adds to the palette. */
  commands: CommandDef[];
}

/** What a command acts on. */
export type CommandTargetKind = "none" | "item" | "day";

/** A command a plugin adds to the palette. */
export interface CommandDef {
  id: string;
  label: string;
  /** Lower case words that find the command. */
  keywords: string[];
  target: CommandTargetKind;
}

/** What a command is invoked on: an item (`item_id` and the `date` of the occurrence) or a day (`date`). A command on nothing takes `null`. */
export interface CommandTarget {
  item_id?: string | null;
  date?: DateString | null;
}

/** What `previewCommand` answers. */
export interface CommandPreview {
  /** One line for the palette. */
  summary: string;
  details: string[];
  /** How many changes it would make. */
  edits: number;
  /** Fingerprints the data the preview saw; give it to `runCommand`. Opaque. */
  token: string;
}

/** What `runCommand` did. */
export interface CommandRun {
  summary: string;
  details: string[];
  /** How many changes were made, as one undo step. */
  edits: number;
  /** True if the plugin was asked again at run (the preview's token was stale or the preview no longer held); the answer may be the same as the preview's. */
  rerun: boolean;
  /** The undo step this change recorded, for `undoStep`; `null` if it recorded none (so no Undo is offered). */
  undo_step: number | null;
}

/** A hook a plugin declares: the parts of the contract it implements. */
export type PluginHook = "timing" | "plan" | "check" | "summarize" | "parse" | "command" | "validate" | "upgrade";

/** A plugin as listed in Settings. */
export interface Plugin {
  id: string;
  name: string;
  version: string;
  /** True for plugins linked into the app. */
  builtin: boolean;
  provides: Provides;
  /** The hooks it implements, as its manifest declares them: what it provides besides item types. */
  hooks: PluginHook[];
  /** Item types its history request reads. */
  reads: string[];
  /** Other plugins' collections it reads (full ids), whether or not their owner is installed. */
  reads_collections: string[];
  permissions: string[];
  health: Health;
  /** `false` while the user has switched it off: it is not called and contributes nothing. */
  enabled: boolean;
  /** How long its latest call took, in microseconds; `null` until it has been called. */
  call_micros: number | null;
}

/** How loud a log line is. */
export type LogLevel = "debug" | "info" | "warn" | "error";

/** One line of a plugin's log: something it logged, or a call of it that failed. */
export interface LogLine {
  /** Position among all logged lines; gaps mean older lines were dropped. */
  seq: number;
  level: LogLevel;
  message: string;
  /** When it happened, epoch milliseconds; `null` if not known. */
  at_ms: number | null;
  /** For a failed call the hook (`timing`, `plan`, `check`, `summarize`); `null` for a line the plugin logged. */
  hook: string | null;
  /** True on the failure that paused the plugin. */
  paused: boolean;
}

/** The result of installing a plugin from a file. */
export interface InstalledPlugin {
  /** The plugin as listed now; it is running. */
  plugin: Plugin;
  /** The version it replaced, if that plugin was installed before. */
  replaced: string | null;
}

/** Why a file of the plugins folder is not running. */
export type UnloadedKind = "broken" | "duplicate";

/** A file in the plugins folder that is not running. */
export interface UnloadedPlugin {
  /** The file name in the plugins folder. */
  file: string;
  /** Why it is not running. */
  kind: UnloadedKind;
  /** The plugin id the file claims (a duplicate's, or a valid component the app refused); `null` if the file is not a plugin. */
  id: string | null;
  /** Why it is not running, for the user. */
  reason: string;
}

/** The files of the plugins folder that are not running, with the folder. */
export interface UnloadedList {
  /** The plugins folder, for telling the user where to delete a file; `null` if the app has none. */
  folder: string | null;
  files: UnloadedPlugin[];
}

/**
 * The payload of the `plugins:update` event, and what `pluginState` returns
 * for the whole current state. Merge it into what the UI holds:
 *
 * - `revision`: **ignore the update if it is older than the last revision the
 *   UI applied** (from an update, `pluginState`, or the result of
 *   `acceptProposal`, `editProposal` or `dismissProposal`). An event can
 *   arrive after the response of a command that happened after it was
 *   computed, and applying its proposal diff would bring back a proposal that
 *   was just accepted. When an update is dropped this way, fetch
 *   `pluginState()` to catch up on the warnings, stats and occupancy it
 *   carried.
 * - `proposals`: apply the diff to the proposals the UI holds.
 * - `warnings`, `day_warnings`, `plugin_warnings`: replace the warnings of
 *   every plugin in `checked` (also when none are listed), keep the others'.
 * - `stats`: the same for the plugins in `planned`.
 * - `stale`: replace; it is the complete list of plugins with stale output.
 * - `stale_timing`: replace.
 * - `occupancy`: replace unless `null` (this run did not read a window).
 * - `plugins`: replace the plugin list.
 */
export interface PluginsUpdate {
  /** Increases with every change the host makes; see above. */
  revision: number;
  proposals: ProposalDiff;
  planned: string[];
  checked: string[];
  warnings: Warning[];
  day_warnings: DayWarning[];
  plugin_warnings: PluginWarning[];
  stats: PluginStats[];
  stale: StalePlugin[];
  stale_timing: StaleTiming[];
  occupancy: Occupancy | null;
  plugins: Plugin[];
}

// The app itself

/** Where the data lives, and a free path for a backup made now (`data_info`). */
export interface DataInfo {
  /** The database file. */
  db_path: string;
  /** A path for a backup made now: `backups/diurna-YYYY-MM-DD-HHMM.sqlite` next to the database. */
  default_backup_path: string;
}
