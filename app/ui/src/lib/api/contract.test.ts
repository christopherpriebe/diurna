/**
 * Pins the api's types in `types.ts` and `client.ts` to the shared fixture
 * `contract.json`, whose `types`, `result`s and `args` the Rust test
 * `tests/app/ipc_contract/` checks the real commands against. Together they
 * close the loop: a DTO field renamed or retyped on either side breaks one of
 * the two tests (or `tsc`).
 *
 * Most of it is checked by the compiler, because the build runs
 * `tsc --noEmit`, which includes this file:
 *
 * - `fieldsOf<T>()` and `of<T>().fields` accept a field list or map only if it
 *   names every key of `T` and nothing else, so adding, removing or renaming a
 *   field in `types.ts` is a compile error here until it is updated, and then
 *   the vitest comparison with the fixture fails until the fixture is updated
 *   too.
 * - `Parse<"Span?">` turns a fixture type expression (the grammar is in the
 *   Rust test) into the TypeScript type it denotes (`Span | null`). Every
 *   field of every type (`string`, `number`, `boolean`, `date`, a string
 *   union, `FieldValue`, `FieldKind`, a type of the fixture, with `?` and
 *   `[]`) and every command `result` is declared next to the type it must
 *   equal, so a wrong nullability, array or type is a compile error. The
 *   Rust side holds the same expressions against the Rust types.
 * - `valuesOf<Union>()` accepts a value list only if it names each member of
 *   the union once, so the `ENUMS` below list every member of every string
 *   union of `types.ts`, and the tests hold them equal to the fixture's
 *   `enums`, which Rust checks against its own enums.
 * - `FIELD_VALUES` and `FIELD_KINDS` must have a sample of the right type for
 *   every variant of `FieldValue` and `FieldKind`; the tests hold them equal
 *   to the fixture's samples.
 */
import { describe, expect, it } from "vitest";
import type { DateString } from "../dates";
import type { Api } from "./client";
import contract from "./contract.json";
import { EVENT_TYPE_ID } from "../slashLine";
import { BLOCK_TYPE_ID, CORE_PLUGIN_ID } from "../todos";
import type {
  Accepted,
  AddedTask,
  Applied,
  Assignment,
  Attachment,
  BlockLoad,
  FillPlan,
  NotPlaced,
  DataInfo,
  Dismissed,
  ExtensionInfo,
  Field,
  FieldDef,
  InstalledPlugin,
  LogLine,
  UnloadedList,
  UnloadedPlugin,
  StalePlugin,
  StaleTiming,
  Health,
  Item,
  ItemEdit,
  CollectionDef,
  CommandDef,
  CommandPreview,
  CommandRun,
  Entry,
  ItemHitKind,
  ItemOccupancy,
  ItemTypeInfo,
  Occupancy,
  Occurrence,
  NewItem,
  OccurrenceRef,
  Plugin,
  PluginData,
  PluginStats,
  PluginsUpdate,
  Proposal,
  ProposalDiff,
  ProposalRef,
  Provides,
  QuickReading,
  SlashCommand,
  Running,
  SearchHit,
  SearchPage,
  Snippet,
  Span,
  Stat,
  StoppedTimer,
  TypeChanged,
  OccurrenceEdited,
  ItemDeleted,
  Copied,
  TextRange,
  CoveringLink,
  TaskFields,
  TaskLink,
  Todo,
  TodoGroups,
  TodoSettings,
  TodoLink,
  TodoNode,
  Undone,
  DataChanged,
  Warning,
  DayWarning,
  FieldRef,
  PluginWarning,
  DurationPrecision,
  FieldKind,
  FieldPhase,
  FieldSlot,
  FieldValue,
  HealthState,
  Layer,
  LogLevel,
  Phase,
  PluginHook,
  Priority,
  ProposalMode,
  Rule,
  Scope,
  Severity,
  SlashKind,
  StaleHook,
  UnloadedKind,
  UnplacedReason,
  CommandTargetKind,
} from "./types";
import type { ErrorCode, Problem } from "./error";

/** `true` if `X` and `Y` are the same type. */
type Equal<X, Y> = (<T>() => T extends X ? 1 : 2) extends <T>() => T extends Y ? 1 : 2 ? true : false;

/** The primitive names of the fixture's type expressions. */
interface Primitives {
  string: string;
  number: number;
  boolean: boolean;
  date: DateString;
  null: null;
  void: void;
}

