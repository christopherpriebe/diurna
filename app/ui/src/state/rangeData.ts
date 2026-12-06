/**
 * The occurrences of the calendar's data range (`view.dataRange`: the range
 * the calendar shows, or the whole week in the day view, D81), plus the running
 * timer. `view` decides the range; the week and month views and the sidebar's
 * stats read the data from here, and every writer of the calendar asks for a
 * {@link RangeData.reload} through `app`.
 *
 * @module
 */
import { type Accessor, batch, createEffect, createSignal, on } from "solid-js";
import type { Api, ApiError, Item, Occurrence } from "../lib/api";
import { normalizeError } from "../lib/api";
import { type RunningTimer, timerOf } from "../lib/running";
import type { QueryRange } from "../lib/view";

/** Reactive occurrences of the data range (see `dataRange`). */
export interface RangeData {
  /** The latest occurrences that loaded; kept while a reload runs or fails. */
  occurrences: Accessor<Occurrence[]>;
  /** The timer that runs now, if any (it can run on a day outside the range); loaded with the occurrences. */
  running: Accessor<RunningTimer | null>;
  /** The item the timer runs on (its title and planned span, for the toolbar's pill), loaded with {@link RangeData.running}; `null` when none runs. */
  runningItem: Accessor<Item | null>;
  /** The range the occurrences were loaded for (not the one being loaded); `null` before the first load. */
  loadedRange: Accessor<QueryRange | null>;
  /** Counts the calls of {@link RangeData.reload}; unlike a range change, each one means something changed. */
  reloads: Accessor<number>;
  /** The error of the latest load, or `null` after a successful one. */
  error: Accessor<ApiError | null>;
  /** Whether a load is in flight. */
  loading: Accessor<boolean>;
  /**
   * Load the current range again. The promise settles once the latest load has finished (this one, or a newer one that
   * replaced it), whether it succeeded or not, and never rejects; callers that do not care ignore it.
   */
  reload: () => Promise<void>;
}

/**
 * Load the occurrences of `range()` (see `dataRange` for what a view asks
 * for) and the running timer, and reload both when the range changes or
 * `reload` is called. If the occurrences cannot be read the load counts as
 * failed and the data of the last good load stays; if only the running timer
 * cannot, the last known timer stays and the load succeeds. Answers that
 * arrive after a newer request began are discarded. Pass an accessor that
 * only changes when `from` or `to` does, so that moving the selection inside
 * the range does not reload.
 */
export function createRangeData(api: Api, range: Accessor<QueryRange>): RangeData {
  const [occurrences, setOccurrences] = createSignal<Occurrence[]>([]);
  const [loadedRange, setLoadedRange] = createSignal<QueryRange | null>(null);
  const [running, setRunning] = createSignal<RunningTimer | null>(null);
  const [runningItem, setRunningItem] = createSignal<Item | null>(null);
  const [error, setError] = createSignal<ApiError | null>(null);
  const [loading, setLoading] = createSignal(false);
  const [reloads, setReloads] = createSignal(0);
  let latest = 0;
  /** The callers of `reload` that wait for the data to land; the latest load to finish releases them all. */
  let waiting: (() => void)[] = [];

  createEffect(
    on([range, reloads], ([{ from, to }]) => {
      const request = ++latest;
      setLoading(true);
      // A timer that cannot be read must not take the calendar down: keep the last known one (`undefined`).
      Promise.all([api.occurrences(from, to), api.runningItem().catch(() => undefined)])
        .then(([list, timed]) => {
          if (request !== latest) return;
          batch(() => {
            setOccurrences(list);
            setLoadedRange({ from, to });
            if (timed !== undefined) {
              setRunning(timerOf(timed));
              setRunningItem(timed);
            }
            setError(null);
          });
        })
        .catch((e: unknown) => {
          if (request !== latest) return;
          setError(normalizeError(e));
        })
        .finally(() => {
          if (request !== latest) return;
          setLoading(false);
          const released = waiting;
          waiting = [];
          for (const release of released) release();
        });
    }),
  );

  return {
    occurrences,
    running,
    runningItem,
    loadedRange,
    reloads,
    error,
    loading,
    reload: () => {
      const landed = new Promise<void>((resolve) => waiting.push(resolve));
      setReloads((n) => n + 1);
      return landed;
    },
  };
}
