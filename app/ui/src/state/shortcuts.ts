/**
 * The keyboard map of the app: {@link useShortcuts} listens on the document
 * and calls one handler per action. Which key means which action, and where it
 * is ignored (in text fields, with modifiers), is decided by `resolveShortcut`
 * in `lib/shortcuts`; `App` supplies the handlers.
 *
 * @module
 */
import { onCleanup, onMount } from "solid-js";
import { type ShortcutAction, isTyping, resolveShortcut } from "../lib/shortcuts";

/**
 * The shortcuts that still act while `enabled()` is false: search opens (and
 * closes the drawer), and undo acts on the data rather than on the calendar
 * the drawer covers, so it works after a todo was ticked in the drawer; the
 * settings key opens and closes the Settings screen.
 */
const ALWAYS_ENABLED: ReadonlySet<ShortcutAction> = new Set(["search", "undo", "settings"]);

/** One handler per {@link ShortcutAction}. */
export type ShortcutHandlers = Record<ShortcutAction, () => void>;

/**
 * Listen for the global shortcuts on the document while the calling component
 * is mounted. A handled key has its default prevented (so `/` is not typed
 * into the field it focuses). Events another handler already handled are left
 * alone. Escape follows the prototype: in a field it leaves the field,
 * elsewhere it calls `onEscape`, which says whether it did something (and
 * only then has its default prevented). While `enabled()` is false (a modal
 * drawer is open) every other shortcut is ignored, so no key acts on what the
 * drawer covers; only search (which closes the drawer) and undo still work.
 * Undo acts once per key press: the repeats of a held key are swallowed.
 * While `singleKeys()` is false (Settings → Keyboard, D109) the keys that are a
 * single character do nothing; ⌘ / Ctrl / Alt combinations, Escape and the
 * arrows that step the view still work.
 */
export function useShortcuts(
  handlers: ShortcutHandlers,
  onEscape?: () => boolean,
  enabled: () => boolean = () => true,
  singleKeys: () => boolean = () => true,
): void {
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.defaultPrevented || e.isComposing) return;
    if (e.key === "Escape" && isTyping(e.target)) {
      (e.target as HTMLElement).blur();
      return;
    }
    if (e.key === "Escape") {
      if (onEscape?.()) e.preventDefault();
      return;
    }
    const action = resolveShortcut(e, { singleKeys: singleKeys() });
    if (!action || (!ALWAYS_ENABLED.has(action) && !enabled())) return;
    e.preventDefault();
    if (action === "undo" && e.repeat) return; // a held key must not walk back through the history
    handlers[action]();
  };
  onMount(() => document.addEventListener("keydown", onKeyDown));
  onCleanup(() => document.removeEventListener("keydown", onKeyDown));
}
