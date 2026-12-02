/**
 * Actuals, timers and notes of the demo api. One timer runs at a time; a
 * stopped timer logs the span from its start to the clock's minute. Notes
 * follow the store's rules: a blank body deletes, and a day note exists only
 * on an occurrence of a series.
 *
 * @module
 */
import { type Api, ApiError, type Item, type Span } from "../lib/api";
import type { DateString } from "../lib/dates";
import { minutesSince } from "../lib/running";
import type { DemoContext } from "./context";
import { occurs } from "./occurrences";
import { key } from "./store";

type LogApi = Pick<
  Api,
  | "setActual" | "getActual" | "clearActual" | "startTimer" | "stopTimer" | "runningItem"
  | "setNote" | "getNote" | "clearNote" | "effectiveNote"
>;

/** The actual, timer and note commands over `ctx`. */
export function logCommands(ctx: DemoContext): LogApi {
  const { state } = ctx;

  /** Stop the running timer (if any), logging its span; returns what it logged. */
  const stopRunning = (): { date: DateString; actual: Span } | null => {
    const item = state.items.find((i) => i.running);
    if (!item?.running) return null;
    const { date, since_ms } = item.running;
    const start = Math.round(minutesSince(date, since_ms));
    const end = Math.max(start + 1, Math.round(minutesSince(date, ctx.clock().getTime())));
    const actual = { start, end };
    state.actuals[key(item.id, date)] = actual;
    item.running = null;
    return { date, actual };
  };

  /** Delete the note at (`id`, `date`) if there is one, recording an undo step; returns whether there was. */
  const removeNote = (id: string, date: DateString | null): boolean => {
    const had = key(id, date) in state.notes;
    if (had) {
      ctx.record(`Removed a note on "${ctx.item(id).title}"`);
      delete state.notes[key(id, date)];
    }
    return had;
  };

  /**
   * Reject a day note where the store would: only a series has day notes, and
   * only on days it occurs (not skipped or detached ones).
   */
  const checkDayNote = (item: Item, date: DateString): void => {
    if (!item.recur) throw new ApiError("invalid", `${item.id} is not a series, so it has no day notes`);
    if (!occurs(state, item, date)) throw new ApiError("not_an_occurrence", `no occurrence of ${item.id} on ${date}`);
  };

  return {
    setActual: async (id, date, start, end) => {
      const item = ctx.item(id);
      ctx.record(`Logged "${item.title}"`);
      state.actuals[key(id, date)] = { start, end };
      if (item.running?.date === date) item.running = null;
    },
    getActual: async (id, date) => {
      const actual = state.actuals[key(id, date)];
      return actual ? { ...actual } : null;
    },
    clearActual: async (id, date) => {
      const had = key(id, date) in state.actuals;
      if (had) {
        ctx.record(`Cleared the actual of "${ctx.item(id).title}"`);
        delete state.actuals[key(id, date)];
      }
      return had;
    },
    runningItem: async () => structuredClone(state.items.find((i) => i.running) ?? null),
    startTimer: async (id, date) => {
      const item = ctx.item(id);
      ctx.record(`Started "${item.title}"`);
      const stopped = stopRunning();
      item.running = { date, since_ms: ctx.clock().getTime() };
      return stopped;
    },
    stopTimer: async (id) => {
      const item = ctx.item(id);
      if (!item.running) return null;
      ctx.record(`Stopped "${item.title}"`);
      return stopRunning();
    },
    setNote: async (id, date, body) => {
      const item = ctx.item(id);
      if (date !== null) checkDayNote(item, date);
      // A blank body deletes the note, as the store does; anything else is kept as typed.
      if (body.trim() === "") {
        removeNote(id, date);
        return;
      }
      ctx.record(`Wrote a note on "${item.title}"`);
      state.notes[key(id, date)] = body;
    },
    getNote: async (id, date) => state.notes[key(id, date)] ?? null,
    clearNote: async (id, date) => removeNote(id, date),
    // The series note and the day note, joined by a blank line, like the store.
    effectiveNote: async (id, date) =>
      [state.notes[key(id, null)], state.notes[key(id, date)]].filter((n) => n).join("\n\n"),
  };
}