/** The fixture's type names and the TypeScript types they stand for. */
interface Named {
  Span: Span;
  DataInfo: DataInfo;
  OccurrenceRef: OccurrenceRef;
  Occurrence: Occurrence;
  Running: Running;
  Item: Item;
  StoppedTimer: StoppedTimer;
  TypeChanged: TypeChanged;
  OccurrenceEdited: OccurrenceEdited;
  ItemDeleted: ItemDeleted;
  Copied: Copied;
  TodoLink: TodoLink;
  Todo: Todo;
  CoveringLink: CoveringLink;
  TodoNode: TodoNode;
  TodoGroups: TodoGroups;
  TodoSettings: TodoSettings;
  Assignment: Assignment;
  NotPlaced: NotPlaced;
  BlockLoad: BlockLoad;
  FillPlan: FillPlan;
  Applied: Applied;
  TextRange: TextRange;
  Snippet: Snippet;
  OneOffKind: Extract<ItemHitKind, { type: "one_off" }>;
  SeriesKind: Extract<ItemHitKind, { type: "series" }>;
  DayNoteKind: Extract<ItemHitKind, { type: "day_note" }>;
  SearchPage: SearchPage;
  ItemSearchHit: Extract<SearchHit, { type: "item" }>;
  TodoSearchHit: Extract<SearchHit, { type: "todo" }>;
  Undone: Undone;
  DataChanged: DataChanged;
  TaskFields: TaskFields;
  QuickReading: QuickReading;
  SlashCommand: SlashCommand;
  AddedTask: AddedTask;
  Field: Field;
  PluginData: PluginData;
  Proposal: Proposal;
  ProposalRef: ProposalRef;
  ProposalDiff: ProposalDiff;
  Accepted: Accepted;
  Dismissed: Dismissed;
  Warning: Warning;
  FieldRef: FieldRef;
  DayWarning: DayWarning;
  PluginWarning: PluginWarning;
  Stat: Stat;
  PluginStats: PluginStats;
  Attachment: Attachment;
  ItemOccupancy: ItemOccupancy;
  Occupancy: Occupancy;
  Health: Health;
  ItemTypeInfo: ItemTypeInfo;
  ExtensionInfo: ExtensionInfo;
  FieldDef: FieldDef;
  CollectionDef: CollectionDef;
  CommandDef: CommandDef;
  CommandPreview: CommandPreview;
  CommandRun: CommandRun;
  Entry: Entry;
  Provides: Provides;
  Plugin: Plugin;
  LogLine: LogLine;
  UnloadedPlugin: UnloadedPlugin;
  UnloadedList: UnloadedList;
  InstalledPlugin: InstalledPlugin;
  PluginsUpdate: PluginsUpdate;
}

/** DTOs no command can return here; leaves may name them (their fields are the fixture's `unseen`). */
interface Unseen {
  StalePlugin: StalePlugin;
  StaleTiming: StaleTiming;
  Problem: Problem;
}

/** The string unions: the fixture's `enums`. */
interface Enums {
  Rule: Rule;
  Scope: Scope;
  Priority: Priority;
  UnplacedReason: UnplacedReason;
  Phase: Phase;
  ProposalMode: ProposalMode;
  Severity: Severity;
  StaleHook: StaleHook;
  HealthState: HealthState;
  Layer: Layer;
  FieldPhase: FieldPhase;
  DurationPrecision: DurationPrecision;
  CommandTargetKind: CommandTargetKind;
  PluginHook: PluginHook;
  LogLevel: LogLevel;
  UnloadedKind: UnloadedKind;
  SlashKind: SlashKind;
  ErrorCode: ErrorCode;
}

/** The SDK's two tagged enums, which the fixture shows with one sample per variant. */
interface Variants {
  FieldValue: FieldValue;
  FieldKind: FieldKind;
}

/** Every name a type expression may use besides the primitives. */
type Everything = Named & Unseen & Enums & Variants;

/** The TypeScript type of a fixture type expression: `A`, `A|B`, `A[]` (of the whole union), and `?` for nullable. */
type Parse<S extends string> = S extends `${infer A}?`
  ? Parse<A> | null
  : S extends `${infer A}[]`
    ? Parse<A>[]
    : S extends `${infer A}|${infer B}`
      ? Parse<A> | Parse<B>
      : S extends keyof Primitives
        ? Primitives[S]
        : S extends keyof Everything
          ? Everything[S]
          : never;

/**
 * `fieldsOf<T>()([...])` returns the list unchanged if it names each key of
 * `T` at least once and no other, and fails to compile otherwise.
 */
const fieldsOf =
  <T>() =>
  <const K extends readonly (keyof T)[]>(keys: [Exclude<keyof T, K[number]>] extends [never] ? K : never): K =>
    keys;

/** Like {@link fieldsOf} for a union of values: the list must name each member once. */
const valuesOf =
  <U extends string>() =>
  <const V extends readonly U[]>(values: [Exclude<U, V[number]>] extends [never] ? V : never): V =>
    values;

/** What the fixture says about one type: its fields with their type expressions, and its tag. */
interface TypeShape {
  fields: Record<string, string>;
  tag?: readonly [string, string];
}

