import { Match, Show, Switch } from "solid-js";
import type { QuickReading } from "../lib/api";
import type { BlockTally } from "../lib/blockTally";
import { type Clock, type DateString, type Minutes, weekDays, weekStart } from "../lib/dates";
import type { SlotSelection } from "../lib/itemDrag";
import type { GridWindow } from "../lib/layout";
import type { GridDrop } from "../state/gridEdit";
import type { PluginView } from "../state/plugins";
import type { RangeData } from "../state/rangeData";
import type { ViewState } from "../state/view";
import { Button } from "./Button";
import { MonthGrid } from "./MonthGrid";
import { WeekGrid } from "./WeekGrid";

/** Props for {@link CalendarView}. */
export interface CalendarViewProps {
  /** Which mode and date to show; it also receives the month view's navigation. */
  view: ViewState;
  /** The loaded occurrences of the data range (the whole week in the day view, D81), and the state of the load. */
  data: RangeData;
  /** Source of "now" for the views. */
  clock: Clock;
  /** Called when an item is activated, with its id and occurrence date. */
  onSelect: (itemId: string, date: DateString) => void;
  /** `id@date` of the selected occurrence, highlighted in the grids. */
  selectedKey?: string | null;
  /** The quick-add reading to preview on the day and week grids (the month view has no preview). */
  preview?: QuickReading | null;
  /** The plugin state the views draw (overhead, sleep, warnings). */
  plugins?: PluginView;
  /** The todo figures a task block's box adds to its second line; the day and week grids draw them. */
  blockTally?: (itemId: string, date: DateString) => BlockTally | null;
  /** The hours and scale of the day and week grids (D94); the whole day at 36px per hour without it. */
  window?: GridWindow;
  /** Called when an empty part of a day or week column is clicked, with the date and minute of the slot (D90); the month view has no slots. */
  onPickSlot?: (date: DateString, minute: Minutes) => void;
  /** Called when an item box on the day or week grid, or a chip in the month view (D123), was dragged and dropped (D101); without it they cannot be dragged. */
  onDragItem?: (drop: GridDrop) => Promise<unknown> | void;
  /** Called when a drag on an empty part of a day or week column ended on a range of that day (D103); without it such a press is not a drag. */
  onPickRange?: (range: SlotSelection) => void;
  /** The range the last drag selected, drawn on the day and week grids until the caller drops it (D103). */
  selection?: SlotSelection | null;
}

/**
 * The `main` landmark of the app: the day, week or month view of
 * `props.view`, fed with `props.data`. A failed load shows a strip above the
 * view, with a Retry button, and leaves the view in place.
 */
export function CalendarView(props: CalendarViewProps) {
  return (
    <main class="main" aria-label="Calendar" tabIndex={-1}>
      <Show when={props.data.error()}>
        {(error) => (
          <div class="wk-error" role="alert">
            <span class="wk-error-msg">
              Could not load this {props.view.mode()}: {error().message}
            </span>
            <Button size="sm" onClick={props.data.reload}>
              Retry
            </Button>
          </div>
        )}
      </Show>
      <Switch>
        <Match when={props.view.mode() === "month"}>
          <MonthGrid
            selected={props.view.selected()}
            occurrences={props.data.occurrences()}
            clock={props.clock}
            onSelect={props.onSelect}
            selectedKey={props.selectedKey}
            onOpenDay={props.view.openDay}
            // In a narrow window a tap on a cell opens that day instead of only selecting it.
            onSelectDay={props.view.narrow() ? props.view.openDay : props.view.select}
            narrow={props.view.narrow()}
            isBackground={props.plugins?.isBackground}
            warnings={props.plugins?.dayWarnings}
            onDragItem={props.onDragItem}
          />
        </Match>
        <Match when={props.view.mode() === "day"}>
          <WeekGrid
            label="Day"
            days={props.view.days()}
            headerDays={weekDays(weekStart(props.view.selected()))}
            selected={props.view.selected()}
            onSelectDay={props.view.select}
            occurrences={props.data.occurrences()}
            clock={props.clock}
            scrollRequest={props.view.scrollRequest()}
            scrollTarget={props.view.scrollTarget()}
            scrollMemory={props.view.scrollMemory}
            preview={props.preview}
            plugins={props.plugins}
            blockTally={props.blockTally}
            onPickSlot={props.onPickSlot}
            onDragItem={props.onDragItem}
            onPickRange={props.onPickRange}
            selection={props.selection}
            window={props.window}
            running={props.data.running()}
            selectedKey={props.selectedKey}
            onSelect={props.onSelect}
          />
        </Match>
        <Match when={props.view.mode() === "week"}>
          <WeekGrid
            days={props.view.days()}
            selected={props.view.selected()}
            onSelectDay={props.view.select}
            occurrences={props.data.occurrences()}
            clock={props.clock}
            scrollRequest={props.view.scrollRequest()}
            scrollTarget={props.view.scrollTarget()}
            scrollMemory={props.view.scrollMemory}
            preview={props.preview}
            plugins={props.plugins}
            blockTally={props.blockTally}
            onPickSlot={props.onPickSlot}
            onDragItem={props.onDragItem}
            onPickRange={props.onPickRange}
            selection={props.selection}
            window={props.window}
            running={props.data.running()}
            selectedKey={props.selectedKey}
            onSelect={props.onSelect}
          />
        </Match>
      </Switch>
    </main>
  );
}
