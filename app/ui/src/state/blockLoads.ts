/**
 * How full the task blocks on screen are: the `BlockLoad` of every
 * `core/block` occurrence of the visible range, for the grid's `2/5` and the
 * sidebar's "Todos in blocks". The numbers are the backend's (D59: done and
 * linked leaves), read with `blockLoads(from, to)`.
 *
 * The range is the view's, widened to the whole selected week (the day view
 * shows one day, but the week's stats still need the week). It is read again
 * when the range changes and whenever the todo lists have reloaded
 * (`Todos.loads`, which every todo action ends in, and which every calendar
 * reload is paired with), so the grid and the stats follow a done checkbox or
 * a link at once. Nothing is read before the first todo load: it comes at
 * startup anyway, and one read is enough. Reads are numbered and a stale answer
 * is dropped. A failed read keeps the loads on screen and says nothing: the
 * numbers are decoration, and the grid must not suffer for them. It is only
 * flagged ({@link BlockLoads.failed}), so the stats can stop waiting for loads
 * that are not coming.
 *
 * @module
 */
import { type Accessor, createEffect, createMemo, createSignal, on } from "solid-js";
import type { Api, BlockLoad } from "../lib/api";
import { type DateString, addDays, weekStart } from "../lib/dates";
import { occurrenceKey } from "../lib/detailLabel";
import { type QueryRange, sameRange } from "../lib/view";

/** The loads of the visible blocks. */
export interface BlockLoads {
  /** The load of the occurrence of block `itemId` on `date`, or `undefined` (not loaded yet, not a block, outside the range). */
  get: (itemId: string, date: DateString) => BlockLoad | undefined;
  /** The loads with a date from `from` to `to`, both inclusive. */
  between: (from: DateString, to: DateString) => BlockLoad[];
  /** The range the loads on hand were read for (like `RangeData.loadedRange`), or `null` before the first answer. */
  loadedRange: Accessor<QueryRange | null>;
  /** Whether the latest read failed (cleared when the next one starts): the loads on hand are then not on their way to being replaced. */
  failed: Accessor<boolean>;
}

/**
 * Follow `range` (widened to the week of `selected`) and `todoLoads`. Call it inside a reactive owner.
 */
export function createBlockLoads(
  api: Api,
  view: { range: Accessor<QueryRange>; selected: Accessor<DateString> },
  todoLoads: Accessor<number>,
): BlockLoads {
  const [read, setRead] = createSignal<{ range: QueryRange; list: readonly BlockLoad[] } | null>(null);
  const loads = (): readonly BlockLoad[] => read()?.list ?? [];
  const [failed, setFailed] = createSignal(false);
  let latest = 0;

  const wanted = createMemo(
    (): QueryRange => {
      const { from, to } = view.range();
      const week = weekStart(view.selected());
      const last = addDays(week, 6);
      return { from: week < from ? week : from, to: last > to ? last : to };
    },
    undefined,
    { equals: sameRange },
  );
  const byKey = createMemo(() => new Map(loads().map((l) => [occurrenceKey(l.item_id, l.date), l])));

  createEffect(
    on([wanted, todoLoads], ([range, loaded]) => {
      if (loaded === 0) return; // the first todo load is on its way and ends in a read
      const { from, to } = range;
      const request = ++latest;
      setFailed(false);
      api
        .blockLoads(from, to)
        .then((list) => {
          if (request === latest) setRead({ range, list });
        })
        .catch(() => {
          // Decoration: the loads on screen stay.
          if (request === latest) setFailed(true);
        });
    }),
  );

  return {
    get: (itemId, date) => byKey().get(occurrenceKey(itemId, date)),
    between: (from, to) => loads().filter((l) => l.date >= from && l.date <= to),
    loadedRange: () => read()?.range ?? null,
    failed,
  };
}
