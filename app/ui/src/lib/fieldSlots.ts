/**
 * Which plugin fields apply to an item and how the plan/actual grid lays them
 * out: the {@link FieldSlot}s of an item type, their order, the warnings that
 * point at them and the {@link FieldRow} of a slot with its plan and actual
 * values. Pure; `components/PlanActualGrid` draws it and `state/detail` writes it.
 * What a kind is lives in `fieldKinds`, how a value is typed and checked in
 * `fieldInput`.
 */
import { OVERHEAD_EXTENSION, OVERHEAD_PLUGIN } from "./presets";
import { fieldDiff } from "./fieldInput";
import { isRows, isSegments } from "./fieldKinds";
import { type Field, type FieldDef, type FieldValue, type Phase, type Plugin, type PluginData, type Warning, appliesTo } from "./api";

/** A field that applies to the shown item, with the plugin that declares it. */
export interface FieldSlot {
  /** Id of the declaring plugin; values are stored under it. */
  plugin: string;
  /** Display name of that plugin. */
  pluginName: string;
  /** The field as the manifest declares it. */
  def: FieldDef;
  /** The extension that adds the field, or `null` for the item type's own field. */
  extension: string | null;
}

/**
 * Every field that applies to an item of `typeId`: the type's own fields (of
 * the plugin that declares the type) and the fields of each extension whose
 * `applies_to` is `*` or names the type, in manifest order.
 */
export function applicableFields(plugins: readonly Plugin[], typeId: string): FieldSlot[] {
  const out: FieldSlot[] = [];
  const seen = new Set<string>();
  const add = (plugin: Plugin, def: FieldDef, extension: string | null) => {
    const id = `${plugin.id}\u0000${def.key}`;
    if (seen.has(id)) return;
    seen.add(id);
    out.push({ plugin: plugin.id, pluginName: plugin.name, def, extension });
  };
  for (const plugin of plugins) {
    for (const type of plugin.provides.item_types) {
      if (type.id === typeId) for (const def of type.fields) add(plugin, def, null);
    }
    for (const extension of plugin.provides.extensions) {
      if (!appliesTo(extension, typeId)) continue;
      for (const def of extension.fields) add(plugin, def, extension.id);
    }
  }
  return out;
}


/** Whether a field is one of the overhead chain's step lists: the `steps` extension of `core-overhead`, by identity, not by key. */
export const isOverheadChain = (slot: FieldSlot): boolean =>
  slot.plugin === OVERHEAD_PLUGIN && slot.extension === OVERHEAD_EXTENSION;

/** The step-list fields that are not the overhead chain's: any other plugin's `segments` field, edited as a plain list. */
export const otherStepLists = (slots: readonly FieldSlot[]): FieldSlot[] =>
  slots.filter((s) => isSegments(s.def) && !isOverheadChain(s));

/** The fields of the plan/actual grid: everything except the step lists and the tables. */
export function gridFields(slots: readonly FieldSlot[]): FieldSlot[] {
  return slots.filter((s) => !isSegments(s.def) && !isRows(s.def));
}

/** The row-editor fields of the slots: every `rows` field. */
export function rowsFields(slots: readonly FieldSlot[]): FieldSlot[] {
  return slots.filter((s) => isRows(s.def));
}

/** Whether a warning points at the field of `slot` (its plugin's field with that key, whatever the row). */
export const warningIsAbout = (warning: Pick<Warning, "plugin" | "field">, slot: FieldSlot): boolean =>
  warning.field !== null && warning.plugin === slot.plugin && warning.field.key === slot.def.key;

/** The warnings that point at the field of `slot`, in the order given. */
export const warningsAbout = (warnings: readonly Warning[], slot: FieldSlot): Warning[] => warnings.filter((w) => warningIsAbout(w, slot));

/**
 * The warnings to list for the item as a whole: those that point at no field,
 * and those that point at a field none of `shown` draws (they would otherwise
 * show nowhere). The others are shown under their field.
 */
export const itemWarnings = (warnings: readonly Warning[], shown: readonly FieldSlot[]): Warning[] =>
  warnings.filter((w) => !shown.some((slot) => warningIsAbout(w, slot)));

