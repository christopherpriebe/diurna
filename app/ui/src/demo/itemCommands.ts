/**
 * The item commands of the demo api: create (also from a quick-add reading),
 * edit, delete, move, skip, restore and the series settings. Good enough for
 * clicking around; the real rules live in the Rust store.
 *
 * Editing one day of a series follows the store's model: the day is skipped
 * and an edited one-off copy takes its place, remembering the day it
 * replaced in `detached_from`.
 * @module
 */
import { type Api, ApiError, type Item, type ItemEdit, type NewItem, type OccurrenceRef, type QuickReading, type Scope } from "../lib/api";
import { type DateString, MINUTES_PER_DAY, addDays, daysBetween, weekStart } from "../lib/dates";
import { type Filing, fileNight } from "../lib/nights";
import { BLOCK_TYPE_ID } from "../lib/todos";
import { OVERHEAD_PLUGIN, findPreset } from "../lib/presets";
import type { DemoContext } from "./context";
import { mergedFields, slotKey, writeBlockOpen, writeField } from "./fieldValues";
import { fileIfNight } from "./filing";
import { expand, occurs } from "./occurrences";
import { demoPlugins, isBackgroundType } from "./pluginManifests";
import { demoSlash } from "./slash";
import { type DemoState, key, storedPresets } from "./store";

type ItemApi = Pick<
  Api,
  | "occurrences" | "getItem" | "createItem" | "updateItem" | "deleteItem" | "editOccurrence" | "setItemType"
  | "skip" | "restore" | "setUntil" | "setSeriesStart" | "setRecur" | "duplicate" | "copyDays" | "copyRange"
  | "quickAdd"
>;

/** The most days `copyRange` takes (`api::copy_range`). */
const MAX_RANGE_DAYS = 31;

/** Change `item` in place to carry the fields `edit` sets (`null` and omitted ones stay). */
export function applyEdit(item: Item, edit: ItemEdit): void {
  if (edit.title != null) item.title = edit.title;
  if (edit.start_min != null) item.start_min = edit.start_min;
  if (edit.dur_min != null) item.dur_min = edit.dur_min;
}

/** Refuses a plugin's reading the way the backend does: the plugin must run, the type must be one of its own and each plan field one it declares for the plan phase. */
function checkPluginReading(state: DemoState, reading: QuickReading): void {
  const plugin = demoPlugins(state).find((p) => p.id === reading.plugin);
  if (!plugin) throw new ApiError("not_found", `no plugin \`${reading.plugin}\` is registered`);
  if (!plugin.enabled || plugin.health.state === "paused") {
    throw new ApiError("invalid", `plugin \`${plugin.id}\` is off or paused, so its reading can't be added`);
  }
  const type = plugin.provides.item_types.find((t) => t.id === reading.type_id);
  if (!type) throw new ApiError("invalid", `\`${reading.type_id}\` is not an item type of plugin \`${plugin.id}\``);
  for (const field of reading.plan ?? []) {
    if (!type.fields.some((f) => f.key === field.key && f.phase !== "actual")) {
      throw new ApiError("invalid", `plugin \`${plugin.id}\` declares no plan field \`${field.key}\` for \`${type.id}\``);
    }
  }
}

/** Whether the todos linked to `item` on `linkDate` are reached by an edit of `date` with `scope`. */
const reaches = (item: Item, date: DateString, scope: Scope, linkDate: DateString): boolean =>
  !item.recur || scope === "all" || (scope === "this" ? linkDate === date : linkDate >= date);

/** Detach the open todos linked directly to the block `item` within the reach of the edit; returns how many (done ones keep their link as history). */
function unlinkTodos(state: DemoState, item: Item, date: DateString, scope: Scope): number {
  let unlinked = 0;
  for (const todo of state.todos) {
    if (todo.done || todo.link?.item_id !== item.id || !reaches(item, date, scope, todo.link.date)) continue;
    todo.link = null;
    unlinked += 1;
  }
  return unlinked;
}

