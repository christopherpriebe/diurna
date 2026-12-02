/**
 * An {@link Api} double with a memory for what the detail panel records:
 * actuals, notes and the one running timer, so tests can drive Start now, Stop,
 * typed actuals and notes and see the panel and the grid follow.
 */
import type { Api, Item, Occurrence, Span } from "../lib/api";
import type { DateString } from "../lib/dates";
import { minutesSince } from "../lib/running";
import { recordCalls } from "./callLog";
import { type FakeApi, createFakeApi } from "./fakeApi";

/** Options for {@link createLoggedApi}. */
export interface LoggedApiOptions {
  /** The stored items. */
  items: Item[];
  /** The planned occurrences; the stored actuals are laid over them. */
  occurrences: Occurrence[];
  /** The current instant in epoch milliseconds, read when a timer starts or stops. */
  nowMs?: () => number;
  /** Commands to replace, for example to hold one in flight. */
  overrides?: Partial<Api>;
}

/** What {@link createLoggedApi} returns: the api and a window on what it remembers. */
export interface LoggedApi {
  /** The api to give the app. */
  api: FakeApi;
  /** Logged actuals by `id@date`. */
  actuals: Map<string, Span>;
  /** Notes by `id@date`, or `id@` for the item or series note. */
  notes: Map<string, string>;
  /** The arguments of every call of `command` so far, in order (each command of the double records its calls). */
  calls: (command: keyof Api) => unknown[][];
  /** The running timer, if any. */
  running: () => { itemId: string; date: DateString; since_ms: number } | null;
}

/** See {@link LoggedApiOptions}. */
export function createLoggedApi(options: LoggedApiOptions): LoggedApi {
  const actuals = new Map<string, Span>();
  const notes = new Map<string, string>();
  const nowMs = options.nowMs ?? Date.now;
  const key = (id: string, date: DateString | null) => `${id}@${date ?? ""}`;
  const state = { running: null as ReturnType<LoggedApi["running"]> };

  const withTimer = (item: Item): Item =>
    state.running?.itemId === item.id
      ? { ...item, running: { date: state.running.date, since_ms: state.running.since_ms } }
      : item;

  const stop = (): void => {
    const r = state.running;
    if (!r) return;
    const start = Math.round(minutesSince(r.date, r.since_ms));
    const end = Math.max(start + 1, Math.round(minutesSince(r.date, nowMs())));
    actuals.set(key(r.itemId, r.date), { start, end });
    state.running = null;
  };

  const stored = createFakeApi({ items: options.items, occurrences: options.occurrences });
  const commands: Partial<Api> = {
    // The planned occurrences with the stored actuals laid over them.
    occurrences: async (from, to) =>
      (await stored.occurrences(from, to)).map((o) => ({
        ...o,
        actual: actuals.get(key(o.item_id, o.date)) ?? o.actual,
      })),
    getItem: async (id) => {
      const item = options.items.find((i) => i.id === id);
      return item ? withTimer(item) : null;
    },
    runningItem: async () => {
      const item = options.items.find((i) => i.id === state.running?.itemId);
      return item ? withTimer(item) : null;
    },
    getActual: async (id, date) => actuals.get(key(id, date)) ?? null,
    setActual: async (id, date, start, end) => {
      actuals.set(key(id, date), { start, end });
      if (state.running?.itemId === id && state.running.date === date) state.running = null;
    },
    clearActual: async (id, date) => actuals.delete(key(id, date)),
    startTimer: async (id, date) => {
      stop();
      state.running = { itemId: id, date, since_ms: nowMs() };
      return null;
    },
    stopTimer: async (id) => {
      if (state.running?.itemId !== id) return null;
      const { date } = state.running;
      stop();
      const actual = actuals.get(key(id, date));
      return actual ? { date, actual } : null;
    },
    getNote: async (id, date) => notes.get(key(id, date)) ?? null,
    setNote: async (id, date, body) => void notes.set(key(id, date), body),
    clearNote: async (id, date) => notes.delete(key(id, date)),
    ...options.overrides,
  };
  const { commands: recorded, calls } = recordCalls(commands);
  const api = createFakeApi({ items: options.items, occurrences: options.occurrences, overrides: recorded });
  return { api, actuals, notes, calls, running: () => state.running };
}
