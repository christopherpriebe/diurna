import { For, Index, Show, createMemo, createSignal, onCleanup, onMount } from "solid-js";
import type { Occurrence, QuickReading } from "../lib/api";
import type { BlockTally } from "../lib/blockTally";
import {
  type Clock,
  type DateString,
  type Minutes,
  dateOf,
  minutesOf,
} from "../lib/dates";
import {
  DEFAULT_WINDOW,
  type GridWindow,
  type ScrollMemory,
  type Stamp,
  gridHeight,
  hourLabelHidden,
  layoutWeek,
  minuteToY,
  nowPlacement,
} from "../lib/layout";
import { occurrenceKey } from "../lib/detailLabel";
import type { SlotSelection } from "../lib/itemDrag";
import { layoutPreview } from "../lib/preview";
import { proposalOccurrences } from "../lib/standing";
import { type RunningTimer, elapsedMinutes, withRunning } from "../lib/running";
import { formatDuration } from "../lib/timeInput";
import { formatTime } from "../lib/time";
import type { GridDrop } from "../state/gridEdit";
import { createGridScroll } from "../state/gridScroll";
import { createItemDrag } from "../state/itemDrag";
import { useNow } from "../state/minuteClock";
import type { PluginView } from "../state/plugins";
import type { ScrollTarget } from "../state/view";
import { DayColumn } from "./DayColumn";
import { DayHeaders } from "./DayHeaders";
import { EdgeRow } from "./EdgeRow";

/** Props for {@link WeekGrid}. */
export interface WeekGridProps {
  /** The dates to show, one column each: seven for the week view, one for the day view. */
  days: readonly DateString[];
  /** The dates to put in the header row; defaults to `days`. The day view passes the whole week here, as a strip. */
  headerDays?: readonly DateString[];
  /** The selected date: its header has `aria-current="date"` and is underlined. */
  selected: DateString;
  /** Called with the date of a header that is activated. */
  onSelectDay: (date: DateString) => void;
  /** Occurrences for the week, including the store's lookback day. */
  occurrences: readonly Occurrence[];
  /** Source of "now": the now line, today's header and muting of missed plans. */
  clock: Clock;
  /** Called when an item is activated, with its id and occurrence date. */
  onSelect: (itemId: string, date: DateString) => void;
  /** Drawn hours and scale; defaults to the whole day plus the first hour of the next at 36px per hour (the grid scrolls over it). */
  window?: GridWindow;
  /** Accessible name of the region; defaults to `Week`. */
  label?: string;
  /** `id@date` of the selected occurrence, drawn highlighted. */
  selectedKey?: string | null;
  /** The quick-add reading to preview as a dashed box, if any. */
  preview?: QuickReading | null;
  /** The running timer: its occurrence is drawn with a striped fill from its start to now, which grows each minute. */
  running?: RunningTimer | null;
  /** Scrolls to "now" each time this number changes. On mount the grid goes to `scrollMemory`, else to "now" or 6:00. */
  scrollRequest?: number;
  /** Scrolls an occurrence's start into view each time this changes (not on mount). */
  scrollTarget?: ScrollTarget | null;
  /** Where the grid was scrolled to, kept by the caller so a rebuilt grid (week to day view) opens where the last one was. Without it the grid keeps its own. */
  scrollMemory?: ScrollMemory;
  /** The plugin state: overhead hatches, sleep bands (items of a background-layer type) and warnings. Without it every occurrence is a plain card. */
  plugins?: PluginView;
  /** The todo figures a task block's box adds to its second line (`2/5 +2`); nothing is added without it. */
  blockTally?: (itemId: string, date: DateString) => BlockTally | null;
  /** Called when an empty part of a day column is clicked, with its date and the minute clicked (1440 and more are the next day's first hour, drawn under this column). Without it such a click does nothing. */
  onPickSlot?: (date: DateString, minute: Minutes) => void;
  /**
   * Called when an item box was dragged somewhere new and dropped (D101): moved to another time or, in the week, day,
   * or its end changed. The grid shows the result as a preview until the returned promise settles. Without it the
   * boxes cannot be dragged.
   */
  onDragItem?: (drop: GridDrop) => Promise<unknown> | void;
  /**
   * Called when a drag on an empty part of a day column ended on a range of that day (D103), in minutes from its date's
   * midnight as in `onPickSlot`. Without it such a press is not a drag.
   */
  onPickRange?: (range: SlotSelection) => void;
  /** The range the last drag selected, which the grid keeps drawing until the caller drops it (D103). */
  selection?: SlotSelection | null;
}

