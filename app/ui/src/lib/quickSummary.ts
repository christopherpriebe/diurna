import type { Plugin, QuickReading, Rule, SlashCommand, TaskFields } from "./api";
import { type DateString, dayHeader } from "./dates";
import { type Preset, findPreset } from "./presets";
import { totalMinutes } from "./steps";
import { formatTimeRange } from "./time";
import { formatDuration } from "./timeInput";

/** Item type labels by full type id, as the registry knows them: the plugin manifests and the slash commands. */
export type KindLabels = ReadonlyMap<string, string>;

/** No labels known: {@link kindLabel} falls back to the type id. */
const NO_LABELS: KindLabels = new Map();

/** The label of `/todo` and of a todo reading's chip. */
export const TODO_LABEL = "Todo";

/** Repeat rules as the summary line words them. */
const REPEAT_LABELS: Readonly<Record<Rule, string>> = {
  daily: "every day",
  weekdays: "weekdays",
  weekly: "weekly",
};

/**
 * The item type labels of the registry: the item types of the plugin manifests
 * (`plugins`), then those the slash commands name (`commands`) for any type
 * the manifests do not list. The slash commands cover the built-in types
 * before the plugin list has been read.
 */
export function kindLabels(plugins: readonly Plugin[], commands: readonly SlashCommand[]): KindLabels {
  const labels = new Map<string, string>();
  for (const type of plugins.flatMap((p) => p.provides.item_types)) labels.set(type.id, type.label);
  for (const command of commands) {
    if (command.kind === "type" && command.type_id && !labels.has(command.type_id)) labels.set(command.type_id, command.label);
  }
  return labels;
}

/**
 * Human label of an item type id, from the registry's `labels`. A type the
 * registry does not know (its plugin was removed) gets the part after the `/`,
 * capitalised (`running/long_run` becomes `Long run`).
 */
export function kindLabel(typeId: string, labels: KindLabels = NO_LABELS): string {
  const known = labels.get(typeId);
  if (known) return known;
  const name = (typeId.split("/").pop() ?? typeId).replace(/[_-]+/g, " ").trim();
  return name ? name.charAt(0).toUpperCase() + name.slice(1) : typeId;
}

/** Wording of a repeat rule: `every day`, `weekdays` or `weekly`. */
export function repeatLabel(rule: Rule): string {
  return REPEAT_LABELS[rule];
}

/** The day a repeat ends as the summary words it: `Fri 23`. */
function untilLabel(until: DateString): string {
  const { weekday, day } = dayHeader(until);
  return `${weekday} ${day}`;
}

/** The pieces of an item reading's summary line. */
interface SummaryParts {
  /** What the line is about: the plugin's summary or the title; `null` when the title only repeats the type. */
  lead: string | null;
  /** The type's label, or `null` when the plugin's own summary stands in for it. */
  kind: string | null;
  /** The rest: when, repeat and its end, overhead and whether the block is open. */
  tail: string[];
}

/** The parts of a todo reading: its text and the fields the task line gave, as `Draft report · due Fri 23 · high priority · 45m`. */
function todoParts(todo: TaskFields): string[] {
  const parts = [todo.text];
  if (todo.due) {
    const { weekday, day } = dayHeader(todo.due);
    parts.push(`due ${weekday} ${day}`);
  }
  if (todo.priority && todo.priority !== "normal") parts.push(`${todo.priority} priority`);
  if (todo.estimate_min) parts.push(formatDuration(todo.estimate_min));
  return parts;
}

/** The parts of an item reading's summary line. */
function itemParts(reading: QuickReading, presets: readonly Preset[], labels: KindLabels): SummaryParts {
  const { weekday, day } = dayHeader(reading.date);
  const tail = [`${weekday} ${day}`, formatTimeRange(reading.start_min, reading.start_min + reading.dur_min, reading.date)];
  if (reading.recur) tail.push(reading.until ? `${repeatLabel(reading.recur)} until ${untilLabel(reading.until)}` : repeatLabel(reading.recur));
  if (reading.preset) {
    const preset = findPreset(presets, reading.preset);
    tail.push(preset ? `+${formatDuration(totalMinutes(preset.before) + totalMinutes(preset.after))}` : `with ${reading.preset} overhead`);
  }
  if (reading.open) tail.push("open for todos");
  // A reading a plugin's parser made starts with the plugin's own summary instead of the title and the type.
  if (reading.summary) return { lead: reading.summary, kind: null, tail };
  const kind = kindLabel(reading.type_id, labels);
  // A night called "Sleep" says so once.
  return { lead: reading.title.toLowerCase() === kind.toLowerCase() ? null : reading.title, kind, tail };
}

/** The strings of `parts` that are set, joined as the summary line is. */
const joined = (parts: readonly (string | null)[]): string => parts.filter((part): part is string => part !== null).join(" · ");

/**
 * The summary line of a reading as one string, as an option of the readings
 * list shows it: `Run · Event · Sat 17 · 7–7:50am · weekly`. The repeat part is
 * left out for a one-off. A reading that selected an overhead preset ends with
 * the design's `+25m`, the preset's total minutes before and after, looked up
 * by name in `presets`; if the preset is not in the list (not read yet, or
 * removed), the prototype's `with gym overhead` stands in. A reading a
 * plugin's parser made starts with the plugin's own `summary` instead of the
 * title and the type. A block made with `+todos` ends with "open for todos".
 * A `/todo` reading says `Todo` and the fields of the task line. No other plugin
 * chip (the sleep cost of the design) is part of it; see
 * `ROADMAP.md`. `labels` name the types.
 */
export function quickSummary(reading: QuickReading, presets: readonly Preset[] = [], labels: KindLabels = NO_LABELS): string {
  if (reading.todo) return joined([TODO_LABEL, ...todoParts(reading.todo)]);
  const { lead, kind, tail } = itemParts(reading, presets, labels);
  return joined([lead, kind, ...tail]);
}

/**
 * The summary line after the type chip: {@link quickSummary} without the
 * type's label, which the chip shows (`Gym · Tue 13 · 6–7pm`; `Mon 12 ·
 * 11:30pm–7am (Tue)` for a night called Sleep).
 */
export function quickDetails(reading: QuickReading, presets: readonly Preset[] = [], labels: KindLabels = NO_LABELS): string {
  if (reading.todo) return joined(todoParts(reading.todo));
  const { lead, tail } = itemParts(reading, presets, labels);
  return joined([lead, ...tail]);
}
