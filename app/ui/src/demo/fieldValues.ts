/**
 * Plugin field values of the demo state: where they are stored and how a
 * day's value is merged over the series-level one, like the backend (D23).
 * They live in {@link DemoState} so undo covers them and the plugin feed can
 * read the overhead steps from them.
 *
 * @module
 */
import type { Field, FieldValue, Phase, PluginData, Segment } from "../lib/api";
import type { DateString } from "../lib/dates";
import { valueOf } from "../lib/fieldSlots";
import { segmentsOf } from "../lib/steps";
import { BLOCK_OPEN_KEY, CORE_PLUGIN_ID } from "../lib/todos";
import type { DemoState } from "./store";

/** The storage key of the values one plugin has on an item for a day (`null` is the series level). */
export const slotKey = (itemId: string, day: DateString | null, plugin: string): string => `${itemId}|${day ?? ""}|${plugin}`;

/** `list` with `key` set to `value`. */
export const upsert = (list: readonly Field[], key: string, value: FieldValue): Field[] => [
  ...list.filter((f) => f.key !== key),
  { key, value },
];

/** Store one value (`day` `null` for the series level). */
export function writeField(
  state: DemoState,
  itemId: string,
  day: DateString | null,
  plugin: string,
  key: string,
  phase: Phase,
  value: FieldValue,
): void {
  const slot = slotKey(itemId, day, plugin);
  const data = state.fields[slot] ?? { plugin, plan: [], actual: [] };
  data[phase] = upsert(data[phase], key, value);
  state.fields[slot] = data;
}

/** Open the block `itemId` (the whole series) for todos: set its `core`/`open` plan flag. */
export const writeBlockOpen = (state: DemoState, itemId: string): void =>
  writeField(state, itemId, null, CORE_PLUGIN_ID, BLOCK_OPEN_KEY, "plan", { flag: true });

/** Whether `clearField` with these arguments would remove something. */
export function hasField(
  state: DemoState,
  itemId: string,
  day: DateString | null,
  oneOffDate: DateString | null,
  plugin: string,
  key: string,
  phase: Phase,
): boolean {
  const days = oneOffDate === null ? [day] : [null, oneOffDate];
  return days.some((d) => state.fields[slotKey(itemId, d, plugin)]?.[phase].some((f) => f.key === key));
}

/** Remove one value (`day` `null` for the series level); on a one-off both forms name the same value, so both go. */
export function clearField(
  state: DemoState,
  itemId: string,
  day: DateString | null,
  oneOffDate: DateString | null,
  plugin: string,
  key: string,
  phase: Phase,
): void {
  const days = oneOffDate === null ? [day] : [null, oneOffDate];
  for (const d of days) {
    const slot = slotKey(itemId, d, plugin);
    const data = state.fields[slot];
    if (!data) continue;
    data[phase] = data[phase].filter((f) => f.key !== key);
    if (data.plan.length === 0 && data.actual.length === 0) delete state.fields[slot];
  }
}

/** The series-level values of an item per plugin (no day's overrides). */
export function seriesFields(state: DemoState, itemId: string): PluginData[] {
  return structuredClone(
    Object.entries(state.fields)
      .filter(([slot]) => slot.split("|")[0] === itemId && slot.split("|")[1] === "")
      .map(([, data]) => data),
  );
}

/** The values of an occurrence per plugin: the series-level ones with the day's over them. */
export function mergedFields(state: DemoState, itemId: string, date: DateString): PluginData[] {
  const merged = new Map<string, PluginData>();
  for (const day of ["", date]) {
    for (const [slot, data] of Object.entries(state.fields)) {
      const [item, slotDay, plugin] = slot.split("|");
      if (item !== itemId || slotDay !== day || plugin === undefined) continue;
      const into = merged.get(plugin) ?? { plugin, plan: [], actual: [] };
      for (const phase of ["plan", "actual"] as const) {
        for (const f of data[phase]) into[phase] = upsert(into[phase], f.key, f.value);
      }
      merged.set(plugin, into);
    }
  }
  return structuredClone([...merged.values()]);
}

/** The steps of a plan field of one plugin on an occurrence. */
export function stepsOf(state: DemoState, itemId: string, date: DateString, plugin: string, key: string): Segment[] {
  return segmentsOf(mergedFields(state, itemId, date), plugin, key);
}

/** A number in a field of one plugin on an occurrence, or `null`. */
export function numberOf(state: DemoState, itemId: string, date: DateString, plugin: string, phase: Phase, key: string): number | null {
  const value = valueOf(mergedFields(state, itemId, date), plugin, phase, key);
  return value && "number" in value ? value.number : null;
}
