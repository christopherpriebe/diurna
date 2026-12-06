/**
 * Global keyboard shortcuts, as in the prototype: single keys that act on the
 * calendar unless the user is typing or holding a modifier, plus ⌘K / Ctrl+K
 * which works everywhere and ⌘Z / Ctrl+Z (undo), which leaves text fields to
 * their own undo.
 */

/** What a shortcut asks the app to do. */
export type ShortcutAction =
  | "quickAdd"
  | "search"
  | "day"
  | "week"
  | "month"
  | "prev"
  | "next"
  | "today"
  | "undo"
  | "nextProposal"
  | "prevProposal"
  | "acceptProposal"
  | "editProposal"
  | "dismissProposal"
  | "acceptAll"
  | "settings"
  | "toggleTimer"
  | "deleteItem"
  | "nudgeEarlier"
  | "nudgeLater"
  | "dayEarlier"
  | "dayLater"
  | "shorter"
  | "longer"
  | "zoomIn"
  | "zoomOut"
  | "zoomReset";

/**
 * What a key does on a todo row's checkbox. These are not global shortcuts
 * (`resolveShortcut` never returns them): `TodoRow` handles them, and
 * Settings → Keyboard lists them from the tables below.
 */
export type TodoKeyAction = "collapseTodo" | "expandTodo" | "indentTodo" | "outdentTodo";

/** Keys with the focus on a todo's checkbox: ← collapses (or goes up to the parent), → expands (or goes into the subtasks). */
export const TODO_PLAIN_KEYS: Readonly<Record<string, TodoKeyAction>> = {
  ArrowLeft: "collapseTodo",
  ArrowRight: "expandTodo",
};

/** Keys with Alt held on any of a todo row's controls: → indents under the previous todo, ← outdents. */
export const TODO_ALT_KEYS: Readonly<Record<string, TodoKeyAction>> = {
  ArrowRight: "indentTodo",
  ArrowLeft: "outdentTodo",
};

/**
 * What a key does in the command line's input. These are not global shortcuts
 * (`resolveShortcut` never returns them): `CommandLine` handles them, and
 * Settings → Keyboard lists them from the tables below.
 */
export type CommandLineKeyAction = "slashCommands" | "typePicker";

/** Keys typed in the command line: `/` as the first character starts a command and lists the commands and types. */
export const COMMAND_LINE_PLAIN_KEYS: Readonly<Record<string, CommandLineKeyAction>> = {
  "/": "slashCommands",
};

/** Keys with Alt held in the command line: ↓ opens the type picker (the combobox convention for opening its popup). */
export const COMMAND_LINE_ALT_KEYS: Readonly<Record<string, CommandLineKeyAction>> = {
  ArrowDown: "typePicker",
};

/** The slice of a `KeyboardEvent` that decides a shortcut; real events fit. */
export interface KeyInfo {
  /** The `KeyboardEvent.key` value, e.g. `"m"` or `"ArrowLeft"`. */
  key: string;
  /** ⌘ (Meta) is held. */
  metaKey: boolean;
  /** Ctrl is held. */
  ctrlKey: boolean;
  /** Alt (Option) is held. */
  altKey: boolean;
  /** Shift is held. */
  shiftKey: boolean;
  /** Where the key went; decides whether it is text input. */
  target: EventTarget | null;
}

/** Input types that take no text: a key typed into them is not text entry. */
const NON_TEXT_INPUTS = new Set(["checkbox", "radio", "button", "submit", "reset", "range", "color", "file", "image", "hidden"]);

/** Input types that use the arrow keys themselves (a radio group moves its choice, a slider its value). */
const ARROW_INPUTS = new Set(["radio", "range"]);

/**
 * Whether keys sent to `target` edit text, which then has an undo of its own:
 * a text-like input (not a checkbox, radio, button, range, ...), a textarea or
 * editable content. A select is not text entry.
 */
