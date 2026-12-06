import { For, Show, createMemo } from "solid-js";
import type { DayWarning, Occurrence } from "../lib/api";
import {
  type Clock,
  type DateString,
  WEEKDAY_LABELS,
  dateOf,
  isToday,
  longDayLabel,
  minutesOf,
  monthStart,
  parseDate,
} from "../lib/dates";
import { occurrenceKey } from "../lib/detailLabel";
import { itemLabel } from "../lib/itemLabel";
import type { Stamp } from "../lib/layout";
import { planEnded } from "../lib/layout";
import { type IsBackground, cellLimit, itemsByDate, loggedSleep } from "../lib/monthItems";
import { formatTime } from "../lib/time";
import { formatDuration } from "../lib/timeInput";
import { monthGrid } from "../lib/view";
import type { GridDrop } from "../state/gridEdit";
import { useNow } from "../state/minuteClock";
import { type MonthDrag, createMonthDrag } from "../state/monthDrag";
import { ByKey } from "./ByKey";
import { WarningDot, WarningText } from "./WarningDot";

/** Props for {@link MonthGrid}. */
export interface MonthGridProps {
  /** The selected date; its month is shown, as whole Monday-start weeks. */
  selected: DateString;
  /** Occurrences loaded for the month grid. */
  occurrences: readonly Occurrence[];
  /** Source of "now": today's cell and muting of missed plans. */
  clock: Clock;
  /** Called when an item is activated, with its id and occurrence date. */
  onSelect: (itemId: string, date: DateString) => void;
  /** `id@date` of the selected occurrence; its entry is highlighted. */
  selectedKey?: string | null;
  /** Called when a day is opened in the day view (its number, or "N more"). */
  onOpenDay: (date: DateString) => void;
  /** Called when a day cell is clicked, to select that date. */
  onSelectDay: (date: DateString) => void;
  /** Compact layout for a narrow window: dots instead of text, up to eight items per day. */
  narrow?: boolean;
  /** Whether an item type is a background layer (a night of sleep): such items are not listed, the cell shows the sleep logged for the night instead. */
  isBackground?: IsBackground;
  /** The plugins' warnings about a day, worst first; a day with some gets a dot in its header and its number button is described by them (D49). */
  warnings?: (date: DateString) => DayWarning[];
  /**
   * Called when an item chip was dragged onto another day's cell and dropped (D123), with the same drop as the week grid's.
   * Without it, and in a narrow window (where items are dots), the chips cannot be dragged.
   */
  onDragItem?: (drop: GridDrop) => Promise<unknown> | void;
}

/**
 * The month view in the Ink language: a weekday row and one cell per day with
 * its number, up to three items (eight when narrow) and an "N more" button.
 * Outline dots are plans, solid dots are items with an actual logged; a night
 * of sleep is not an item but the duration logged, beside the day number; a day
 * a plugin warns about carries a dot toned by the worst severity (as in the
 * week's day headers); days outside the month are dimmed, today carries an ink
 * number and the selected day an ink ring. With `onDragItem` a chip can be dragged onto another cell to move its item
 * to that day (D123, see `createMonthDrag`): the chip stays faint, the cell under the pointer is ringed and tinted and
 * holds a solid copy of the chip until the move has landed.
 */
export function MonthGrid(props: MonthGridProps) {
  const now = useNow(props.clock);
  const stamp = createMemo<Stamp>(() => ({ date: dateOf(now()), minutes: minutesOf(now()) }));
  // Keyed on the month, not the selected date, so selecting a day rebuilds nothing.
  const firstOfMonth = createMemo(() => monthStart(props.selected));
  const grid = createMemo(() => monthGrid(firstOfMonth()));
  const background = (typeId: string) => props.isBackground?.(typeId) ?? false;
  const byDate = createMemo(() => itemsByDate(props.occurrences, grid().days, background));
  const sleep = createMemo(() => loggedSleep(props.occurrences, grid().days, background));
  const month = () => parseDate(firstOfMonth()).month;
  const rows = createMemo(() =>
    Array.from({ length: grid().rows }, (_, r) => grid().days.slice(r * 7, r * 7 + 7)),
  );

  let gridElement: HTMLDivElement | undefined;
  const drag = createMonthDrag({ grid: () => gridElement, onDrop: (drop) => props.onDragItem?.(drop) });
  /** A chip can be dragged with a handler to drop on, and where items are chips and not dots. */
  const draggable = () => props.onDragItem !== undefined && !props.narrow;

  return (
    <section
      class="mo"
      classList={{ "mo--narrow": props.narrow }}
      aria-label="Month view"
      data-drag={drag.dragging() ? "move" : undefined}
    >
      <div
        class="mo-grid"
        ref={(el) => {
          gridElement = el;
          drag.guardTouch(el);
        }}
        role="table"
        aria-label="Month"
        style={{ "grid-template-rows": `auto repeat(${grid().rows}, minmax(var(--mo-row-min), 1fr))` }}
      >
        <div class="mo-row mo-row--head" role="row">
          <For each={WEEKDAY_LABELS}>
            {(label) => (
              <div class="mo-dow" role="columnheader">
                {label}
              </div>
            )}
          </For>
        </div>
        <For each={rows()}>
          {(week) => (
            <div class="mo-row" role="row">
              <For each={week}>
                {(date) => (
                  <DayCell
                    date={date}
                    inMonth={parseDate(date).month === month()}
                    selected={date === props.selected}
                    today={isToday(date, () => now())}
                    items={byDate().get(date) ?? []}
                    sleep={sleep().get(date) ?? null}
                    warnings={props.warnings?.(date) ?? []}
                    stamp={stamp}
                    selectedKey={props.selectedKey}
                    onSelect={props.onSelect}
                    onOpenDay={props.onOpenDay}
                    onSelectDay={props.onSelectDay}
                    drag={draggable() ? drag : undefined}
                    limit={cellLimit(props.narrow ?? false)}
                  />
                )}
              </For>
            </div>
          )}
        </For>
      </div>
    </section>
  );
}

