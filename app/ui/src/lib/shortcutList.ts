/**
 * The list of keyboard shortcuts shown in Settings → Keyboard. It is built
 * from the key tables of `lib/shortcuts` (the ones the app listens with), so a
 * shortcut added there shows up here; only the area and the wording of each
 * action are written by hand, and `ACTIONS` being a `Record` over every
 * action makes the compiler ask for them.
 *
 * @module
 */
import {
  ALT_KEYS,
  ALT_SHIFT_KEYS,
  COMMAND_LINE_ALT_KEYS,
  COMMAND_LINE_PLAIN_KEYS,
  type CommandLineKeyAction,
  MOD_KEYS,
  PLAIN_KEYS,
  SHIFT_KEYS,
  type ShortcutAction,
  TODO_ALT_KEYS,
  TODO_PLAIN_KEYS,
  type TodoKeyAction,
} from "./shortcuts";

/** What one action is called and where it is listed. */
interface ActionInfo {
  area: string;
  label: string;
}

/** The areas of the list, in display order. */
const AREAS = ["Add and find", "Command line", "View", "Todos", "Proposals", "Selected item", "Edit and settings"] as const;

/** Every action the list shows: the global shortcuts, the keys of the command line and those of a todo row. */
type ListedAction = ShortcutAction | TodoKeyAction | CommandLineKeyAction;

/** Every action with its area and wording; a `Record`, so a new action cannot be left out. */
const ACTIONS: Record<ListedAction, ActionInfo> = {
  quickAdd: { area: "Add and find", label: "Add an item with the command line" },
  search: { area: "Add and find", label: "Search items, notes and todos" },
  slashCommands: { area: "Command line", label: "Commands and types" },
  typePicker: { area: "Command line", label: "Type picker" },
  day: { area: "View", label: "Day view" },
  week: { area: "View", label: "Week view" },
  month: { area: "View", label: "Month view" },
  prev: { area: "View", label: "Previous day, week or month" },
  next: { area: "View", label: "Next day, week or month" },
  today: { area: "View", label: "Go to today" },
  zoomIn: { area: "View", label: "Taller hours (zoom in)" },
  zoomOut: { area: "View", label: "Shorter hours (zoom out)" },
  zoomReset: { area: "View", label: "Reset the zoom" },
  collapseTodo: { area: "Todos", label: "Collapse a todo, or go up to its parent" },
  expandTodo: { area: "Todos", label: "Expand a todo, or go to its first subtask" },
  indentTodo: { area: "Todos", label: "Indent under the previous todo" },
  outdentTodo: { area: "Todos", label: "Outdent to the level of its parent" },
  nextProposal: { area: "Proposals", label: "Next proposal" },
  prevProposal: { area: "Proposals", label: "Previous proposal" },
  acceptProposal: { area: "Proposals", label: "Accept the open proposal" },
  editProposal: { area: "Proposals", label: "Edit the open proposal" },
  dismissProposal: { area: "Proposals", label: "Dismiss the open proposal" },
  acceptAll: { area: "Proposals", label: "Accept all proposals" },
  toggleTimer: { area: "Selected item", label: "Start or stop the timer" },
  nudgeEarlier: { area: "Selected item", label: "Move 15 minutes earlier" },
  nudgeLater: { area: "Selected item", label: "Move 15 minutes later" },
  dayEarlier: { area: "Selected item", label: "Move to the previous day" },
  dayLater: { area: "Selected item", label: "Move to the next day" },
  shorter: { area: "Selected item", label: "Make 15 minutes shorter" },
  longer: { area: "Selected item", label: "Make 15 minutes longer" },
  deleteItem: { area: "Selected item", label: "Delete" },
  undo: { area: "Edit and settings", label: "Undo the last change" },
  settings: { area: "Edit and settings", label: "Open or close Settings" },
};

/** One shortcut: an action and the key combinations that trigger it. */
export interface ShortcutRow {
  /** The action, as `resolveShortcut` names it (or the todo row's key action). */
  action: ListedAction;
  /** What it does. */
  label: string;
  /** Alternative combinations; each is the key caps to show, in order (`["⌘", "K"]`). */
  combos: string[][];
}

/** A named area of the list. */
export interface ShortcutGroup {
  /** The area's heading. */
  area: string;
  /** Its shortcuts. */
  rows: ShortcutRow[];
}

/** Key caps for keys whose name is not what is drawn on the cap. */
const ARROWS: Record<string, string> = { ArrowLeft: "←", ArrowRight: "→", ArrowDown: "↓", ArrowUp: "↑", Delete: "Del", Backspace: "⌫" };

/** How a `KeyboardEvent.key` value of the tables is drawn on a key cap. */
export function keyLabel(key: string): string {
  return ARROWS[key] ?? key.toUpperCase();
}

/** The shortcuts by area: plain keys first for each action, then Shift, ⌘ and ⌥ (Alt) combinations. */
export function shortcutGroups(): ShortcutGroup[] {
  const combos = new Map<ListedAction, string[][]>();
  const add = (table: Readonly<Record<string, ListedAction>>, prefix: string[]) => {
    for (const [key, action] of Object.entries(table)) {
      combos.set(action, [...(combos.get(action) ?? []), [...prefix, keyLabel(key)]]);
    }
  };
  add(PLAIN_KEYS, []);
  add(SHIFT_KEYS, ["⇧"]);
  add(MOD_KEYS, ["⌘"]);
  add(ALT_KEYS, ["⌥"]);
  add(ALT_SHIFT_KEYS, ["⌥", "⇧"]);
  add(TODO_PLAIN_KEYS, []);
  add(TODO_ALT_KEYS, ["⌥"]);
  add(COMMAND_LINE_PLAIN_KEYS, []);
  add(COMMAND_LINE_ALT_KEYS, ["⌥"]);
  return AREAS.map((area) => ({
    area,
    rows: (Object.keys(ACTIONS) as ListedAction[])
      .filter((action) => ACTIONS[action].area === area && combos.has(action))
      .map((action) => ({ action, label: ACTIONS[action].label, combos: combos.get(action) ?? [] })),
  }));
}