export function isTextEntry(target: EventTarget | null): boolean {
  const el = target as Partial<HTMLInputElement> | null;
  if (!el || typeof el.tagName !== "string") return false;
  if (el.tagName === "INPUT") return !NON_TEXT_INPUTS.has((el.type ?? "text").toLowerCase());
  return el.tagName === "TEXTAREA" || el.isContentEditable === true;
}

/**
 * Whether keys sent to `target` are typing that the plain shortcuts must not
 * take: text entry (see {@link isTextEntry}), a select (its letters pick an
 * option) or editable content. A checkbox, radio, button or slider is not:
 * the plain shortcuts work while one has focus (but see {@link usesArrows}).
 */
export function isTyping(target: EventTarget | null): boolean {
  const el = target as Partial<HTMLElement> | null;
  if (!el || typeof el.tagName !== "string") return false;
  return isTextEntry(target) || el.tagName === "SELECT";
}

/** ARIA widgets that move their value with the arrow keys and so own them, like a native radio or range: a radio button (the toolbar's Day / Week / Month, a segmented control), a slider, a tab. */
const ARROW_ROLES = "[role=radio],[role=slider],[role=tab]";

/** ARIA widgets whose own keys include Delete and Backspace (and Alt+arrows): the three above and a switch. */
const KEY_OWNER_ROLES = `${ARROW_ROLES},[role=switch]`;

/** The parts of the window that are not the calendar or the item panel: the item's keys do not act on what has focus there. */
const OTHER_REGIONS = ".sidebar,.toast-region,.toolbar";

/** Whether `target` is, or is inside, an element that matches `selector` (a target that is not a DOM element matches nothing). */
function within(target: EventTarget | null, selector: string): boolean {
  const el = target as Partial<Element> | null;
  return typeof el?.closest === "function" && el.closest(selector) !== null;
}

/** Whether `target` is a radio or a range input, or an ARIA radio, slider or tab, which move their value with the arrow keys. */
function usesArrows(target: EventTarget | null): boolean {
  const el = target as Partial<HTMLInputElement> | null;
  return (el?.tagName === "INPUT" && ARROW_INPUTS.has((el.type ?? "text").toLowerCase())) || within(target, ARROW_ROLES);
}

/** The actions on the item that the panel shows (D92): they are meant for the grid and the panel, not for any control in the window. */
const ITEM_ACTIONS: ReadonlySet<ShortcutAction> = new Set([
  "toggleTimer",
  "deleteItem",
  "nudgeEarlier",
  "nudgeLater",
  "dayEarlier",
  "dayLater",
  "shorter",
  "longer",
]);

/** The item's actions that move it to another day (D117): Alt with ← or →, which a todo row of the panel takes for indent and outdent. */
const DAY_ACTIONS: ReadonlySet<ShortcutAction> = new Set(["dayEarlier", "dayLater"]);

/** The item's actions that are a single key (D109): they act only where the item is in front of the user, see {@link itemActionAllowed}. */
const SINGLE_KEY_ITEM_ACTIONS: ReadonlySet<ShortcutAction> = new Set(["toggleTimer", "deleteItem"]);

/** The item panel (`aside` named "Item details") and the grid and month buttons of an occurrence (`data-item-id`): the places the item's single keys act from. */
const ITEM_PLACES = '[data-item-id],aside[aria-label="Item details"]';

/**
 * Controls inside the panel that a single key means something else on (D109): a todo's checkbox in "Todos for this block"
 * (`[data-todo-id]`, where Delete or `S` would otherwise delete the whole block or start its timer) and a plugin field's flag
 * checkbox (`.pa-check`).
 */
const OWN_CHECKBOXES = "[data-todo-id],.pa-check";

/**
 * Whether the focus is nowhere in particular: nothing, the page itself or the calendar region (`<main>`, where
 * `focusCalendar` puts it when the focused item is gone).
 */
function onNothing(target: EventTarget | null): boolean {
  const el = target as Partial<HTMLElement> | null;
  if (typeof el?.tagName !== "string") return true;
  return el.tagName === "BODY" || el.tagName === "HTML" || el.tagName === "MAIN";
}

