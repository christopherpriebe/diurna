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
  | "settings";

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

/** Whether `target` is a radio or a range input, which move their value with the arrow keys. */
function usesArrows(target: EventTarget | null): boolean {
  const el = target as Partial<HTMLInputElement> | null;
  return el?.tagName === "INPUT" && ARROW_INPUTS.has((el.type ?? "text").toLowerCase());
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

/**
 * The action a key press asks for, or `null`. ⌘K / Ctrl+K opens search and
 * ⌘, / Ctrl+, (or `,`) the Settings screen, even while typing; ⌘Z / Ctrl+Z
 * undoes, except where text is being edited (the field's own undo works
 * there; checkboxes, radios and selects do not count) and with Shift (redo);
 * every other shortcut is ignored in text
 * fields and selects, with ⌘, Ctrl or Alt held, and (the arrows only) on radio
 * and range inputs. Shift is ignored only for the arrows (kept
 * free for later use); ⇧G and ⇧A step back through the proposals and accept
 * them all.
 */
export function resolveShortcut(e: KeyInfo): ShortcutAction | null {
  const mod = (e.metaKey || e.ctrlKey) && !e.altKey ? MOD_KEYS[e.key.toLowerCase()] : undefined;
  // Search ignores Shift; settings and undo do not (⇧⌘Z is redo, which is not ours).
  if (mod === "search") return mod;
  if (mod && !e.shiftKey) return mod === "undo" && isTextEntry(e.target) ? null : mod;
  if (isTyping(e.target) || e.metaKey || e.ctrlKey || e.altKey) return null;
  const shifted = e.shiftKey ? SHIFT_KEYS[e.key.toLowerCase()] : undefined;
  if (shifted) return shifted;
  const action = PLAIN_KEYS[e.key] ?? null;
  if (e.shiftKey && (action === "prev" || action === "next")) return null;
  // A radio group and a slider move with the arrow keys: they are not ours there.
  if ((action === "prev" || action === "next") && usesArrows(e.target)) return null;
  return action;
}
