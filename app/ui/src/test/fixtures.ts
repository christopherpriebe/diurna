import type { ItemTypeInfo, Item, Occurrence, OccurrenceEdited, Plugin } from "../lib/api";
import type { Clock, DateString, Minutes } from "../lib/dates";

/**
 * An `core/event` occurrence for tests: the id doubles as the title, nothing is
 * logged and it is not recurring. `extra` overrides any field (a title, an
 * `actual`, ...).
 *
 * @param planned - `[start, end]` in minutes from midnight of `date`.
 */
export function makeOccurrence(
  id: string,
  date: DateString,
  planned: readonly [Minutes, Minutes],
  extra: Partial<Occurrence> = {},
): Occurrence {
  return {
    item_id: id,
    date,
    title: id,
    type_id: "core/event",
    planned: { start: planned[0], end: planned[1] },
    recurring: false,
    actual: null,
    detached_from: null,
    ...extra,
  };
}

/** Wednesday 14 October 2026, 2:20pm: a clock inside the week of Oct 12 – 18. */
export const wednesdayClock: Clock = () => new Date(2026, 9, 14, 14, 20, 0);

/** A two-hour "Deep work" event on Tuesday 13 October 2026, 9:00 to 11:00. */
export const deepWork: Occurrence = makeOccurrence("dw", "2026-10-13", [540, 660], {
  title: "Deep work",
});

/** What `editOccurrence` resolves to for an edit that landed on `itemId` and recorded the undo step `undoStep` (none by default, so no Undo is offered). */
export function edited(itemId: string, undoStep: number | null = null): OccurrenceEdited {
  return { item_id: itemId, undo_step: undoStep };
}

/**
 * A stored `core/event` item for tests: one-off, 9:00 to 10:00 on Tuesday 13
 * October 2026, titled by its id. `extra` overrides any field (`recur`, ...).
 */
export function makeItem(id: string, extra: Partial<Item> = {}): Item {
  return {
    id,
    type_id: "core/event",
    title: id,
    date: "2026-10-13",
    start_min: 540,
    dur_min: 60,
    recur: null,
    until: null,
    source: null,
    running: null,
    detached_from: null,
    ...extra,
  };
}

/** A plugin that is healthy, not built in and provides nothing, unless `extra` says otherwise. */
export function makePlugin(id: string, name: string, extra: Partial<Plugin> = {}): Plugin {
  return {
    id,
    name,
    version: "0.1.0",
    builtin: false,
    provides: { item_types: [], extensions: [], collections: [], commands: [], settings: [] },
    hooks: [],
    reads: [],
    reads_collections: [],
    permissions: [],
    health: { state: "healthy", error: null, consecutive_failures: 0 },
    enabled: true,
    call_micros: null,
    ...extra,
  };
}

/** An item type a plugin provides, with no fields unless `extra` says otherwise. */
export function makeItemType(id: string, extra: Partial<ItemTypeInfo> = {}): ItemTypeInfo {
  return { id, label: id, color: "#888888", layer: "block", default_minutes: 60, fields: [], ...extra };
}