/**
 * Whether the item's action `action` may act with focus on `target` (D92, D109).
 *
 * - `S`, Delete and Backspace (a single key, which a stray press must not turn into a deletion or a timer) act only
 *   with the focus on a grid or month item, inside the item panel, on the calendar region or with nothing focused;
 *   from any other control (the toolbar, the sidebar, the toasts, a day header, a ghost's card) they do nothing, and so
 *   they do not on a todo's checkbox or a plugin's flag checkbox inside the panel.
 * - The Alt arrows (a modifier combination, so no stray press) are refused in the sidebar, the toasts and the toolbar.
 *   Alt with ← or → (the move to another day, D117) is refused in a todo row as well, which takes those keys for itself.
 * - Delete, Backspace and the Alt arrows are also refused on an ARIA radio, slider, tab or switch (the panel's scope
 *   control, the toolbar's view switch): those keys are meant for the control, and one slip must not delete or move the item.
 */
function itemActionAllowed(action: ShortcutAction, target: EventTarget | null): boolean {
  if (SINGLE_KEY_ITEM_ACTIONS.has(action) && !onNothing(target) && !within(target, ITEM_PLACES)) return false;
  if (SINGLE_KEY_ITEM_ACTIONS.has(action) && within(target, OWN_CHECKBOXES)) return false;
  if (within(target, OTHER_REGIONS)) return false;
  // A todo row (in the panel's "Todos for this block") indents and outdents with Alt+→ / Alt+←, handled or not (the first row cannot indent): never the item's move.
  if (DAY_ACTIONS.has(action) && within(target, "li.todo")) return false;
  return action === "toggleTimer" || !within(target, KEY_OWNER_ROLES);
}

/** Plain keys (no modifier) and what they do. The proposal keys (G, A, E, X) act on the focused ghost's card, or do nothing when there is none. */
export const PLAIN_KEYS: Readonly<Record<string, ShortcutAction>> = {
  "/": "quickAdd",
  n: "quickAdd",
  f: "search",
  d: "day",
  w: "week",
  m: "month",
  ArrowLeft: "prev",
  ArrowRight: "next",
  t: "today",
  g: "nextProposal",
  a: "acceptProposal",
  e: "editProposal",
  x: "dismissProposal",
  ",": "settings",
  // The grid's hour height (D94); `+` is `=` with Shift on most keyboards. They do nothing in the month view.
  "=": "zoomIn",
  "+": "zoomIn",
  "-": "zoomOut",
  "0": "zoomReset",
  // The selected item (D92): they do nothing while no item is open in the panel.
  s: "toggleTimer",
  Delete: "deleteItem",
  Backspace: "deleteItem",
};

/**
 * Keys with Alt (Option) held and what they do to the selected item: ↑ / ↓ move it 15 minutes earlier / later (D92),
 * ← / → move it to the previous / next day, at the same time (D117).
 */
export const ALT_KEYS: Readonly<Record<string, ShortcutAction>> = {
  ArrowUp: "nudgeEarlier",
  ArrowDown: "nudgeLater",
  ArrowLeft: "dayEarlier",
  ArrowRight: "dayLater",
};

/** Keys with Alt and Shift held: ↑ / ↓ make the selected item 15 minutes shorter / longer, moving its end (D92). */
export const ALT_SHIFT_KEYS: Readonly<Record<string, ShortcutAction>> = {
  ArrowUp: "shorter",
  ArrowDown: "longer",
};

/** Keys with Shift held (matched by their lowercase letter) and what they do. */
export const SHIFT_KEYS: Readonly<Record<string, ShortcutAction>> = {
  g: "prevProposal",
  a: "acceptAll",
};

/** Keys that act with ⌘ or Ctrl held (matched by their lowercase letter) and what they do. Search also takes Shift; undo and settings do not. */
export const MOD_KEYS: Readonly<Record<string, ShortcutAction>> = {
  k: "search",
  ",": "settings",
  z: "undo",
};

