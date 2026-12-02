/**
 * The occurrences of the selected week for the sidebar's "This week" stats,
 * which must cover a whole week. Reuses `rangeData` when it already holds the week.
 *
 * @module
 */
import { type Accessor, createEffect, createMemo, createSignal, on } from "solid-js";
import type { Api, Occurrence } from "../lib/api";
import { type DateString, addDays, weekStart } from "../lib/dates";
import { coversWeek } from "../lib/view";
import type { RangeData } from "./rangeData";
import type { ViewState } from "./view";

/** The occurrences of one week, with the Monday of the week they belong to. */
export interface WeekData {
  /** The Monday of the week. */
  week: DateString;
  /** The occurrences; they may include the store's lookback day and the days after the week, which `weekStats` ignores. */
  occurrences: readonly Occurrence[];
}

/**
 * The occurrences of the week that contains the selected date, for the
 * sidebar's "This week" stats. When the loaded range covers the whole week
 * (the app's data range does in every view: the day view reads its week, see
 * `dataRange`) the loaded data is used as it is and nothing is read. A range
 * that does not cover it (a caller that loads less) gets the week read
 * separately: when the selected week changes and whenever the range data was
 * reloaded, but not when the selection only steps within the week.
 *
 * What it returns is always a week that was really loaded: while the data of
 * a newly selected week is on its way, the previous week stays (with its own
 * `week`, so the stats keep matching their numbers) instead of an empty one.
 * A failed read keeps the last good one too.
 */
export function createWeekOccurrences(
  api: Api,
  view: Pick<ViewState, "selected" | "range">,
  data: Pick<RangeData, "occurrences" | "loadedRange" | "reloads">,
): Accessor<WeekData> {
  const week = createMemo(() => weekStart(view.selected()));
  const viewCoversWeek = createMemo(() => coversWeek(view.range(), week()));
  const [own, setOwn] = createSignal<WeekData | null>(null);
  let latest = 0;

  createEffect(
    on([week, viewCoversWeek, data.reloads], ([ws, covered]) => {
      const request = ++latest;
      if (covered) {
        setOwn(null); // the loaded data is the truth now; an older separate read must not come back
        return;
      }
      api
        .occurrences(ws, addDays(ws, 6))
        .then((list) => {
          if (request === latest) setOwn({ week: ws, occurrences: list });
        })
        .catch(() => undefined); // the stats keep the last good read
    }),
  );

  /** The selected week, if its occurrences are available now. */
  const current = (): WeekData | null => {
    const ws = week();
    if (coversWeek(data.loadedRange(), ws)) return { week: ws, occurrences: data.occurrences() };
    const read = own();
    return read && read.week === ws ? read : null;
  };
  let last: WeekData = { week: week(), occurrences: [] };
  return createMemo(() => {
    last = current() ?? last;
    return last;
  });
}
