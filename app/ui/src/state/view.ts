/**
 * The calendar view: the mode (day, week or month), the selected date and what
 * follows from them, the range to load, the title, the requests to scroll the
 * time grids and the position they keep. The pure date arithmetic is in
 * `lib/view`; `narrow` decides whether the week view gives way to the day view.
 *
 * @module
 */
import { type Accessor, batch, createMemo, createSignal } from "solid-js";
import { type Clock, type DateString, type Minutes, today } from "../lib/dates";
import type { ScrollMemory } from "../lib/layout";
import {
  type QueryRange,
  type Step,
  type ViewMode,
  dataRange,
  effectiveMode,
  queryRange,
  rangeTitle,
  sameRange,
  stepDate,
  visibleDays,
} from "../lib/view";

/** A request to scroll the time grid to a minute of the day. */
export interface ScrollTarget {
  /** Changes with every request, so asking for the same minute again scrolls again. */
  id: number;
  /** Minutes from midnight of the occurrence's own day. */
  minute: Minutes;
}

/** The calendar view: which mode, anchored on which date. */
export interface ViewState {
  /** The mode shown (the *effective* mode). Equals `chosenMode`, except that a narrow window shows `day` in place of `week`. */
  mode: Accessor<ViewMode>;
  /** The mode the user chose; comes back when the window is wide again. */
  chosenMode: Accessor<ViewMode>;
  /** The selected date: the day shown, or any day of the week or month shown. */
  selected: Accessor<DateString>;
  /** Whether the window is narrow. */
  narrow: Accessor<boolean>;
  /** The dates the mode shows. */
  days: Accessor<DateString[]>;
  /** Toolbar title of the visible range. */
  title: Accessor<string>;
  /** The visible range: the days on screen (and the day after), which is the window the plugins compute for. Only changes when the visible range does. */
  range: Accessor<QueryRange>;
  /** The range to read the occurrences for: `range`, but the whole week in the day view, so stepping inside a week reads nothing. Only changes when the week (or month) does. */
  dataRange: Accessor<QueryRange>;
  /** Counts the requests to scroll the time grid to "now"; changes on Today only (a change of week, mode or selection keeps the scroll position, D53). */
  scrollRequest: Accessor<number>;
  /** Where the time grid was scrolled to; the day and week views share it, so a switch between them keeps the position. */
  scrollMemory: ScrollMemory;
  /** The latest request to scroll an occurrence into view (a search hit, a todo's block), or `null`. */
  scrollTarget: Accessor<ScrollTarget | null>;
  /** Ask the time grids to scroll to `minute`. Call it after the mode and date that show the occurrence are set. */
  scrollToMinute: (minute: Minutes) => void;
  /** Choose a mode; the selected date stays. */
  setMode: (mode: ViewMode) => void;
  /** Step one day, week or month back. */
  prev: () => void;
  /** Step one day, week or month forward. */
  next: () => void;
  /** Select today (by the clock) and ask for a scroll to now. */
  goToday: () => void;
  /** Select a date without changing the mode. */
  select: (date: DateString) => void;
  /** Show a date in the day view. */
  openDay: (date: DateString) => void;
}

/**
 * Create the view state. It starts on the week of today. `narrow` says whether
 * the window is narrow, which replaces the week by the day view (see
 * `createNarrow`).
 */
export function createViewState(clock: Clock, narrow: Accessor<boolean>): ViewState {
  const [chosenMode, setChosenMode] = createSignal<ViewMode>("week");
  const [selected, setSelected] = createSignal<DateString>(today(clock));
  const [scrollRequest, setScrollRequest] = createSignal(0);
  const mode = createMemo(() => effectiveMode(chosenMode(), narrow()));
  const [scrollTarget, setScrollTarget] = createSignal<ScrollTarget | null>(null);
  let targets = 0;
  const requestScroll = () => setScrollRequest((n) => n + 1);

  const step = (direction: Step) => setSelected((sel) => stepDate(mode(), sel, direction));
  return {
    mode,
    chosenMode,
    selected,
    narrow,
    days: createMemo(() => visibleDays(mode(), selected())),
    title: createMemo(() => rangeTitle(mode(), selected())),
    range: createMemo(() => queryRange(mode(), selected()), undefined, { equals: sameRange }),
    dataRange: createMemo(() => dataRange(mode(), selected()), undefined, { equals: sameRange }),
    scrollRequest,
    scrollMemory: { top: null },
    scrollTarget,
    scrollToMinute: (minute) => setScrollTarget({ id: ++targets, minute }),
    setMode: setChosenMode,
    prev: () => step(-1),
    next: () => step(1),
    goToday: () =>
      batch(() => {
        setSelected(today(clock));
        requestScroll();
      }),
    select: setSelected,
    openDay: (date) =>
      batch(() => {
        setSelected(date);
        setChosenMode("day");
      }),
  };
}
