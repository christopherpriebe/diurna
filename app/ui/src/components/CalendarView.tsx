import { Match, Show, Switch } from "solid-js";
import type { QuickReading } from "../lib/api";
import type { BlockTally } from "../lib/blockTally";
import { type Clock, type DateString, weekDays, weekStart } from "../lib/dates";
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
            running={props.data.running()}
            selectedKey={props.selectedKey}
            onSelect={props.onSelect}
          />
        </Match>
      </Switch>
    </main>
  );
}
