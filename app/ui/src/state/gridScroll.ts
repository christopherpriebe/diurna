/**
 * Scroll handling of the time grid (D53): where it opens, the jumps to "now"
 * and to an occurrence, and bringing the selection into view. The arithmetic is
 * in `lib/layout/scroll`; this module owns the reads and writes of `scrollTop`
 * and the effects that trigger them, so the component only draws.
 *
 * @module
 */
import { type Accessor, createEffect, on, onMount } from "solid-js";
import {
  type ColumnLayout,
  type GridWindow,
  type ScrollMemory,
  anchorMinute,
  anchoredScrollTop,
  initialScrollTop,
  locateOccurrence,
  revealOccurrenceScrollTop,
  scrollToMinuteTop,
  splitOccurrenceKey,
} from "../lib/layout";
import type { ScrollTarget } from "./view";

/** What {@link createGridScroll} reads. Accessors, so that it follows the component's props. */
export interface GridScrollOptions {
  /** The drawn hours and scale. */
  window: Accessor<GridWindow>;
  /** The minute of the now line in column coordinates, or `null` when "now" is not in the shown days. */
  nowMinute: Accessor<number | null>;
  /** The laid-out columns: the selection is looked up in them. */
  columns: Accessor<readonly ColumnLayout[]>;
  /** The grid goes to "now" each time this changes (not on mount). */
  scrollRequest: Accessor<number | undefined>;
  /** The grid scrolls an occurrence's start into view each time this changes (not on mount). */
  scrollTarget: Accessor<ScrollTarget | null | undefined>;
  /** `id@date` of the selected occurrence, or none. */
  selectedKey: Accessor<string | null | undefined>;
  /** The caller's memory of the scroll position; without one the grid keeps its own. */
  memory: Accessor<ScrollMemory | undefined>;
}

/** What {@link createGridScroll} hands back to the scroll container. */
export interface GridScroll {
  /** The `ref` of the scroll container. */
  ref: (element: HTMLDivElement) => void;
  /** The container's `onScroll` handler: remembers the position. */
  onScroll: () => void;
}

/**
 * Wire the scroll container of a time grid. On mount it scrolls to the
 * remembered position, else to "now" (or 6:00 when "now" is not shown). It then
 * goes to "now" on every `scrollRequest`, scrolls an occurrence's start into
 * view on every `scrollTarget` unless that is well in view already, and brings
 * the selected occurrence into view when the selection changes to one that is
 * off screen. Must be called from the grid's component body, before the first
 * render, so that the effects see the container.
 */
export function createGridScroll(options: GridScrollOptions): GridScroll {
  let scroller: HTMLDivElement | undefined;
  const fallbackMemory: ScrollMemory = { top: null };
  const memory = () => options.memory() ?? fallbackMemory;
  const viewport = () => ({ scrollTop: scroller?.scrollTop ?? 0, height: scroller?.clientHeight ?? 0 });
  let lastWindow = options.window();
  const homeTop = () => initialScrollTop(options.nowMinute(), options.window());
  const scrollTo = (top: number) => {
    if (!scroller) return;
    scroller.scrollTop = top;
    memory().top = scroller.scrollTop; // what the browser made of it: clamped to the range
  };

  onMount(() => scrollTo(memory().top ?? homeTop()));
  createEffect(on(options.scrollRequest, () => scrollTo(homeTop()), { defer: true }));
  // A new scale or first hour (zoom, visible hours, D94) keeps in place what the viewer is looking at: the selected occurrence
  // or the now line when they are in view, else the hour at the top. `memory().top` is read, not `scrollTop`, because the
  // browser has clamped that to the new height by now.
  createEffect(
    on(
      () => [options.window().start, options.window().hourPx],
      () => {
        const from = lastWindow;
        const to = options.window();
        lastWindow = to;
        if (!scroller) return;
        const view = { scrollTop: memory().top ?? scroller.scrollTop, height: scroller.clientHeight };
        const key = options.selectedKey();
        const id = key ? splitOccurrenceKey(key) : null;
        const own = id ? locateOccurrence(options.columns(), id.itemId, id.date)?.own : undefined;
        const selected = own ? to.start + (own.top / to.hourPx) * 60 : null;
        scrollTo(anchoredScrollTop(anchorMinute(view, from, [selected, options.nowMinute()]), view, from, to));
      },
      { defer: true },
    ),
  );
  createEffect(
    on(
      options.scrollTarget,
      (target) => {
        const top = target ? scrollToMinuteTop(target.minute, viewport(), options.window()) : null;
        if (top !== null) scrollTo(top);
      },
      { defer: true },
    ),
  );
  // The selected occurrence is brought into view once per selection, as soon as a column draws it (a data load may come after the selection).
  // The key is kept in the memory, so a grid rebuilt for the same selection does not do it again; without a viewport height nothing was revealed.
  createEffect(() => {
    const key = options.selectedKey() ?? null;
    const columns = options.columns();
    if (key === null) {
      memory().revealed = null;
      return;
    }
    if (key === memory().revealed) return;
    const id = splitOccurrenceKey(key);
    const spans = id && locateOccurrence(columns, id.itemId, id.date);
    const view = viewport();
    if (!spans || view.height <= 0) return;
    memory().revealed = key;
    const top = revealOccurrenceScrollTop(spans, view);
    if (top !== null) scrollTo(top);
  });

  return {
    ref: (element) => {
      scroller = element;
    },
    onScroll: () => {
      memory().top = scroller?.scrollTop ?? null;
    },
  };
}
