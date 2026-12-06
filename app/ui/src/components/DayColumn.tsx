import { type Accessor, For, Show, createMemo } from "solid-js";
import type { Warning } from "../lib/api";
import type { GhostInfo } from "../lib/proposals";
import { type BlockTally, tallyLabel, tallyText } from "../lib/blockTally";
import { classNames } from "../lib/classNames";
import { type DateString, type Minutes, longDayLabel } from "../lib/dates";
import type { SlotSelection } from "../lib/itemDrag";
import { occurrenceKey } from "../lib/detailLabel";
import { itemLabel } from "../lib/itemLabel";
import { BLOCK_TYPE_ID } from "../lib/todos";
import {
  type ColumnLayout,
  MIN_BOX_PX,
  type PlacedBand,
  type PlacedItem,
  DEFAULT_WINDOW,
  SHORT_BOX_PX,
  type GridWindow,
  type Stamp,
  minuteToY,
  planEnded,
  yToMinute,
} from "../lib/layout";
import type { ColumnPreview } from "../lib/preview";
import { formatTime, formatTimeRange } from "../lib/time";
import { formatDuration } from "../lib/timeInput";
import type { DragView, ItemDrag } from "../state/itemDrag";
import { aheadAttributes, cutClasses, lanePosition, verticalPosition } from "./boxStyle";
import { GhostBox } from "./GhostBox";
import { OverheadBoxes } from "./OverheadBoxes";
import { SleepBand } from "./SleepBand";

/** Props for {@link DayColumn}. */
export interface DayColumnProps {
  /** The laid-out items of this day. */
  column: ColumnLayout;
  /** Pixel offset of the now line in this column, or `null` when it is not here. */
  nowY: number | null;
  /** Current time, to mute plans that ended without a logged actual. */
  stamp: Accessor<Stamp>;
  /** Called with the item id and the occurrence date when an item is activated. */
  onSelect: (itemId: string, date: DateString) => void;
  /** `id@date` of the selected occurrence; its box is highlighted. */
  selectedKey?: string | null;
  /** `id@date` of the occurrence with a running timer; its fill is striped. */
  runningKey?: string | null;
  /** How long the running timer has run, as `1h 15m`; shown on the running item's second line. */
  liveElapsed?: string | null;
  /** The quick-add reading to draw as a dashed, non-interactive box in this column. */
  preview?: ColumnPreview | null;
  /** The plugins' warnings about an occurrence; they show as the tooltip of its box. */
  warnings?: (itemId: string, date: DateString) => Warning[];
  /** How each proposal is drawn, by `id@date` of its context id; a ghost among the items is drawn dashed (see {@link GhostBox}). */
  ghosts?: ReadonlyMap<string, GhostInfo>;
  /** The todo figures of a task block (`2/5 +2`), added to its second line and its accessible name. */
  blockTally?: (itemId: string, date: DateString) => BlockTally | null;
  /** Called with the column's date and the minute of a click on an empty part of the column (minutes from this date's midnight; 1440 and more are the next day's first hour, D53). Without it an empty click does nothing. */
  onPickSlot?: (date: DateString, minute: Minutes) => void;
  /** The drawn hours and scale, to turn a click's position into a minute; defaults to the whole day. */
  window?: GridWindow;
  /** Dragging the item boxes to move or resize them (D101); without it the boxes cannot be dragged. */
  drag?: ItemDrag;
  /** The controller whose drag on an empty part of the column selects a range (D103); without it the column cannot be dragged on. */
  slotDrag?: ItemDrag;
  /** The range a finished drag selected, drawn until the app takes it away (D103). A drag in progress is drawn from `slotDrag`. */
  selection?: SlotSelection | null;
}

/**
 * One day column of the week grid: hour rules (from CSS), the item boxes and,
 * on the column that holds "now", the now line. (Items outside the visible
 * hours are offered by {@link EdgeRow}, outside the scroll area.)
 *
 * The nights of sleep are continuous bands under everything; each item has its
 * overhead hatched above and below the plan and a red hatch over the minutes
 * that cut into sleep. Ghost proposals are items of the layout drawn by
 * {@link GhostBox}, in their lanes, beside the real ones.
 *
 * A click on the column itself (not on an item, band, ghost or hatch, which are buttons on top of it) reports its
 * minute through `onPickSlot`, and a drag that starts there selects a range through `slotDrag` (D103): the range is
 * drawn here while the pointer is down and, as `selection`, after it. An item box can be dragged (`drag`, D101): the column the pointer is over draws the
 * preview of where it would land.
 */
