/**
 * The overhead chain as the detail panel edits it, and the presets of the
 * `core-overhead` plugin. A preset is a named pair of step lists; they are
 * kept in the plugin's `presets` setting, a `rows` value with the columns
 * `name` (text), `before` and `after` (steps):
 *
 * ```json
 * {"rows": [{"name": {"text": "gym"}, "before": {"segments": [{"label": "Pack bag", "minutes": 10}]}}]}
 * ```
 *
 * The old `text` setting of decision D27 is no longer read (D70); text in the
 * setting offers no presets.
 *
 * Pure. This module is a deliberate mirror of the Rust rules in
 * `diurna_builtin::overhead` (the columns, the plugin and extension ids) and of the SDK's limits on a rows value;
 * the step-list limits it applies live in `lib/steps.ts`. When the Rust rules
 * change, change this file and its tests with them; the backend refusing a
 * save is the safety net.
 */
import type { CellValue, Field, FieldValue, RowValue, Segment } from "./api";
import { byteLength, stepsProblem, totalMinutes } from "./steps";
import { formatDuration } from "./timeInput";

/** Id of the plugin that owns the overhead chain and the presets. */
export const OVERHEAD_PLUGIN = "core-overhead";

/** Id of its extension, which adds the `before` and `after` step lists to every item type. */
export const OVERHEAD_EXTENSION = "core-overhead/steps";

/** Key of its presets setting. */
export const PRESETS_KEY = "presets";

/** The most presets the setting holds (the SDK's limit on the rows of a field). */
export const MAX_PRESETS = 200;

/** The longest the setting may be, in bytes of its JSON form (the SDK's limit on a field value). */
export const MAX_PRESETS_BYTES = 64 * 1024;

/** A named chain of steps before and after an item. */
export interface Preset {
  /** Unique within the presets; a save under an existing name replaces it. */
  name: string;
  /** The steps before the item, the first happening first. */
  before: Segment[];
  /** The steps after the item, the first happening first. */
  after: Segment[];
}

const segmentsIn = (cell: CellValue | undefined): Segment[] => (cell && "segments" in cell ? cell.segments : []);

/**
 * The presets in the rows of the setting. Lenient, like the plugin's reading:
 * a row without a name is skipped, a cell of the wrong kind is empty, and
 * when two rows have the same name the last wins, in the place of the first.
 */
export function presetsFromRows(rows: readonly RowValue[]): Preset[] {
  const presets: Preset[] = [];
  for (const row of rows) {
    const name = row.name;
    if (!name || !("text" in name) || name.text.trim() === "") continue;
    presets.push({ name: name.text, before: segmentsIn(row.before), after: segmentsIn(row.after) });
  }
  return presets.reduce<Preset[]>(putByName, []);
}

/** The presets of a plugin's stored settings: the rows of the `presets` setting, none if it is unset or not a rows value. */
export function presetsFromSettings(settings: readonly Field[]): Preset[] {
  const value = settings.find((f) => f.key === PRESETS_KEY)?.value;
  return value && "rows" in value ? presetsFromRows(value.rows) : [];
}

/** The rows for `presets`, cells in the plugin's column order and a side without steps left out. */
export function presetRows(presets: readonly Preset[]): RowValue[] {
  return presets.map((p) => ({
    name: { text: p.name },
    ...(p.before.length > 0 ? { before: { segments: p.before } } : {}),
    ...(p.after.length > 0 ? { after: { segments: p.after } } : {}),
  }));
}

/** The value of the setting for `presets`. */
export const presetsValue = (presets: readonly Preset[]): FieldValue => ({ rows: presetRows(presets) });

/**
 * The name a preset is saved under, as the prototype normalises it: trimmed, lower case, runs of
 * whitespace turned into one dash, so every preset can be typed as a `+token` in the quick-add line.
 */
export function presetName(name: string): string {
  return name.trim().toLowerCase().replace(/\s+/g, "-");
}

/** The preset called exactly `name`, if there is one (`name` may be missing, as on a reading that selected none). */
export function findPreset(presets: readonly Preset[], name: string | null | undefined): Preset | undefined {
  return presets.find((p) => p.name === name);
}

/** `presets` with the preset at `at` (when it is at least 0) replaced by `preset`, else `preset` added at the end. */
function put(presets: readonly Preset[], at: number, preset: Preset): Preset[] {
  if (at < 0) return [...presets, preset];
  return presets.map((p, i) => (i === at ? preset : p));
}

/** `presets` with the preset of exactly `preset`'s name replaced by it, else `preset` added at the end. */
function putByName(presets: readonly Preset[], preset: Preset): Preset[] {
  return put(
    presets,
    presets.findIndex((p) => p.name === preset.name),
    preset,
  );
}

/**
 * `presets` with `preset` replacing the ones it names, or added at the end. Used for saving, where
 * `preset.name` is already normalised by {@link presetName}: every stored preset whose normalised
 * name is the same (a legacy "Gym" next to "gym") is dropped and `preset` takes the first one's
 * place, so no shadowed duplicate is left behind.
 */
export function upsertPreset(presets: readonly Preset[], preset: Preset): Preset[] {
  const same = (p: Preset) => presetName(p.name) === preset.name;
  const at = presets.findIndex(same);
  if (at < 0) return [...presets, preset];
  return presets.flatMap((p, i) => (i === at ? [preset] : same(p) ? [] : [p]));
}

/** Why `presets` cannot be saved, or `null` if they can (the step limits, the number of presets and the size of the value). */
export function presetsProblem(presets: readonly Preset[]): string | null {
  const stepsBad = presets.map((p) => stepsProblem(p.before) ?? stepsProblem(p.after)).find((p) => p !== null);
  if (stepsBad) return stepsBad;
  if (presets.length > MAX_PRESETS) return `At most ${MAX_PRESETS} presets.`;
  if (byteLength(JSON.stringify(presetsValue(presets))) > MAX_PRESETS_BYTES) {
    return `The presets take more than ${MAX_PRESETS_BYTES} bytes.`;
  }
  return null;
}

/** `gym (40m before, 40m after)`: a preset as the picker lists it. */
export function presetLabel(preset: Preset): string {
  return `${preset.name} (${formatDuration(totalMinutes(preset.before))} before, ${formatDuration(totalMinutes(preset.after))} after)`;
}