/** Half the line height of an hour label: centres it on its line. */
const HOUR_LABEL_OFFSET_PX = 7;
/** Half the line height of the now label: centres it on the now line. */
const NOW_LABEL_OFFSET_PX = 8;

/**
 * The Ink time grid: day headers (buttons that select a day), an hour gutter
 * and one column per day with plan outlines, ink fills for what happened (a
 * striped, growing one for a running timer), the overhead hatched above and
 * below each item, the nights of sleep as tinted bands (red hatch where an item
 * cuts into one), the ghost proposals as dashed boxes in their lanes, and the
 * now line. It is the week view for seven days and the day view for one.
 *
 * The grid draws the whole day (D53) inside a vertical scroll container; the
 * headers and the edge strips stay fixed, the hour gutter scrolls with the
 * columns. Only what lies beyond even the drawn hours is offered by "N earlier"
 * and "N later" markers in strips around it. Scrolling is plain DOM scrolling:
 * the layout is not redone when it scrolls. The grid opens where `scrollMemory`
 * says, else on "now" (or 6:00 when the shown days do not contain it), goes to
 * "now" on every `scrollRequest`, scrolls an occurrence's start into view on
 * every `scrollTarget` (a search hit, a todo's block), reports a click on an empty
 * part of a column through `onPickSlot` (click to add, D90) and brings the selected
 * occurrence into view when the selection changes to one that is off screen
 * (see `createGridScroll`). An item box can be dragged to move it (time, and in
 * the week day) or by its bottom edge to resize it; the drop is reported through
 * `onDragItem` (D101, see `createItemDrag`). A drag on an empty part of a column selects a range of its day, drawn while the
 * pointer is down and, as `selection`, after it; the release is reported through `onPickRange` (D103).
 */