export function DayColumn(props: DayColumnProps) {
  const itemKeys = createMemo(() => props.column.items.map((item) => item.key));
  /** An accessor for the layout of one occurrence. */
  const itemFor = (key: string): Accessor<PlacedItem> => {
    // Kept per row, so it goes away with the row: while a box is being removed it is no longer in the layout, and the last one found stands in.
    let last: PlacedItem | undefined;
    return () => {
      last = props.column.items.find((item) => item.key === key) ?? last;
      return last as PlacedItem;
    };
  };
  /** The drag preview, while the pointer is over this column. */
  const dragHere = (): DragView | null => {
    const view = props.drag?.active();
    return view && view.targetDate === props.column.date ? view : null;
  };
  /** The range selected in this column: the drag in progress, else the one the app keeps. */
  const selectedRange = (): SlotSelection | null => {
    const live = props.slotDrag?.creating();
    const range = live ?? props.selection ?? null;
    return range && range.date === props.column.date ? range : null;
  };
  const bandKeys = createMemo(() => props.column.bands.map((band) => band.key));
  /** An accessor for the layout of one band, which keeps the last one found while the band is being removed. */
  const bandFor = (key: string): Accessor<PlacedBand> => {
    let last: PlacedBand | undefined;
    return () => {
      last = props.column.bands.find((band) => band.key === key) ?? last;
      return last as PlacedBand;
    };
  };
  return (
    <div
      class="wk-col"
      role="group"
      aria-label={longDayLabel(props.column.date)}
      data-date={props.column.date}
      onPointerDown={(e) => {
        if (e.target !== e.currentTarget) return;
        const top = e.currentTarget.getBoundingClientRect().top;
        props.slotDrag?.pressSlot(e, { element: e.currentTarget, date: props.column.date, anchor: yToMinute(e.clientY - top, props.window) });
      }}
      onClick={(e) => {
        if (!props.onPickSlot || e.target !== e.currentTarget) return;
        // The click that ends a drag (or a cancelled one) is not a click on a slot.
        if (props.slotDrag?.consumeClick()) return;
        props.onPickSlot(props.column.date, yToMinute(e.clientY - e.currentTarget.getBoundingClientRect().top, props.window));
      }}
    >
      {/* Keyed like the cards below, so a focused band keeps focus across the per-minute relayout. */}
      <For each={bandKeys()}>
        {(key) => <SleepBand band={bandFor(key)} selectedKey={props.selectedKey} onSelect={props.onSelect} />}
      </For>
      {/* Keyed by occurrence, not by layout object: a new layout (the minute tick of a running timer) must not recreate the buttons, which would drop keyboard focus. */}
      <For each={itemKeys()}>
        {(key) => {
          const item = itemFor(key);
          const ghost = () => {
            const info = props.ghosts?.get(key);
            return info?.proposal.mode === "ghost" ? info : undefined;
          };
          return (
            <Show
              when={ghost()}
              fallback={
                <ItemBoxes
                  item={item()}
                  stamp={props.stamp}
                  selectedKey={props.selectedKey}
                  runningKey={props.runningKey}
                  liveElapsed={props.liveElapsed}
                  warnings={props.warnings}
                  blockTally={props.blockTally}
                  onSelect={props.onSelect}
                  columnDate={props.column.date}
                  drag={props.drag}
                />
              }
            >
              {(info) => (
                <GhostBox item={item()} info={info()} focused={props.selectedKey === key} onSelect={props.onSelect} />
              )}
            </Show>
          );
        }}
      </For>
      <Show when={props.preview}>{(preview) => <PreviewBox preview={preview()} />}</Show>
      <Show when={dragHere()}>{(view) => <DragBox view={view()} />}</Show>
      <Show when={selectedRange()}>{(range) => <SlotBox range={range()} window={props.window} labelled={!props.preview} />}</Show>
      <Show when={props.nowY !== null}>
        <div class="wk-now" data-testid="now-line" aria-hidden="true" style={{ top: `${(props.nowY ?? 0) - 1}px` }} />
      </Show>
    </div>
  );
}

/**
 * The dashed box of the quick-add preview: dashed means proposal. Hidden from
 * assistive technology (the summary line speaks for it) and from the pointer.
 */
function PreviewBox(props: { preview: ColumnPreview }) {
  const short = () => props.preview.box.height < SHORT_BOX_PX;
  return (
    <div
      class={classNames("wk-preview", short() && "wk-preview--short", ...cutClasses(props.preview.box))}
      data-testid="quick-preview"
      aria-hidden="true"
      style={verticalPosition(props.preview.box)}
    >
      <span class="wk-title">{props.preview.title}</span>
      <span class="wk-sub">{short() ? formatTime(props.preview.start, props.preview.date) : "Preview · ↵ to add"}</span>
    </div>
  );
}