/** Helpers bound to a type `T` (and the name `Tag` of its discriminant, if it has one). */
const of = <T, Tag extends keyof T & string = never>() => ({
  /**
   * The type expression of every field of `T` except the tag: a field compiles
   * only if `Parse` of its expression is the field's type (an optional field may
   * be absent), and the object must name each field once and no other.
   */
  fields: <const F extends Record<Exclude<keyof T & string, Tag>, string>>(
    fields: F & {
      [K in keyof F]: K extends Exclude<keyof T, Tag> ? (Equal<Parse<F[K]>, Exclude<T[K], undefined>> extends true ? F[K] : never) : never;
    },
  ): Record<string, string> => fields,
  /** The discriminant of a variant: `field` is always `value`. */
  tag: (field: Tag, value: T[Tag] & string) => [field, value] as const,
});

const shape = (fields: Record<string, string>, tag?: readonly [string, string]): TypeShape => ({ fields, ...(tag ? { tag } : {}) });

const span = of<Span>();
const dataInfo = of<DataInfo>();
const ref = of<OccurrenceRef>();
const occ = of<Occurrence>();
const running = of<Running>();
const item = of<Item>();
const stopped = of<StoppedTimer>();
const typeChanged = of<TypeChanged>();
const occurrenceEdited = of<OccurrenceEdited>();
const itemDeleted = of<ItemDeleted>();
const copied = of<Copied>();
const link = of<TodoLink>();
const todo = of<Todo>();
const covering = of<CoveringLink>();
const node = of<TodoNode>();
const groups = of<TodoGroups>();
const todoSettings = of<TodoSettings>();
const assignment = of<Assignment>();
const notPlaced = of<NotPlaced>();
const blockLoad = of<BlockLoad>();
const fillPlan = of<FillPlan>();
const applied = of<Applied>();
const range = of<TextRange>();
const snippet = of<Snippet>();
const oneOff = of<Named["OneOffKind"], "type">();
const series = of<Named["SeriesKind"], "type">();
const dayNote = of<Named["DayNoteKind"], "type">();
const searchPage = of<SearchPage>();
const itemHit = of<Named["ItemSearchHit"], "type">();
const todoHit = of<Named["TodoSearchHit"], "type">();
const undone = of<Undone>();
const dataChanged = of<DataChanged>();
const taskFieldsType = of<TaskFields>();
const reading = of<QuickReading>();
const slashCommand = of<SlashCommand>();
const addedTask = of<AddedTask>();
const fieldType = of<Field>();
const pluginData = of<PluginData>();
const proposal = of<Proposal>();
const proposalRef = of<ProposalRef>();
const diff = of<ProposalDiff>();
const accepted = of<Accepted>();
const dismissed = of<Dismissed>();
const warning = of<Warning>();
const fieldRef = of<FieldRef>();
const dayWarning = of<DayWarning>();
const pluginWarning = of<PluginWarning>();
const stat = of<Stat>();
const pluginStats = of<PluginStats>();
const attachment = of<Attachment>();
const itemOccupancy = of<ItemOccupancy>();
const occupancy = of<Occupancy>();
const health = of<Health>();
const itemTypeInfo = of<ItemTypeInfo>();
const extensionInfo = of<ExtensionInfo>();
const fieldDef = of<FieldDef>();
const collectionDef = of<CollectionDef>();
const commandDef = of<CommandDef>();
const commandPreview = of<CommandPreview>();
const commandRun = of<CommandRun>();
const entry = of<Entry>();
const provides = of<Provides>();
const plugin = of<Plugin>();
const logLine = of<LogLine>();
const unloaded = of<UnloadedPlugin>();
const unloadedList = of<UnloadedList>();
const installed = of<InstalledPlugin>();
const update = of<PluginsUpdate>();
const stalePlugin = of<StalePlugin>();
const staleTiming = of<StaleTiming>();
const problem = of<Problem>();

/**
 * Every type of the fixture's `types` section, described from the TypeScript
 * types. The fixture is restated here rather than read from it because JSON
 * imports widen string literals to `string`, which the compile-time checks
 * cannot use; the tests below hold the two equal.
 */