/**
 * Carry the per-day data of the one-off `itemId` from `from` to `to`, as the
 * store's `move_item` does: its dated plugin fields (which replace any left on
 * the target day) and the links of its todos. Actuals and a running timer need
 * no move here, since {@link placeFor} never places an item that has either.
 */
function moveDayData(state: DemoState, itemId: string, from: DateString, to: DateString): void {
  const prefix = slotKey(itemId, from, "");
  for (const [slot, data] of Object.entries(state.fields)) {
    if (!slot.startsWith(prefix)) continue;
    delete state.fields[slot];
    state.fields[slotKey(itemId, to, slot.slice(prefix.length))] = data;
  }
  for (const todo of state.todos) if (todo.link?.item_id === itemId && todo.link.date === from) todo.link.date = to;
}

/**
 * Where a converted item moves to in the night frame (D52), or `null`. Only a
 * one-off, or the copy `this` detaches from a series, is ever placed, and not
 * one with an actual that day or a running timer. Becoming a night from an
 * early-morning start files it under the previous date (start + 1440); leaving
 * one that starts at 1440 or later unfiles it to the next date (start - 1440).
 */
function placeFor(state: DemoState, item: Item, date: DateString, scope: Scope, newType: string): Filing | null {
  if (item.recur && scope !== "this") return null;
  const occurrence = item.recur ? date : item.date;
  const [wasNight, isNight] = [isBackgroundType(item.type_id), isBackgroundType(newType)];
  if (wasNight === isNight || item.running?.date === occurrence || state.actuals[key(item.id, occurrence)]) return null;
  if (isNight) {
    const filed = fileNight(occurrence, item.start_min);
    return filed.date === occurrence ? null : filed;
  }
  return item.start_min >= MINUTES_PER_DAY ? { date: addDays(occurrence, 1), start: item.start_min - MINUTES_PER_DAY } : null;
}