/** Options of {@link resolveShortcut}. */
export interface ShortcutOptions {
  /**
   * Whether the keys that are a single character (letters, digits, punctuation; Delete and Backspace too) act on their
   * own. Default `true`. Off (Settings → Keyboard, D109, WCAG 2.1.4) leaves the combinations with ⌘, Ctrl or Alt,
   * Escape and the arrows that step the view.
   */
  singleKeys?: boolean;
}

/**
 * The action a key press asks for, or `null`. ⌘K / Ctrl+K opens search and
 * ⌘, / Ctrl+, (or `,`) the Settings screen, even while typing; ⌘Z / Ctrl+Z
 * undoes, except where text is being edited (the field's own undo works
 * there; checkboxes, radios and selects do not count) and with Shift (redo);
 * every other shortcut is ignored in text
 * fields and selects, with ⌘ or Ctrl held, with Alt held (except the item's
 * move and resize, which are Alt+↑/↓, Alt+←/→ and Alt+⇧+↑/↓), and (the arrows only) on
 * radio and range inputs (and on ARIA radios, sliders and tabs). The item's own keys act only where it is the thing in
 * front of the user: S, Delete and Backspace with focus on a grid item, in the panel, on the calendar or nowhere, the Alt
 * arrows anywhere but the sidebar, the toasts and the toolbar, and (except S) not on an ARIA radio, slider, tab or switch
 * (D92, D109). Shift is ignored only for the arrows (kept
 * free for later use); ⇧G and ⇧A step back through the proposals and accept
 * them all. `options.singleKeys` set to `false` turns the plain character keys off (see {@link ShortcutOptions}).
 */
export function resolveShortcut(e: KeyInfo, options: ShortcutOptions = {}): ShortcutAction | null {
  const action = lookup(e, options.singleKeys ?? true);
  return action !== null && ITEM_ACTIONS.has(action) && !itemActionAllowed(action, e.target) ? null : action;
}

/** The keys that act with no modifier although they are not character keys (WCAG 2.1.4 concerns letters, digits, punctuation and symbols): the arrows that step the view. */
const NAMED_KEYS: ReadonlySet<string> = new Set(["ArrowLeft", "ArrowRight"]);

/** What {@link resolveShortcut} answers before the item's actions are checked against where the focus is. */
function lookup(e: KeyInfo, singleKeys: boolean): ShortcutAction | null {
  const mod = (e.metaKey || e.ctrlKey) && !e.altKey ? MOD_KEYS[e.key.toLowerCase()] : undefined;
  // Search ignores Shift; settings and undo do not (⇧⌘Z is redo, which is not ours).
  if (mod === "search") return mod;
  if (mod && !e.shiftKey) return mod === "undo" && isTextEntry(e.target) ? null : mod;
  if (isTyping(e.target) || e.metaKey || e.ctrlKey) return null;
  if (e.altKey) {
    // Alt moves the selected item with the arrows (up and down: in time; left and right: to another day) and resizes it with Shift; a radio group or a slider keeps the arrows.
    if (usesArrows(e.target)) return null;
    return (e.shiftKey ? ALT_SHIFT_KEYS : ALT_KEYS)[e.key] ?? null;
  }
  // With the single keys off (D109) only the named keys of NAMED_KEYS are left among the plain ones.
  if (!singleKeys && !NAMED_KEYS.has(e.key)) return null;
  const shifted = e.shiftKey ? SHIFT_KEYS[e.key.toLowerCase()] : undefined;
  if (shifted) return shifted;
  const action = PLAIN_KEYS[e.key] ?? null;
  // Shift + Delete is the system's cut, and Shift is kept free for the arrows.
  if (e.shiftKey && (action === "prev" || action === "next" || action === "deleteItem")) return null;
  // A radio group and a slider move with the arrow keys: they are not ours there.
  if ((action === "prev" || action === "next") && usesArrows(e.target)) return null;
  return action;
}