const SHAPES: Record<keyof Named, TypeShape> = {
  Span: shape(span.fields({ start: "number", end: "number" })),
  DataInfo: shape(dataInfo.fields({ db_path: "string", default_backup_path: "string" })),
  OccurrenceRef: shape(ref.fields({ series_id: "string", date: "date" })),
  Occurrence: shape(occ.fields({ item_id: "string", date: "date", title: "string", type_id: "string", planned: "Span", recurring: "boolean", actual: "Span?", detached_from: "OccurrenceRef?" })),
  Running: shape(running.fields({ date: "date", since_ms: "number" })),
  Item: shape(item.fields({ id: "string", type_id: "string", title: "string", date: "date", start_min: "number", dur_min: "number", recur: "Rule?", until: "date?", source: "string?", running: "Running?", detached_from: "OccurrenceRef?" })),
  OccurrenceEdited: shape(occurrenceEdited.fields({ item_id: "string", undo_step: "number?" })),
  ItemDeleted: shape(itemDeleted.fields({ undo_step: "number?" })),
  Copied: shape(copied.fields({ copied: "number", undo_step: "number?" })),
  TypeChanged: shape(typeChanged.fields({ item_id: "string", date: "date", unlinked_todos: "number", filed_date: "date?", undo_step: "number?" })),
  StoppedTimer: shape(stopped.fields({ date: "date", actual: "Span" })),
  TodoLink: shape(link.fields({ item_id: "string", date: "date" })),
  Todo: shape(todo.fields({ id: "string", text: "string", done: "boolean", link: "TodoLink?", parent_id: "string?", due: "date?", priority: "Priority?", estimate_min: "number?", done_at: "number?" })),
  CoveringLink: shape(covering.fields({ item_id: "string", date: "date", block_title: "string", block_start_min: "number", block_end_min: "number" })),
  TodoNode: shape(node.fields({ todo: "Todo", children: "TodoNode[]", effective_due: "date?", effective_priority: "Priority", parts_min: "number?", unestimated_parts: "number", covered_by: "CoveringLink?" })),
  TodoGroups: shape(groups.fields({ open_count: "number", done_count: "number", carried_trees: "TodoNode[]", inbox_trees: "TodoNode[]", scheduled_trees: "TodoNode[]", done_recent_trees: "TodoNode[]" })),
  TodoSettings: shape(todoSettings.fields({ split_threshold_min: "number?" })),
  Assignment: shape(assignment.fields({ todo_id: "string", item_id: "string", date: "date", minutes: "number", late: "boolean" })),
  NotPlaced: shape(notPlaced.fields({ todo_id: "string", reason: "UnplacedReason" })),
  BlockLoad: shape(blockLoad.fields({ item_id: "string", title: "string", date: "date", start_min: "number", end_min: "number", open: "boolean", linked_open: "number", linked_done: "number", planned_min: "number", remaining_min: "number", assigned_min: "number", free_min: "number" })),
  FillPlan: shape(fillPlan.fields({ assignments: "Assignment[]", unplaced: "NotPlaced[]", blocks: "BlockLoad[]" })),
  Applied: shape(applied.fields({ linked: "Assignment[]", skipped: "Assignment[]", undo_step: "number?" })),
  TextRange: shape(range.fields({ start: "number", end: "number" })),
  Snippet: shape(snippet.fields({ text: "string", highlight: "TextRange" })),
  OneOffKind: shape(oneOff.fields({  }), oneOff.tag("type", "one_off")),
  SeriesKind: shape(series.fields({ rule: "Rule", upcoming: "boolean" }), series.tag("type", "series")),
  DayNoteKind: shape(dayNote.fields({  }), dayNote.tag("type", "day_note")),
  SearchPage: shape(searchPage.fields({ hits: "ItemSearchHit|TodoSearchHit[]", total: "number" })),
  ItemSearchHit: shape(itemHit.fields({ item_id: "string", type_id: "string", title: "string", date: "date", start_min: "number", dur_min: "number", kind: "OneOffKind|SeriesKind|DayNoteKind", title_match: "TextRange?", note: "Snippet?", has_actual: "boolean" }), itemHit.tag("type", "item")),
  TodoSearchHit: shape(todoHit.fields({ todo: "Todo", text_match: "TextRange", block_title: "string?", block_start_min: "number?", path: "string[]", covered_by: "CoveringLink?" }), todoHit.tag("type", "todo")),
  Undone: shape(undone.fields({ id: "number", label: "string" })),
  DataChanged: shape(dataChanged.fields({ newest_step: "number?" })),
  TaskFields: shape(taskFieldsType.fields({ text: "string", due: "date?", priority: "Priority?", estimate_min: "number?" })),
  QuickReading: shape(reading.fields({ type_id: "string", title: "string", date: "date", start_min: "number", dur_min: "number", recur: "Rule?", until: "date?", preset: "string?", plugin: "string?", plan: "Field[]", summary: "string?", open: "boolean", warnings: "string[]", todo: "TaskFields?" })),
  SlashCommand: shape(slashCommand.fields({ name: "string", aliases: "string[]", kind: "SlashKind", type_id: "string?", plugin: "string?", label: "string", description: "string", color: "string?" })),
  AddedTask: shape(addedTask.fields({ id: "string", warnings: "string[]", undo_step: "number?" })),
  Field: shape(fieldType.fields({ key: "string", value: "FieldValue" })),
  Entry: shape(entry.fields({ key: "string", fields: "Field[]" })),
  PluginData: shape(pluginData.fields({ plugin: "string", plan: "Field[]", actual: "Field[]" })),
  Proposal: shape(proposal.fields({ plugin: "string", key: "string", context_id: "string", type_id: "string", title: "string", date: "date", planned: "Span", plan: "Field[]", reason: "string", mode: "ProposalMode", stale: "boolean" })),
  ProposalRef: shape(proposalRef.fields({ plugin: "string", key: "string" })),
  ProposalDiff: shape(diff.fields({ added: "Proposal[]", updated: "Proposal[]", removed: "ProposalRef[]" })),
  Accepted: shape(accepted.fields({ item_id: "string", diff: "ProposalDiff", revision: "number", undo_step: "number?" })),
  Dismissed: shape(dismissed.fields({ diff: "ProposalDiff", revision: "number", undo_step: "number?" })),
  Warning: shape(warning.fields({ plugin: "string", context_id: "string", item_id: "string?", occurrence_date: "date?", proposal: "ProposalRef?", field: "FieldRef?", severity: "Severity", message: "string", stale: "boolean" })),
  FieldRef: shape(fieldRef.fields({ key: "string", row: "number?" })),
  DayWarning: shape(dayWarning.fields({ plugin: "string", day: "date", severity: "Severity", message: "string", stale: "boolean" })),
  PluginWarning: shape(pluginWarning.fields({ plugin: "string", severity: "Severity", message: "string", stale: "boolean" })),
  Stat: shape(stat.fields({ label: "string", value: "string" })),
  PluginStats: shape(pluginStats.fields({ plugin: "string", stats: "Stat[]", stale: "boolean" })),
  Attachment: shape(attachment.fields({ plugin: "string", extension: "string", label: "string", span: "Span", stale: "boolean" })),
  ItemOccupancy: shape(itemOccupancy.fields({ context_id: "string", item_id: "string?", occurrence_date: "date?", proposal: "ProposalRef?", date: "date", planned: "Span", actual: "Span?", occupied: "Span", attachments: "Attachment[]" })),
  Occupancy: shape(occupancy.fields({ from: "date", to: "date", items: "ItemOccupancy[]" })),
  Health: shape(health.fields({ state: "HealthState", error: "string?", consecutive_failures: "number" })),
  FieldDef: shape(fieldDef.fields({ key: "string", label: "string", kind: "FieldKind", phase: "FieldPhase", help: "string?", placeholder: "string?", default: "FieldValue?" })),
  ItemTypeInfo: shape(itemTypeInfo.fields({ id: "string", label: "string", color: "string", layer: "Layer", default_minutes: "number", fields: "FieldDef[]" })),
  ExtensionInfo: shape(extensionInfo.fields({ id: "string", applies_to: "string[]", fields: "FieldDef[]" })),
  CollectionDef: shape(collectionDef.fields({ id: "string", label: "string", fields: "FieldDef[]", title: "string", unique: "string[]", max_entries: "number" })),
  CommandDef: shape(commandDef.fields({ id: "string", label: "string", keywords: "string[]", target: "CommandTargetKind" })),
  CommandPreview: shape(commandPreview.fields({ summary: "string", details: "string[]", edits: "number", token: "string" })),
  CommandRun: shape(commandRun.fields({ summary: "string", details: "string[]", edits: "number", rerun: "boolean", undo_step: "number?" })),
  Provides: shape(provides.fields({ item_types: "ItemTypeInfo[]", extensions: "ExtensionInfo[]", settings: "FieldDef[]", collections: "CollectionDef[]", commands: "CommandDef[]" })),
  LogLine: shape(logLine.fields({ seq: "number", level: "LogLevel", message: "string", at_ms: "number?", hook: "string?", paused: "boolean" })),
  UnloadedPlugin: shape(unloaded.fields({ file: "string", kind: "UnloadedKind", id: "string?", reason: "string" })),
  UnloadedList: shape(unloadedList.fields({ folder: "string?", files: "UnloadedPlugin[]" })),
  Plugin: shape(plugin.fields({ id: "string", name: "string", version: "string", builtin: "boolean", provides: "Provides", hooks: "PluginHook[]", reads: "string[]", reads_collections: "string[]", permissions: "string[]", health: "Health", enabled: "boolean", call_micros: "number?" })),
  InstalledPlugin: shape(installed.fields({ plugin: "Plugin", replaced: "string?" })),
  PluginsUpdate: shape(update.fields({ revision: "number", proposals: "ProposalDiff", planned: "string[]", checked: "string[]", warnings: "Warning[]", day_warnings: "DayWarning[]", plugin_warnings: "PluginWarning[]", stats: "PluginStats[]", stale: "StalePlugin[]", stale_timing: "StaleTiming[]", occupancy: "Occupancy?", plugins: "Plugin[]" })),
};