/**
 * The range a drag on an empty slot selects (D103): a tinted box with a solid outline under the items, and the time range
 * on its line. The dashed preview of the quick-add line, once the line is filled, is drawn over it, and says the time
 * itself, so the range is left out then (`labelled`). Hidden from
 * assistive technology (the command line carries the range) and from the pointer.
 */
function SlotBox(props: { range: SlotSelection; window?: GridWindow; labelled: boolean }) {
  const box = () => {
    const perMinute = (props.window?.hourPx ?? DEFAULT_WINDOW.hourPx) / 60;
    return { top: minuteToY(props.range.start, props.window), height: (props.range.end - props.range.start) * perMinute };
  };
  return (
    <div
      class="wk-select"
      data-testid="slot-selection"
      aria-hidden="true"
      style={verticalPosition(box())}
    >
      <Show when={props.labelled}>
        <span class="wk-sub">{formatTimeRange(props.range.start, props.range.end, props.range.date)}</span>
      </Show>
    </div>
  );
}

/**
 * The box of an item being dragged, where it would land (D101): the outline and the selected ring of an open item,
 * with the new time range on its second line. Hidden from assistive technology (the toast after the drop says what
 * was done) and from the pointer.
 */
function DragBox(props: { view: DragView }) {
  const short = () => props.view.height < SHORT_BOX_PX;
  const range = () => {
    const { start, duration } = props.view.outcome;
    return formatTimeRange(start, start + duration, props.view.newDate);
  };
  return (
    <div
      class={classNames("wk-drag", short() && "wk-drag--short", props.view.settling && "wk-drag--settling")}
      data-testid="drag-preview"
      data-kind={props.view.kind}
      aria-hidden="true"
      style={{ ...verticalPosition(props.view), ...props.view.lane }}
    >
      <span class="wk-title">{props.view.title}</span>
      <span class="wk-sub">{range()}</span>
    </div>
  );
}

/** Props for {@link ItemBoxes}. */
interface ItemBoxesProps {
  item: PlacedItem;
  stamp: Accessor<Stamp>;
  selectedKey?: string | null;
  runningKey?: string | null;
  liveElapsed?: string | null;
  warnings?: (itemId: string, date: DateString) => Warning[];
  blockTally?: (itemId: string, date: DateString) => BlockTally | null;
  onSelect: (itemId: string, date: DateString) => void;
  /** The date of the column the boxes are drawn in. */
  columnDate: DateString;
  drag?: ItemDrag;
}

/** Height of a plan box from which the sleep warning gets a line of its own (the design's 46px). */
const CONFLICT_LINE_PX = 46;

/**
 * The elements of one item, layered as in the design: a paper base under the
 * ink fill of the actual, and the focusable outline button with the text on top.
 * An item whose plan is outside the window is drawn from its actual alone.
 */