/** The item commands over `ctx`. */
export function itemCommands(ctx: DemoContext): ItemApi {
  const { state } = ctx;

  /** A one-off copy of `item` on `date`; `from` is the series day it replaces, if any. */
  const copyOn = (item: Item, date: DateString, from: OccurrenceRef | null): Item => ({
    ...item,
    id: ctx.newId("item"),
    date,
    recur: null,
    until: null,
    running: null,
    detached_from: from,
  });

  /** Replace the series day `date` by an edited one-off on `newDate`; returns its id. */
  const detach = (item: Item, date: DateString, edit: ItemEdit, newDate = date, typeId?: string): string => {
    const copy = copyOn(item, newDate, { series_id: item.id, date });
    applyEdit(copy, edit);
    if (typeId) copy.type_id = typeId;
    state.items.push(copy);
    state.skips.push(key(item.id, date));
    return copy.id;
  };

  /**
   * Apply `edit` to the occurrence of `item` on `date` as far as `scope` reaches; returns the id of the edited item. `typeId` retypes it too,
   * which an `ItemEdit` cannot do: only `setItemType` passes it.
   */
  const editScoped = (item: Item, date: DateString, scope: Scope, edit: ItemEdit, typeId?: string): string => {
    const change = (target: Item): void => {
      applyEdit(target, edit);
      if (typeId) target.type_id = typeId;
    };
    if (!item.recur || scope === "all") {
      change(item);
      return item.id;
    }
    if (scope === "this") return detach(item, date, edit, date, typeId);
    const future = copyOn(item, date, item.detached_from);
    future.recur = item.recur;
    future.until = item.until;
    change(future);
    item.until = addDays(date, -1);
    state.items.push(future);
    return future.id;
  };

  /** Store a new item (recording the undo step); returns its id. */
  const add = (given: NewItem): string => {
    const item = fileIfNight(given);
    ctx.record(`Added "${item.title}"`);
    const id = ctx.newId("item");
    state.items.push({
      id,
      type_id: item.type_id,
      title: item.title,
      date: item.date,
      start_min: item.start_min,
      dur_min: item.dur_min,
      recur: item.recur ?? null,
      until: item.until ?? null,
      source: null,
      running: null,
      detached_from: null,
    });
    return id;
  };

  /** Copies the one-off items on `first` to `last`, `offset` days later, as one step called `label`. */
  const copySpan = (first: DateString, last: DateString, offset: number, label: string): { copied: number; undo_step: number | null } => {
    const creatable = demoSlash(state).types;
    const sources = expand(state, first, last).filter(
      (o) => o.date >= first && !o.recurring && creatable.has(o.type_id) && !isBackgroundType(o.type_id),
    );
    if (sources.length === 0) return { copied: 0, undo_step: null };
    ctx.record(label);
    for (const o of sources) {
      const copy = { ...copyOn(ctx.item(o.item_id), addDays(o.date, offset), null), source: null };
      state.items.push(copy);
      for (const data of mergedFields(state, o.item_id, o.date)) {
        for (const field of data.plan) writeField(state, copy.id, copy.date, data.plugin, field.key, "plan", field.value);
      }
    }
    return { copied: sources.length, undo_step: null };
  };

  const commands: ItemApi = {
    occurrences: async (from, to) => structuredClone(expand(state, from, to)),
    getItem: async (id) => structuredClone(state.items.find((i) => i.id === id) ?? null),
    createItem: async (item) => add(item),
    quickAdd: async (reading) => {
      if (reading.plugin) checkPluginReading(state, reading);
      if (reading.open && reading.type_id !== BLOCK_TYPE_ID) {
        throw new ApiError("invalid", `only a \`core/block\` can be open for todos, not \`${reading.type_id}\``);
      }
      const id = add(reading);
      // `+todos` opens the block for todos in the same undo step.
      if (reading.open) writeBlockOpen(state, id);
      // A plugin's reading brings the plan fields of its own item type.
      if (reading.plugin) {
        for (const field of reading.plan ?? []) writeField(state, id, null, reading.plugin, field.key, "plan", field.value);
      }
      // The preset's chains land with the item, in the same undo step; one that has been removed since is ignored.
      const preset = findPreset(storedPresets(state), reading.preset);
      if (preset?.before.length) writeField(state, id, null, OVERHEAD_PLUGIN, "before", "plan", { segments: preset.before });
      if (preset?.after.length) writeField(state, id, null, OVERHEAD_PLUGIN, "after", "plan", { segments: preset.after });
      return { id, warnings: [], undo_step: null };
    },
    updateItem: async (id, edit) => {
      const item = ctx.item(id);
      ctx.record(`Edited "${item.title}"`);
      applyEdit(item, edit);
    },
    // `deleteItem` and `editOccurrence` say which undo step they recorded; `demoApi` fills in `undo_step` (D87, D92, D98).
    deleteItem: async (id) => {
      const item = ctx.item(id);
      ctx.record(`Deleted "${item.title}"`);
      state.items = state.items.filter((i) => i.id !== id);
      for (const todo of state.todos) if (todo.link?.item_id === id) todo.link = null;
      return { undo_step: null };
    },
    editOccurrence: async (id, date, scope, edit, newDate) => {
      const item = ctx.item(id);
      if (newDate === undefined) {
        ctx.record(`Edited "${item.title}"`);
        return { item_id: editScoped(item, date, scope, edit), undo_step: null };
      }
      // Moved too (D102): one step, as the store's `move_and_edit_occurrence`; only `this` can move.
      if (scope !== "this") throw new ApiError("invalid", 'an occurrence can only be moved to another day with the scope "this"');
      if (item.recur && !occurs(state, item, date)) throw new ApiError("not_an_occurrence", `no occurrence of ${id} on ${date}`);
      ctx.record(`Moved "${item.title}"`);
      if (item.recur) return { item_id: detach(item, date, edit, newDate), undo_step: null };
      applyEdit(item, edit);
      item.date = newDate;
      return { item_id: id, undo_step: null };
    },
    // The twin of `api::set_item_type` and the store's: the type must be one the slash table offers, the scope is as for an edit, the open
    // todos of a converted task block go back to the pool, and a one-off (or the copy `this` detaches) is filed into or out of the night frame.
    setItemType: async (id, date, scope, typeId) => {
      if (!demoSlash(state).types.has(typeId)) {
        throw new ApiError("invalid", `unknown item type "${typeId}", or its plugin is off or paused`);
      }
      const item = ctx.item(id);
      const occurrence = item.recur ? date : item.date;
      if (item.type_id === typeId) return { item_id: id, date: occurrence, unlinked_todos: 0, filed_date: null, undo_step: null };
      if (item.recur && scope !== "all" && !occurs(state, item, date)) {
        throw new ApiError("not_an_occurrence", `no occurrence of ${id} on ${date}`);
      }
      const place = placeFor(state, item, date, scope, typeId);
      ctx.record("Change type");
      const unlinked = item.type_id === BLOCK_TYPE_ID ? unlinkTodos(state, item, date, scope) : 0;
      const newId = editScoped(item, date, scope, {}, typeId);
      if (place) {
        const moved = ctx.item(newId);
        moveDayData(state, newId, moved.date, place.date);
        moved.date = place.date;
        moved.start_min = place.start;
      }
      return { item_id: newId, date: place?.date ?? occurrence, unlinked_todos: unlinked, filed_date: place?.date ?? null, undo_step: null };
    },
    skip: async (seriesId, date) => {
      const item = ctx.item(seriesId);
      ctx.record(`Skipped "${item.title}"`);
      state.skips.push(key(seriesId, date));
    },
    restore: async (detachedId) => {
      const item = ctx.item(detachedId);
      ctx.record(`Restored "${item.title}"`);
      const from = item.detached_from;
      if (!from) return { series_id: item.id, date: item.date };
      state.items = state.items.filter((i) => i.id !== detachedId);
      state.skips = state.skips.filter((k) => k !== key(from.series_id, from.date));
      return from;
    },
    setUntil: async (id, until) => {
      const item = ctx.item(id);
      ctx.record(`Changed the end of "${item.title}"`);
      item.until = until;
    },
    setSeriesStart: async (id, date) => {
      const item = ctx.item(id);
      ctx.record(`Moved the start of "${item.title}"`);
      item.date = date;
    },
    setRecur: async (id, occurrenceDate, recur) => {
      const item = ctx.item(id);
      ctx.record(`Changed the repeat of "${item.title}"`);
      item.recur = recur;
      if (!recur) {
        item.date = occurrenceDate;
        item.until = null;
      }
    },
    duplicate: async (id, date, target) => {
      const item = ctx.item(id);
      if (!occurs(state, item, date)) throw new ApiError("not_an_occurrence", `no occurrence of ${id} on ${date}`);
      ctx.record(`Duplicated "${item.title}"`);
      const copy = copyOn(item, target, null);
      state.items.push(copy);
      return copy.id;
    },
    // The twin of `api::copy_days` (D96): the one-off items of the source days, copied with their plan values to the same weekday of the target
    // in one step; series occurrences, nights, actuals, timers, notes and todo links stay. `demoApi` fills in `undo_step`.
    copyDays: async (from, to, days) => {
      if (days !== 1 && days !== 7) throw new ApiError("invalid", `can copy 1 or 7 days, not ${String(days)}`);
      const first = days === 7 ? weekStart(from) : from;
      const offset = daysBetween(first, days === 7 ? weekStart(to) : to);
      if (offset === 0) throw new ApiError("invalid", "can't copy onto the same day or week");
      return copySpan(first, addDays(first, days - 1), offset, days === 7 ? "Copy week" : "Copy day");
    },
    // The twin of `api::copy_range` (D124): `from` to `through` (1 to 31 days) onto the days starting at `to`, each item `to - from` days later.
    copyRange: async (from, through, to) => {
      const length = daysBetween(from, through) + 1;
      if (length < 1) throw new ApiError("invalid", "the range ends before it starts");
      if (length > MAX_RANGE_DAYS) throw new ApiError("invalid", `can copy at most ${String(MAX_RANGE_DAYS)} days`);
      const offset = daysBetween(from, to);
      if (offset === 0) throw new ApiError("invalid", "can't copy onto the same days");
      if (Math.abs(offset) < length) throw new ApiError("invalid", "can't copy onto days the range covers");
      return copySpan(from, through, offset, "Copy days");
    },
  };
  return commands;
}