/** The fixture's `unseen` types, which no command can return here. */
const UNSEEN_SHAPES: Record<keyof Unseen, TypeShape> = {
  StalePlugin: shape(stalePlugin.fields({ plugin: "string", hooks: "StaleHook[]", error: "string?" })),
  StaleTiming: shape(staleTiming.fields({ plugin: "string", extension: "string", error: "string?" })),
  Problem: shape(problem.fields({ row: "number?", column: "string?", field: "string?", message: "string" })),
};

/** The values of every string union of `types.ts`, each member once (checked by `valuesOf`). */
const ENUMS = {
  Rule: valuesOf<Rule>()(["daily", "weekdays", "weekly"]),
  Scope: valuesOf<Scope>()(["this", "future", "all"]),
  Priority: valuesOf<Priority>()(["low", "normal", "high"]),
  UnplacedReason: valuesOf<UnplacedReason>()(["too_big", "no_space_before_due", "no_space"]),
  Phase: valuesOf<Phase>()(["plan", "actual"]),
  ProposalMode: valuesOf<ProposalMode>()(["ghost", "standing"]),
  Severity: valuesOf<Severity>()(["info", "warn", "conflict"]),
  StaleHook: valuesOf<StaleHook>()(["plan", "check", "summarize"]),
  HealthState: valuesOf<HealthState>()(["healthy", "degraded", "paused"]),
  Layer: valuesOf<Layer>()(["block", "background", "marker"]),
  FieldPhase: valuesOf<FieldPhase>()(["plan", "actual", "both"]),
  DurationPrecision: valuesOf<DurationPrecision>()(["seconds", "minutes"]),
  CommandTargetKind: valuesOf<CommandTargetKind>()(["none", "item", "day"]),
  PluginHook: valuesOf<PluginHook>()(["timing", "plan", "check", "summarize", "parse", "command", "validate", "upgrade"]),
  LogLevel: valuesOf<LogLevel>()(["debug", "info", "warn", "error"]),
  UnloadedKind: valuesOf<UnloadedKind>()(["broken", "duplicate"]),
  SlashKind: valuesOf<SlashKind>()(["type", "todo"]),
  ErrorCode: valuesOf<ErrorCode>()(["not_found", "not_an_occurrence", "invalid", "undo_failed", "undo_superseded", "internal"]),
} as const satisfies { [K in keyof Enums]: readonly Enums[K][] };