/** Props for {@link DayCell}. */
interface DayCellProps {
  date: DateString;
  /** Whether the date belongs to the shown month (else it is dimmed). */
  inMonth: boolean;
  selected: boolean;
  today: boolean;
  /** The day's items, in display order; only the first `limit` are listed. */
  items: readonly Occurrence[];
  /** Minutes of sleep logged for the night filed under this date, if any. */
  sleep: number | null;
  /** The plugins' warnings about this day, worst first. */
  warnings: readonly DayWarning[];
  /** "Now" for muting missed plans. */
  stamp: () => Stamp;
  selectedKey?: string | null;
  onSelect: (itemId: string, date: DateString) => void;
  onOpenDay: (date: DateString) => void;
  onSelectDay: (date: DateString) => void;
  /** The drag controller when the chips can be dragged (D123). */
  drag?: MonthDrag;
  limit: number;
}

/**
 * One day of the month grid. The cell click is a pointer convenience; the
 * number button is the keyboard path to the day.
 */
function DayCell(props: DayCellProps) {
  const shown = () => props.items.slice(0, props.limit);
  const hidden = () => props.items.length - props.limit;
  const descriptionId = () => `mo-warnings-${props.date}`;
  return (
    <div
      class="mo-cell"
      classList={{
        "mo-cell--out": !props.inMonth,
        "mo-cell--today": props.today,
        "mo-cell--sel": props.selected,
        "mo-cell--drop": props.drag?.target() === props.date,
      }}
      role="cell"
      aria-current={props.today ? "date" : undefined}
      data-date={props.date}
      onClick={(e) => {
        if ((e.target as HTMLElement).closest("button")) return;
        // The click that ends a drag is not a click on the day it was released over.
        if (props.drag?.consumeClick()) return;
        props.onSelectDay(props.date);
      }}
    >
      <div class="mo-head">
        <button
          type="button"
          class="mo-num"
          aria-describedby={props.warnings.length > 0 ? descriptionId() : undefined}
          aria-label={`Open ${longDayLabel(props.date)}`}
          onClick={() => props.onOpenDay(props.date)}
        >
          {parseDate(props.date).day}
          {/* Inside the button, so it is read only as the button's description (its name is the aria-label). */}
          <WarningText warnings={props.warnings} id={descriptionId()} />
        </button>
        <Show when={props.selected}>
          <span class="visually-hidden">Selected</span>
        </Show>
        <Show when={props.sleep !== null}>
          <span class="mo-sleep numeral" title="Sleep logged that night">
            <span class="visually-hidden">Sleep logged that night: </span>
            {formatDuration(props.sleep ?? 0)}
          </span>
        </Show>
        <WarningDot warnings={props.warnings} base="mo-warn" />
      </div>
      <Show when={props.drag?.target() === props.date ? props.drag?.dragging() : null}>
        {(moving) => (
          // Where the item would land: solid and with the selected look, never dashed (a proposal). Not in the tree: the real chip is.
          <div class="mo-item mo-item--selected mo-drag" aria-hidden="true" data-testid="month-drag-preview">
            <span class="mo-dot" aria-hidden="true" />
            <span class="mo-text">
              <span class="mo-time">{formatTime(moving().plan.start)}</span> {moving().title}
            </span>
          </div>
        )}
      </Show>
      {/* Keyed by occurrence, so a reload (⌘Z, the minute tick) keeps the button that has keyboard focus. */}
      <ByKey items={shown()} key={(o) => occurrenceKey(o.item_id, o.date)}>
        {(item) => {
          const done = () => item().actual !== null;
          const missed = () => !done() && planEnded(item(), props.stamp());
          const selected = () => props.selectedKey === occurrenceKey(item().item_id, item().date);
          const dragged = () => props.drag?.dragging()?.key === occurrenceKey(item().item_id, item().date);
          const pressed = (e: PointerEvent & { currentTarget: HTMLButtonElement }) =>
            props.drag?.press(e, {
              element: e.currentTarget,
              itemId: item().item_id,
              date: item().date,
              title: item().title,
              plan: { start: item().planned.start, duration: item().planned.end - item().planned.start },
            });
          return (
            <button
              type="button"
              class="mo-item"
              classList={{
                "mo-item--done": done(),
                "mo-item--missed": missed(),
                "mo-item--selected": selected(),
                "mo-item--dragging": dragged(),
              }}
              aria-label={itemLabel(item())}
              aria-current={selected() ? "true" : undefined}
              title={item().title}
              data-item-id={item().item_id}
              data-date={item().date}
              onPointerDown={props.drag ? pressed : undefined}
              onClick={() => {
                // The click that ends a drag (or a cancelled one) is not a selection.
                if (!props.drag?.consumeClick()) props.onSelect(item().item_id, item().date);
              }}
            >
              <span class="mo-dot" aria-hidden="true" />
              <span class="mo-text">
                <span class="mo-time">{formatTime(item().planned.start)}</span> {item().title}
              </span>
            </button>
          );
        }}
      </ByKey>
      <Show when={hidden() > 0}>
        <button
          type="button"
          class="mo-more"
          aria-label={`${hidden()} more on ${longDayLabel(props.date)}`}
          onClick={() => props.onOpenDay(props.date)}
        >
          {hidden()} more
        </button>
      </Show>
    </div>
  );
}
