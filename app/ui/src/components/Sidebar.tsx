import { Show } from "solid-js";
import type { DateString, Minutes } from "../lib/dates";
import { classNames } from "../lib/classNames";
import type { ViewMode } from "../lib/view";
import type { StatRow, WeekStats as WeekStatsData } from "../lib/weekStats";
import type { Todos } from "../state/todos";
import { Button } from "./Button";
import { TodoSections } from "./TodoSections";
import { WeekStats } from "./WeekStats";

/** Element id of the sidebar, for the Todos button's `aria-controls`. */
export const SIDEBAR_ID = "sidebar";

/** Props for {@link Sidebar}. */
export interface SidebarProps {
  /** The todo lists and their actions. */
  todos: Todos;
  /** The core's week numbers for the "This week" block. */
  stats: WeekStatsData;
  /** The plugins' rows of the "This week" block. */
  pluginRows?: readonly StatRow[];
  /** How many plugins are installed, for the footer. */
  pluginCount?: number;
  /** How many plugins are not healthy, flagged in the footer. */
  degradedCount?: number;
  /** Any date of the week the numbers are for. */
  week: DateString;
  /** Today, to tell the current week from another. */
  today: DateString;
  /** The view on screen, which the plugins' rows summarise (see {@link WeekStats}). */
  mode?: ViewMode;
  /** The selected day. */
  selected?: DateString;
  /** Open an occurrence in the detail panel and show its day (a click on a scheduled todo's block). */
  onOpenTodo: (itemId: string, date: DateString, startMin: Minutes) => void;
  /** "Add work time" in the not-fit notice: put this text into quick-add and focus it. */
  onAddWorkTime: (text: string) => void;
  /** Narrow window: the sidebar is a drawer, shown while this is true. */
  drawerOpen?: boolean;
  /** Called by the drawer's close button. */
  onCloseDrawer?: () => void;
  /** Receives the drawer's close button, to move focus to it when the drawer opens. */
  closeRef?: (el: HTMLButtonElement) => void;
}

/**
 * Left sidebar: brand, todo sections (Carried over, Inbox, Scheduled, Done),
 * the "This week" stats and the storage footer ("Saved locally · 4 plugins"). In a narrow window it is a
 * drawer over the calendar (see `createDrawer`) and gets a close button.
 */
export function Sidebar(props: SidebarProps) {
  return (
    <aside id={SIDEBAR_ID} class={classNames("sidebar", props.drawerOpen && "open")} aria-label="Sidebar">
      <div class="sb-top">
        <p class="sb-brand">Diurna</p>
        <Button
          variant="ghost"
          size="sm"
          icon
          class="sb-close"
          aria-label="Close todos"
          ref={props.closeRef}
          onClick={() => props.onCloseDrawer?.()}
        >
          ×
        </Button>
      </div>
      <div class="sb-body">
        <TodoSections todos={props.todos} today={props.today} onOpen={props.onOpenTodo} onAddWorkTime={props.onAddWorkTime} />
      </div>
      <WeekStats stats={props.stats} pluginRows={props.pluginRows} week={props.week} today={props.today} mode={props.mode} selected={props.selected} />
      <footer class="sb-footer">
        <span>
          Saved locally
          {(props.pluginCount ?? 0) > 0 && ` · ${props.pluginCount} plugin${props.pluginCount === 1 ? "" : "s"}`}
        </span>
        <Show when={(props.degradedCount ?? 0) > 0}>
          <span class="sb-degraded">· {props.degradedCount} degraded</span>
        </Show>
      </footer>
    </aside>
  );
}