/** The names of the variants of a tagged enum: a unit variant is a string, any other an object with one key. */
type VariantName<U> = U extends string ? U : U extends object ? keyof U & string : never;
/** The members of the tagged enum `U` named `K`. */
type VariantOf<U, K extends string> = Extract<U, K | Record<K, unknown>>;

/** One sample per variant of `FieldValue`; a variant without a sample, or a sample of the wrong shape, does not compile. */
const FIELD_VALUES: { [K in VariantName<FieldValue>]: VariantOf<FieldValue, K> } = {
  number: { number: 8.5 },
  text: { text: "Budget" },
  duration: { duration: 340 },
  choice: { choice: "easy" },
  choices: { choices: ["a", "b"] },
  flag: { flag: true },
  day: { day: "2026-10-20" },
  time: { time: 1320 },
  segments: { segments: [{ label: "Pack bag", minutes: 10 }] },
  ref: { ref: "e1" },
  rows: { rows: [{ name: { text: "x" } }] },
};

/** One sample per variant of `FieldKind`, like {@link FIELD_VALUES}. */
const FIELD_KINDS: { [K in VariantName<FieldKind>]: VariantOf<FieldKind, K> } = {
  number: { number: { unit: "km", min: 0.5, max: 10.5, step: 0.5 } },
  text: { text: { multiline: true } },
  duration: { duration: { unit: "/km", min: 120, max: 1200, precision: "minutes" } },
  choice: { choice: ["a", "b"] },
  choices: { choices: ["a", "b"] },
  flag: "flag",
  day: "day",
  time: "time",
  segments: "segments",
  ref: { ref: "lists/items" },
  rows: {
    rows: {
      columns: [{ key: "name", label: "Name", kind: { text: { multiline: false } }, required: true, help: null, placeholder: null, default: null }],
      max_rows: 5,
      unique: ["name"],
    },
  },
};

/**
 * The result type of every `Api` method; the type check below proves each
 * equals what the method resolves to. Restated from the fixture because JSON
 * imports widen string literals; the tests below hold the two equal.
 */