/** The stored value of a field in a phase, or `null` if it was never set. */
export function valueOf(data: readonly PluginData[], plugin: string, phase: Phase, key: string): FieldValue | null {
  const fields: Field[] = data.find((d) => d.plugin === plugin)?.[phase] ?? [];
  return fields.find((f) => f.key === key)?.value ?? null;
}

/** One row of the grid: a field, its two cells and the difference between them. */
export interface FieldRow {
  slot: FieldSlot;
  /** Has a plan cell. */
  hasPlan: boolean;
  /** Has an actual cell. */
  hasActual: boolean;
  /** The stored plan value, or `null` (an empty cell). */
  plan: FieldValue | null;
  /** The stored actual value, or `null`. */
  actual: FieldValue | null;
  /**
   * Where the plan value comes from on a repeating item: `day` if this day has
   * a value of its own (one that differs from the series' or the series has
   * none), `series` otherwise; `null` with no plan value, for fields without a
   * plan phase and for items that do not repeat.
   */
  planOrigin: "day" | "series" | null;
  /** The series-level plan value (for "Use series value"), or `null` if there is none. */
  seriesPlan: FieldValue | null;
  /** The written-in difference (`+3%`, `−8s`), or `null` if the field has no plan and actual number or duration. */
  diff: string | null;
}

/** Whether a merged value is the series' or this day's own: `null` if there is no value. */
export function originOf(merged: FieldValue | null, series: FieldValue | null): "day" | "series" | null {
  if (merged === null) return null;
  return series !== null && JSON.stringify(merged) === JSON.stringify(series) ? "series" : "day";
}

/**
 * Why emptying the plan cell of `row` would clear nothing, or `null` if it
 * clears something. On a repeating item a plan value is cleared where it is
 * stored: scope "This day" clears only a value the day has of its own, "All
 * days" (`scopeAll`) only a series value. Actual cells and one-offs always
 * clear what they show.
 */
export function clearBlocker(row: FieldRow, phase: Phase, scopeAll: boolean): string | null {
  if (phase !== "plan" || row.planOrigin === null) return null;
  if (!scopeAll && row.planOrigin !== "day") return "This is the series value; choose All days to clear it.";
  if (scopeAll && row.seriesPlan === null) return "There is no series value to clear; this day has its own.";
  return null;
}

/** The stored value of `row` in `phase`, or `null` (an empty cell). */
export const phaseValue = (row: FieldRow, phase: Phase): FieldValue | null => (phase === "plan" ? row.plan : row.actual);

/** Whether the plan value of a repeating item's field is this day's own (D23): what "This day only" and "Use series value" are about. Never for an actual value. */
export const isDayOnlyPlan = (row: FieldRow, phase: Phase): boolean => phase === "plan" && row.planOrigin === "day";

/** The row of one field with the values in `data`; `series` are the series-level values of a repeating item (to tell a day's own value). */
export function fieldRow(slot: FieldSlot, data: readonly PluginData[], series: readonly PluginData[] | null = null): FieldRow {
  const phase = slot.def.phase;
  const plan = valueOf(data, slot.plugin, "plan", slot.def.key);
  const actual = valueOf(data, slot.plugin, "actual", slot.def.key);
  const seriesPlan = series ? valueOf(series, slot.plugin, "plan", slot.def.key) : null;
  return {
    slot,
    hasPlan: phase !== "actual",
    hasActual: phase !== "plan",
    plan,
    actual,
    planOrigin: series && phase !== "actual" ? originOf(plan, seriesPlan) : null,
    seriesPlan,
    diff: phase === "both" ? fieldDiff(slot.def.kind, plan, actual) : null,
  };
}

/** `slots` in grid order: fields with both phases first, then plan-only, then actual-only, each in manifest order. */
export function orderSlots(slots: readonly FieldSlot[]): FieldSlot[] {
  const rank = (s: FieldSlot) => (s.def.phase === "both" ? 0 : s.def.phase === "plan" ? 1 : 2);
  return slots
    .map((slot, i) => ({ slot, i }))
    .sort((a, b) => rank(a.slot) - rank(b.slot) || a.i - b.i)
    .map(({ slot }) => slot);
}