function ItemBoxes(props: ItemBoxesProps) {
  const item = () => props.item;
  const occ = () => item().occurrence;
  const primary = () => item().plan ?? item().actual;
  const actualOnly = () => item().plan === null;
  const missed = () => !occ().actual && planEnded(occ(), props.stamp());
  const range = () => formatTimeRange(occ().planned.start, occ().planned.end, occ().date);
  const oneRow = () => item().text.short || item().text.compact;
  const live = () => (running() ? (props.liveElapsed ?? null) : null);
  const conflict = () => item().conflicts.minutes;
  const conflictText = () => `Cuts sleep ${formatDuration(conflict())}`;
  /** The warning goes on a line of its own when the box is tall enough (the design's 46px), else it replaces the time. */
  const conflictOwnLine = () => conflict() > 0 && (item().plan?.height ?? 0) >= CONFLICT_LINE_PX && !oneRow();
  const second = () => {
    if (conflict() > 0 && !conflictOwnLine()) return conflictText();
    if (oneRow()) return formatTime(occ().planned.start, occ().date);
    return live() ? `${range()} · live ${live()}` : range();
  };
  /** Only a task block has todos; the figures follow the loads, so a done checkbox shows in the box. */
  const tally = createMemo(() => (occ().type_id === BLOCK_TYPE_ID ? (props.blockTally?.(occ().item_id, occ().date) ?? null) : null), null, {
    equals: (a, b) => a?.done === b?.done && a?.total === b?.total && a?.proposed === b?.proposed,
  });
  /** The addition to the second line; only the two-row layout has room for it (the accessible name always has it). */
  const tallyShown = () => {
    const t = tally();
    return t && !oneRow() ? tallyText(t) : null;
  };
  const messages = () => (props.warnings?.(occ().item_id, occ().date) ?? []).map((w) => w.message);
  /** The one-row layout has no room for the figures: they go in the tooltip, with any warnings. */
  const tooltip = () => {
    const t = tally();
    const lines = t && oneRow() ? [tallyLabel(t), ...messages()] : messages();
    return lines.length > 0 ? lines.join("\n") : undefined;
  };
  const selected = () => props.selectedKey === occurrenceKey(occ().item_id, occ().date);
  const running = () => props.runningKey === occurrenceKey(occ().item_id, occ().date);
  const dragging = () => props.drag?.active()?.key === occurrenceKey(occ().item_id, occ().date);
  /** The plan can be dragged when it is drawn, as itself: not the bottom copy of the next day's first hour, not an actual alone. */
  const draggable = () => props.drag !== undefined && !item().ahead && !actualOnly();
  /** The bottom edge is the end of the plan only when the box is not cut off there. */
  const resizable = () => draggable() && !item().plan?.cutBottom;
  /** The top edge is the start of the plan only when the box is not cut off there. */
  const resizableTop = () => draggable() && !item().plan?.cutTop;
  const pressed = (e: PointerEvent & { currentTarget: HTMLButtonElement }) => {
    const box = primary();
    if (!draggable() || !box) return;
    props.drag?.press(e, {
      element: e.currentTarget,
      itemId: occ().item_id,
      date: occ().date,
      title: occ().title,
      columnDate: props.columnDate,
      plan: { start: occ().planned.start, duration: occ().planned.end - occ().planned.start },
      top: box.top,
      height: Math.max(box.height, MIN_BOX_PX),
      lane: lanePosition(item()),
    });
  };

  return (
    <>
      <OverheadBoxes item={item()} onSelect={props.onSelect} />
      <Show when={item().plan}>
        {(plan) => (
          <div
            class={classNames("wk-base", ...cutClasses(plan()))}
            style={{ ...verticalPosition(plan()), ...lanePosition(item()) }}
          />
        )}
      </Show>
      <Show when={item().plan && (item().actual?.height ?? 0) > 0}>
        {/* Actual drawn with a plan: a separate ink fill at its exact height (none for a zero-length actual), which may spill past the outline. */}
        <div
          class={classNames("wk-fill", running() && "wk-fill--running", ...cutClasses(item().actual))}
          data-running={running() ? "true" : undefined}
          style={{
            top: `${item().actual?.top ?? 0}px`,
            height: `${item().actual?.height ?? 0}px`,
            ...lanePosition(item()),
          }}
        />
      </Show>
      <For each={item().conflicts.boxes}>
        {(box) => (
          <div
            class="wk-conflict"
            data-testid="sleep-conflict"
            aria-hidden="true"
            style={{ ...verticalPosition(box), ...lanePosition(item()) }}
          />
        )}
      </For>
      <button
        type="button"
        class={classNames(
          "wk-item",
          conflict() > 0 && "wk-item--conflict",
          item().text.short && "wk-item--short",
          item().text.compact && "wk-item--compact",
          item().text.inverted && "wk-item--inverted",
          actualOnly() && "wk-item--actual-only",
          running() && "wk-item--running",
          missed() && "wk-item--missed",
          selected() && "wk-item--selected",
          dragging() && "wk-item--dragging",
          ...cutClasses(primary()),
        )}
        aria-label={itemLabel(occ(), item().carried, live(), tally())}
        {...aheadAttributes(item())}
        title={tooltip()}
        aria-current={selected() ? "true" : undefined}
        data-item-id={occ().item_id}
        data-date={occ().date}
        style={{
          top: `${primary()?.top ?? 0}px`,
          height: `${Math.max(primary()?.height ?? 0, MIN_BOX_PX)}px`,
          "--wk-pad-top": `${item().text.padTop}px`,
          ...lanePosition(item()),
        }}
        onPointerDown={pressed}
        onClick={() => {
          // The click that ends a drag (or a cancelled one) is not a selection.
          if (!props.drag?.consumeClick()) props.onSelect(occ().item_id, occ().date);
        }}
      >
        <span class="wk-title">{occ().title}</span>
        <span
          class={classNames("wk-sub", conflict() > 0 && !conflictOwnLine() && "wk-sub--danger", tallyShown() && "wk-sub--tally")}
        >
          <Show when={tallyShown()} fallback={second()}>
            {(text) => (
              <>
                <span class="wk-sub-text">{second()}</span>
                <span class="wk-tally" data-testid="block-tally" aria-hidden="true">
                  {text()}
                </span>
              </>
            )}
          </Show>
        </span>
        <Show when={conflictOwnLine()}>
          <span class="wk-sub wk-sub--danger">{conflictText()}</span>
        </Show>
        <Show when={resizableTop()}>
          <span class="wk-resize-top" data-testid="resize-top-handle" aria-hidden="true" />
        </Show>
        <Show when={resizable()}>
          <span class="wk-resize" data-testid="resize-handle" aria-hidden="true" />
        </Show>
      </button>
    </>
  );
}