const RESULTS = {
  occurrences: "Occurrence[]",
  getItem: "Item?",
  runningItem: "Item?",
  createItem: "string",
  updateItem: "void",
  deleteItem: "ItemDeleted",
  editOccurrence: "OccurrenceEdited",
  setItemType: "TypeChanged",
  skip: "void",
  restore: "OccurrenceRef",
  setUntil: "void",
  setSeriesStart: "void",
  setRecur: "void",
  duplicate: "string",
  copyDays: "Copied",
  copyRange: "Copied",
  setActual: "void",
  getActual: "Span?",
  clearActual: "boolean",
  startTimer: "StoppedTimer?",
  stopTimer: "StoppedTimer?",
  setNote: "void",
  getNote: "string?",
  clearNote: "boolean",
  effectiveNote: "string",
  addTodo: "string",
  addTodoToBlock: "string",
  addTask: "string",
  addTaskLine: "AddedTask",
  updateTask: "void",
  setTodoParent: "void",
  listTodos: "Todo[]",
  setTodoText: "void",
  setTodoDone: "void",
  toggleTodo: "boolean",
  deleteTodo: "void",
  clearDoneTodos: "number",
  linkTodo: "void",
  unlinkTodo: "void",
  todosForOccurrence: "Todo[]",
  todoGroups: "TodoGroups",
  todoSettings: "TodoSettings",
  setTodoSplitThreshold: "void",
  fillPlan: "FillPlan",
  applyFill: "Applied",
  skipFill: "void",
  blockLoads: "BlockLoad[]",
  search: "SearchPage",
  undo: "Undone?",
  undoStep: "Undone",
  nextUndoLabel: "string?",
  parseReadings: "QuickReading[]",
  quickAdd: "AddedTask",
  slashCommands: "SlashCommand[]",
  listPlugins: "Plugin[]",
  pluginState: "PluginsUpdate",
  reEnablePlugin: "void",
  installPlugin: "InstalledPlugin",
  uninstallPlugin: "void",
  setPluginEnabled: "void",
  pluginLogs: "LogLine[]",
  unloadedPlugins: "UnloadedList",
  setVisibleWindow: "void",
  listProposals: "Proposal[]",
  acceptProposal: "Accepted",
  dismissProposal: "Dismissed",
  editProposal: "Accepted",
  pluginFields: "PluginData[]",
  setPluginField: "void",
  clearPluginField: "void",
  pluginSettings: "Field[]",
  setPluginSetting: "void",
  clearPluginSetting: "void",
  listCollectionEntries: "Entry[]",
  putCollectionEntry: "Entry",
  deleteCollectionEntry: "void",
  moveCollectionEntry: "void",
  previewCommand: "CommandPreview",
  runCommand: "CommandRun",
  getTheme: "string",
  setTheme: "void",
  getBackupsKept: "number",
  setBackupsKept: "void",
  getDailyBackupOn: "boolean",
  setDailyBackupOn: "void",
  readLogTail: "string[]",
  dataInfo: "DataInfo",
  backupDb: "string",
} as const satisfies Record<keyof Api, string>;

/** For each `Api` method: does `Parse` of its declared result equal what the method resolves to? */
type ResultsMatch = {
  [M in keyof Api]: Api[M] extends (...args: never[]) => infer R ? Equal<Parse<(typeof RESULTS)[M]>, Awaited<R>> : false;
};
/** Fails to compile (some entry is `false`) if a declared result differs from the method's. */
const resultsProof = {} as ResultsMatch satisfies Record<keyof Api, true>;

/** The fields of the input types, which the fixture's arguments must carry in full. */
const INPUTS = {
  NewItem: fieldsOf<NewItem>()(["type_id", "title", "date", "start_min", "dur_min", "recur", "until"]),
  ItemEdit: fieldsOf<ItemEdit>()(["title", "start_min", "dur_min"]),
  TaskFields: fieldsOf<TaskFields>()(["text", "due", "priority", "estimate_min"]),
  TaskLink: fieldsOf<TaskLink>()(["item_id", "date"]),
  Assignment: fieldsOf<Assignment>()(["todo_id", "item_id", "date", "minutes", "late"]),
  FieldSlot: fieldsOf<FieldSlot>()(["item_id", "date", "plugin", "key", "phase"]),
  QuickReading: fieldsOf<QuickReading>()(["type_id", "title", "date", "start_min", "dur_min", "recur", "until", "preset", "plugin", "plan", "summary", "open", "warnings", "todo"]),
};

/** The discriminants of the tagged unions; the fixture must have a tagged type for each. */
const TAGS = {
  ItemHitKind: valuesOf<ItemHitKind["type"]>()(["one_off", "series", "day_note"]),
  SearchHit: valuesOf<SearchHit["type"]>()(["item", "todo"]),
};

type FixtureType = { fields: Record<string, string>; tag?: string[] };
const fixtureTypes = contract.types as Record<string, FixtureType>;
const fixtureUnseen = contract.unseen as Record<string, FixtureType>;
const commands = contract.commands as { method: keyof Api; command: string; args?: Record<string, unknown>; result: string }[];

/** The argument object `name` of the command `method`, as the fixture has it. */
const argOf = (method: keyof Api, name: string) => {
  const value = commands.find((c) => c.method === method)?.args?.[name];
  expect(value, `${method}.${name}`).toBeTypeOf("object");
  return value as Record<string, unknown>;
};
const sortedKeys = (o: object) => Object.keys(o).sort();

/** The tag values of the fixture types named in the type expression `expr`. */
const tagValues = (expr: string) =>
  expr
    .replace(/\?$/, "")
    .replace(/\[\]$/, "")
    .split("|")
    .map((name) => fixtureTypes[name]?.tag?.[1])
    .sort();