export function WeekGrid(props: WeekGridProps) {
  const win = () => props.window ?? DEFAULT_WINDOW;
  const now = useNow(props.clock);
  const stamp = createMemo<Stamp>(() => ({ date: dateOf(now()), minutes: minutesOf(now()) }));
  const placement = createMemo(() => nowPlacement(props.days, stamp(), win()));
  // The layout follows the minute clock only while a timer runs (its fill grows); otherwise a tick changes nothing here.
  const columns = createMemo(() => {
    const timer = props.running ?? null;
    const shown = timer ? withRunning(props.occurrences, timer, now().getTime()) : props.occurrences;
    const plugins = props.plugins;
    // Proposals are drawn beside the stored items: standing nights like stored nights, ghosts dashed (see `DayColumn`).
    const proposed = plugins ? proposalOccurrences(plugins.proposals(), plugins.isBackground, shown) : [];
    return layoutWeek(props.days, proposed.length > 0 ? [...shown, ...proposed] : shown, {
      window: win(),
      occupancy: props.plugins?.occupancy(),
      isBackground: props.plugins?.isBackground,
    });
  });
  const runningKey = () => (props.running ? occurrenceKey(props.running.itemId, props.running.date) : null);
  const liveElapsed = () => (props.running ? formatDuration(elapsedMinutes(props.running, now().getTime())) : null);
  const previews = createMemo(() => layoutPreview(props.days, props.preview ?? null, win()));
  const hours = createMemo(() => {
    const out: number[] = [];
    for (let m = win().start + 60; m <= win().end - 60; m += 60) out.push(m);
    return out;
  });

  let scroller: HTMLDivElement | undefined;
  const drag = createItemDrag({
    scroller: () => scroller,
    hourPx: () => win().hourPx,
    window: win,
    onDrop: (drop) => props.onDragItem?.(drop),
    onCreate: props.onPickRange ? (range) => props.onPickRange?.(range) : undefined,
  });

  const scroll = createGridScroll({
    window: win,
    nowMinute: () => placement()?.minute ?? null,
    columns,
    scrollRequest: () => props.scrollRequest,
    scrollTarget: () => props.scrollTarget,
    selectedKey: () => props.selectedKey,
    memory: () => props.scrollMemory,
  });

  // Where the scroll area is, so that an hour label the area's edge would cut in half (or the now chip covers) is left out.
  const [view, setView] = createSignal({ scrollTop: 0, height: 0 });
  const measure = () => {
    const top = scroller?.scrollTop ?? 0;
    const height = scroller?.clientHeight ?? 0;
    if (top !== view().scrollTop || height !== view().height) setView({ scrollTop: top, height });
  };
  onMount(() => {
    measure();
    if (typeof ResizeObserver === "undefined" || !scroller) return;
    const observer = new ResizeObserver(measure);
    observer.observe(scroller);
    onCleanup(() => observer.disconnect());
  });

  return (
    <section
      class="wk"
      aria-label={props.label ?? "Week"}
      data-drag={drag.active()?.kind ?? (drag.creating() ? "create" : undefined)}
      style={{ "--wk-hour": `${win().hourPx}px`, "--wk-height": `${gridHeight(win())}px` }}
    >
      <div class="wk-head-row">
        <div class="wk-gutter-head" />
        <DayHeaders
          days={props.headerDays ?? props.days}
          selected={props.selected}
          now={now}
          onSelectDay={props.onSelectDay}
          warnings={props.plugins?.dayWarnings}
        />
      </div>
      <EdgeRow edge="earlier" columns={columns()} onSelect={props.onSelect} />
      <div
        class="wk-scroll"
        ref={(el) => {
          scroller = el;
          drag.guardTouch(el);
          scroll.ref(el);
        }}
        onScroll={() => {
          scroll.onScroll();
          measure();
        }}
      >
        <div class="wk-body">
          <div class="wk-gutter" aria-hidden="true">
            <For each={hours()}>
              {(m) => (
                <span
                  class="wk-hour"
                  classList={{ "wk-hour--hidden": hourLabelHidden(minuteToY(m, win()), view(), placement()?.y ?? null) }}
                  style={{ top: `${minuteToY(m, win()) - HOUR_LABEL_OFFSET_PX}px` }}
                >
                  {formatTime(m)}
                </span>
              )}
            </For>
            <Show when={placement()}>
              {(p) => (
                <span class="wk-now-label" style={{ top: `${p().y - NOW_LABEL_OFFSET_PX}px` }}>
                  {formatTime(Math.floor(p().minute)).replace(/(am|pm)$/, "")}
                </span>
              )}
            </Show>
          </div>
          <Index each={columns()}>
            {(column) => (
              <DayColumn
                column={column()}
                nowY={placement()?.date === column().date ? (placement()?.y ?? null) : null}
                stamp={stamp}
                preview={previews().get(column().date)}
                selectedKey={props.selectedKey}
                runningKey={runningKey()}
                liveElapsed={liveElapsed()}
                warnings={props.plugins?.warnings}
                ghosts={props.plugins?.ghosts()}
                blockTally={props.blockTally}
                onSelect={props.onSelect}
                onPickSlot={props.onPickSlot}
                window={win()}
                drag={props.onDragItem ? drag : undefined}
                slotDrag={props.onPickRange ? drag : undefined}
                selection={props.selection}
              />
            )}
          </Index>
        </div>
      </div>
      <EdgeRow edge="later" columns={columns()} onSelect={props.onSelect} />
    </section>
  );
}
