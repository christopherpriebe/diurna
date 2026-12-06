import { Show } from "solid-js";
import type { RunningPill as Pill } from "../lib/running";
import { todosButtonLabel } from "../lib/todos";
import { type ViewMode, VIEW_MODES, modeLabel } from "../lib/view";
import { Button } from "./Button";
import { Kbd } from "./Kbd";
import { RunningPill } from "./RunningPill";
import { Segmented } from "./Segmented";
import { SIDEBAR_ID } from "./Sidebar";

/** Props for {@link Toolbar}. */
export interface ToolbarProps {
  /** Title of the visible range, e.g. `Oct 12 – 18, 2026`. */
  title: string;
  /** The mode shown; names the unit of the prev / next buttons. */
  mode: ViewMode;
  /** Called when the user picks another mode in the view switch. */
  onModeChange: (mode: ViewMode) => void;
  /** Narrow window: the view switch drops its Week option (the day view takes its place). */
  narrow?: boolean;
  /** Called by the previous button. */
  onPrev: () => void;
  /** Called by the Today button. */
  onToday: () => void;
  /** Called by the next button. */
  onNext: () => void;
  /** Called by the Search button. */
  onSearch: () => void;
  /** The running timer, shown as a pill at the start of the buttons; without it there is no pill. */
  running?: Pill | null;
  /** Called when the pill is clicked: show the running occurrence. */
  onOpenRunning?: () => void;
  /** Called by the pill's Stop button. */
  onStopRunning?: () => void;
  /** Narrow window: called by the Todos button, which opens the todo drawer (the drawer's close button, the scrim and Escape close it, as it is modal). Without it there is no button. */
  onTodos?: () => void;
  /** Number of open todos, written on the Todos button. */
  openTodos?: number;
  /** Whether the todo drawer is open (`aria-expanded` of the Todos button). */
  todosOpen?: boolean;
  /** Called by the Zoom in button. Without it there are no zoom buttons; they are not shown in the month view, which has no hours. */
  onZoomIn?: () => void;
  /** Called by the Zoom out button. */
  onZoomOut?: () => void;
  /** Whether a taller level exists; the Zoom in button is marked unavailable when not. */
  canZoomIn?: boolean;
  /** Whether a smaller level exists; the Zoom out button is marked unavailable when not. */
  canZoomOut?: boolean;
  /** Called by the Settings button. Without it there is no button. */
  onSettings?: () => void;
  /** Receives the Settings button, to give focus back to it when Settings closes. */
  settingsRef?: (el: HTMLButtonElement) => void;
  /** Receives the Todos button, to give focus back to it when the drawer closes. */
  todosRef?: (el: HTMLButtonElement) => void;
}

/** The shortcut key of each mode, as shown on the view switch. */
const MODE_KEYS: Readonly<Record<ViewMode, string>> = { day: "D", week: "W", month: "M" };

const MODE_OPTIONS = VIEW_MODES.map((mode) => ({
  value: mode,
  label: modeLabel(mode),
  hint: MODE_KEYS[mode],
  shortcut: MODE_KEYS[mode].toLowerCase(),
}));

/**
 * Top toolbar of the main column: previous / Today / next, the range title,
 * the Day / Week / Month switch and the Search button, and, while a timer
 * runs, its pill with a Stop button. The day and week views add Zoom out / Zoom
 * in buttons for the grid's hour height (D94). Shortcuts are shown on
 * the buttons they belong to. A narrow window adds a Todos button (with the
 * open count) that opens the todo drawer.
 */
export function Toolbar(props: ToolbarProps) {
  return (
    <header class="toolbar">
      <div class="toolbar-bar">
        <div class="toolbar-nav">
          <Button
            size="sm"
            icon
            aria-label={`Previous ${props.mode}`}
            aria-keyshortcuts="ArrowLeft"
            title="Previous (←)"
            onClick={() => props.onPrev()}
          >
            ‹
          </Button>
          <Button
            size="sm"
            aria-label="Today"
            aria-keyshortcuts="t"
            onClick={() => props.onToday()}
          >
            <span aria-hidden="true">Today</span>
            <Kbd class="toolbar-key" aria-hidden="true">
              T
            </Kbd>
          </Button>
          <Button
            size="sm"
            icon
            aria-label={`Next ${props.mode}`}
            aria-keyshortcuts="ArrowRight"
            title="Next (→)"
            onClick={() => props.onNext()}
          >
            ›
          </Button>
        </div>
        <h1 class="toolbar-title">{props.title}</h1>
        <div class="toolbar-end">
          <Show when={props.running}>
            {(pill) => <RunningPill pill={pill()} onOpen={() => props.onOpenRunning?.()} onStop={() => props.onStopRunning?.()} />}
          </Show>
          <Show when={props.onZoomIn && props.onZoomOut && props.mode !== "month"}>
            <div class="toolbar-zoom">
              <Button
                size="sm"
                icon
                aria-label="Zoom out"
                aria-keyshortcuts="-"
                aria-disabled={props.canZoomOut === false ? "true" : undefined}
                title="Zoom out (-)"
                onClick={() => props.canZoomOut !== false && props.onZoomOut?.()}
              >
                −
              </Button>
              <Button
                size="sm"
                icon
                aria-label="Zoom in"
                aria-keyshortcuts="= Plus"
                aria-disabled={props.canZoomIn === false ? "true" : undefined}
                title="Zoom in (=)"
                onClick={() => props.canZoomIn !== false && props.onZoomIn?.()}
              >
                +
              </Button>
            </div>
          </Show>
          <Segmented
            aria-label="View"
            options={props.narrow ? MODE_OPTIONS.filter((o) => o.value !== "week") : MODE_OPTIONS}
            value={props.mode}
            onChange={props.onModeChange}
          />
          <Button
            size="sm"
            class="toolbar-search"
            aria-label="Search"
            aria-keyshortcuts="Meta+K"
            onClick={() => props.onSearch()}
          >
            <span aria-hidden="true">Search</span>
            <span class="toolbar-keys" aria-hidden="true">
              <Kbd>⌘</Kbd>
              <Kbd>K</Kbd>
            </span>
          </Button>
          <Show when={props.onSettings}>
            <Button
              size="sm"
              class="toolbar-settings"
              ref={props.settingsRef}
              aria-label="Settings"
              aria-keyshortcuts="Meta+, ,"
              title="Settings (,)"
              onClick={() => props.onSettings?.()}
            >
              <span aria-hidden="true">Settings</span>
              <Kbd class="toolbar-key" aria-hidden="true">
                ,
              </Kbd>
            </Button>
          </Show>
          <Show when={props.narrow && props.onTodos}>
            <Button
              size="sm"
              class="toolbar-todos"
              aria-controls={SIDEBAR_ID}
              aria-expanded={props.todosOpen === true}
              ref={props.todosRef}
              onClick={() => props.onTodos?.()}
            >
              {todosButtonLabel(props.openTodos ?? 0)}
            </Button>
          </Show>
        </div>
      </div>
    </header>
  );
}