describe("api types", () => {
  it("fixture types are exactly the TypeScript types", () => {
    expect(Object.keys(fixtureTypes).sort()).toEqual(Object.keys(SHAPES).sort());
  });

  it.each(Object.entries(SHAPES))("%s has the fixture's fields (with their types) and tag", (name, expected) => {
    expect(fixtureTypes[name]).toEqual(expected);
  });

  it("DTOs no command can return have the fixture's fields and types", () => {
    expect(fixtureUnseen).toEqual(UNSEEN_SHAPES);
  });

  it("every command has the result the TypeScript method resolves to", () => {
    // The pins in `resultsProof` are checked by `tsc` (`npm run build` and
    // `npm test`), not by vitest; this only keeps the constant in use.
    expect(resultsProof).toBeDefined();
    expect(Object.fromEntries(commands.map((c) => [c.method, c.result]))).toEqual(RESULTS);
  });

  it("the fixture's arguments carry every field of the input types", () => {
    expect(sortedKeys(argOf("createItem", "item"))).toEqual([...INPUTS.NewItem].sort());
    expect(sortedKeys(argOf("updateItem", "edit"))).toEqual([...INPUTS.ItemEdit].sort());
    expect(sortedKeys(argOf("editOccurrence", "edit"))).toEqual([...INPUTS.ItemEdit].sort());
    expect(sortedKeys(argOf("quickAdd", "reading"))).toEqual([...INPUTS.QuickReading].sort());
    expect(sortedKeys(argOf("addTask", "fields"))).toEqual([...INPUTS.TaskFields].sort());
    expect(sortedKeys(argOf("addTaskLine", "link"))).toEqual([...INPUTS.TaskLink].sort());
    expect(sortedKeys(argOf("updateTask", "fields"))).toEqual([...INPUTS.TaskFields].sort());
    expect(sortedKeys(argOf("addTask", "link"))).toEqual([...INPUTS.TaskLink].sort());
    const assignments = commands.find((c) => c.method === "applyFill")?.args?.assignments as object[];
    expect(sortedKeys(assignments[0] ?? {})).toEqual([...INPUTS.Assignment].sort());
  });

  it("the fixture's slot argument carries every field of FieldSlot", () => {
    for (const method of ["setPluginField", "clearPluginField"] as const) {
      expect(sortedKeys(argOf(method, "slot"))).toEqual([...INPUTS.FieldSlot].sort());
    }
  });

  it("the fixture has a tagged type for every variant of ItemHitKind and SearchHit", () => {
    expect(tagValues(fixtureTypes.ItemSearchHit?.fields.kind ?? "")).toEqual([...TAGS.ItemHitKind].sort());
    expect(tagValues(fixtureTypes.SearchPage?.fields.hits ?? "")).toEqual([...TAGS.SearchHit].sort());
  });

  it("every type named by a field or a result exists", () => {
    const named = (expr: string) => expr.replace(/\?$/, "").replace(/\[\]$/, "").split("|");
    const primitives = ["string", "number", "boolean", "null", "void", "date"];
    const known = new Set([...primitives, ...Object.keys(fixtureTypes), ...Object.keys(fixtureUnseen), ...Object.keys(ENUMS), "FieldValue", "FieldKind"]);
    const exprs = [...Object.values({ ...fixtureTypes, ...fixtureUnseen }).flatMap((t) => Object.values(t.fields)), ...commands.map((c) => c.result)];
    for (const expr of exprs) for (const n of named(expr)) expect(known, expr).toContain(n);
  });

  it("every nullable or array field the harness cannot fill is a field of that kind", () => {
    const all = { ...fixtureTypes, ...fixtureUnseen };
    for (const key of Object.keys(contract.uncovered)) {
      const [type, field] = key.split(".");
      const expr = all[type ?? ""]?.fields[field ?? ""];
      expect(expr, key).toBeDefined();
      expect(/\?$|\[\]\??$/.test(expr ?? ""), key).toBe(true);
    }
  });
});

describe("built-in ids", () => {
  it("the UI's copies are the ids the fixture pins to diurna_core::builtin", () => {
    expect(contract.builtin_ids.core_plugin).toBe(CORE_PLUGIN_ID);
    expect(contract.builtin_ids.event_type).toBe(EVENT_TYPE_ID);
    expect(contract.builtin_ids.block_type).toBe(BLOCK_TYPE_ID);
  });

  it("the sleep ids are the plugin id and the night type under it", () => {
    expect(contract.builtin_ids.sleep_night_type).toBe(`${contract.builtin_ids.sleep_plugin}/night`);
  });
});

describe("string unions and tagged enums", () => {
  it("the fixture lists exactly the unions, with the members of each", () => {
    // The members are compared in the order Rust lists its variants.
    expect(contract.enums).toEqual(ENUMS);
  });

  it("every union is the type of some field, or says why not in enum_uses", () => {
    const names = (expr: string) => expr.replace(/\?$/, "").replace(/\[\]$/, "").split("|");
    const used = new Set(Object.values({ ...fixtureTypes, ...fixtureUnseen }).flatMap((t) => Object.values(t.fields).flatMap(names)));
    const uses = Object.keys(contract.enum_uses);
    for (const name of Object.keys(ENUMS)) expect(used.has(name) !== uses.includes(name), name).toBe(true);
    for (const name of uses) expect(Object.keys(ENUMS), name).toContain(name);
  });

  it("the fixture has one sample for every FieldValue and FieldKind variant", () => {
    expect(contract.field_values).toEqual(FIELD_VALUES);
    expect(contract.field_kinds).toEqual(FIELD_KINDS);
  });
});
