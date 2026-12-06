import { For, Show, createEffect, createSignal, on } from "solid-js";
import { focusCalendar, focusOccurrence } from "../lib/focus";
import { undoKeyShortcuts, undoShortcut } from "../lib/platform";
import type { OccurrenceRef, Toasts } from "../state/toasts";
import { Button } from "./Button";

/** Props for {@link ToastRegion}. */
export interface ToastRegionProps {
  /** The toasts to show. */
  toasts: Toasts;
}

/**
 * The Toast of the design system: small cards at the bottom right, each with
 * an ink edge (a failure has the danger edge), an optional action button
 * (the newest change's "Undo"; it runs the action and closes the toast) and a
 * close button. All toasts
 * are in one list in the order they were shown, so what a screen reader reads
 * follows what is on screen and the cap in `createToasts` (the oldest goes
 * first). The list is a polite live region that is always in the page, so a
 * plain message is announced when it is added; a failure is also an alert
 * (assertive), which is announced as it appears, and stays until it is closed.
 * While the pointer is over the toasts or one has focus, their timers are held
 * (see `Toasts.setPaused`) so a message can be read to the end.
 *
 * Toasts are kept as they are (see `createToasts`): one that is already on
 * screen is not rebuilt when another comes, so it is not announced again and a
 * focused close button keeps focus. When a keyboard press closes the last toast,
 * focus goes to the occurrence an Undo restored (once the undo has finished and
 * the calendar shows it), else back to where the user was before they entered
 * the region, else to the calendar (D109). The Undo button's accessible name is
 * "Undo: <message>", which starts with its visible label, and a hidden line
 * names the undo key for the platform.
 */
export function ToastRegion(props: ToastRegionProps) {
  const [hovered, setHovered] = createSignal(false);
  const [focused, setFocused] = createSignal(false);
  createEffect(on([hovered, focused], ([over, inside]) => props.toasts.setPaused(over || inside)));
  let region: HTMLDivElement | undefined;
  /** The element that had focus before the keyboard went into the region (the first `focusin`), where focus goes back to when the last toast is closed. */
  let before: HTMLElement | null = null;

  /** The toast that has, or has just lost, keyboard focus: when it is replaced by a toast with the same message, focus follows to the new one. */
  let held: Element | null = null;

  /**
   * A message that is shown again replaces the toast that says it; if that toast's button had focus, focus would fall to
   * the page (the keyboard user pressing `S` twice), so it goes to the close button of the toast that replaced it (D109).
   */
  const replaceFocus = () => {
    const gone = held;
    if (!gone || gone.isConnected) return;
    held = null;
    const at = document.activeElement;
    if (at && at !== document.body && at !== document.documentElement && at.isConnected) return;
    const message = gone.querySelector(".toast-message")?.textContent;
    for (const toast of region?.querySelectorAll(".toast") ?? []) {
      if (toast.querySelector(".toast-message")?.textContent === message) toast.querySelector<HTMLElement>(".toast-close")?.focus();
    }
  };

  // A toast that had focus and goes (closed, or pushed out by a newer one) sends no "focus out" in every browser, so a hold on its account is let go here.
  createEffect(
    on(
      () => props.toasts.list(),
      () => {
        if (focused() && !region?.contains(document.activeElement)) setFocused(false);
        replaceFocus();
      },
      { defer: true },
    ),
  );

  /**
   * Put focus somewhere after the last toast is gone, unless the user has already moved it elsewhere (focus is on the page
   * itself, which is where it falls when the focused button is removed): the restored occurrence, else the element that had
   * focus before the region, else the calendar.
   */
  const placeFocus = (restores: OccurrenceRef | undefined) => {
    const at = document.activeElement;
    if (at && at !== document.body && at !== document.documentElement && at.isConnected) return;
    if (restores && focusOccurrence(restores.itemId, restores.date)) return;
    if (before?.isConnected) before.focus();
    else focusCalendar();
  };

  /**
   * Close a toast. After a keyboard activation focus moves to the next close
   * button (or the one before the last) so keyboard use is not dropped on the
   * page; with no other toast left it is placed by {@link placeFocus}, after
   * `pending` (an Undo still running) has settled. After a click it does not
   * move, or the focus would hold the timers of the others after the pointer
   * has left. `button` is any button of the toast (its close button or its action).
   */
  const close = (id: number, button: HTMLElement, byKeyboard: boolean, restores?: OccurrenceRef, pending?: Promise<unknown>) => {
    const buttons = Array.from(region?.querySelectorAll<HTMLElement>(".toast-close") ?? []);
    const at = buttons.indexOf(button.closest(".toast")?.querySelector<HTMLElement>(".toast-close") ?? button);
    const next = buttons[at + 1] ?? buttons[at - 1];
    // The removed toast can send no more "leave" events, so the flags are cleared here; the next event on a remaining toast sets them again.
    setHovered(false);
    setFocused(false);
    held = null;
    props.toasts.dismiss(id);
    if (!byKeyboard) return;
    if (next) next.focus();
    else if (pending) void pending.then(() => placeFocus(restores), () => placeFocus(restores));
    else placeFocus(restores);
  };

  return (
    <div
      ref={region}
      class="toast-region"
      aria-live="polite"
      aria-relevant="additions"
      onMouseOver={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
      onFocusIn={(e) => {
        // Coming in from outside (not from one toast's button to another's): remember where from.
        if (!(e.relatedTarget instanceof Node && region?.contains(e.relatedTarget))) {
          before = e.relatedTarget instanceof HTMLElement ? e.relatedTarget : null;
        }
        held = e.target instanceof Element ? e.target.closest(".toast") : null;
        setFocused(true);
      }}
      onFocusOut={(e) => {
        setFocused(e.relatedTarget instanceof Node && !!region?.contains(e.relatedTarget));
        // Focus leaving for the page is a real blur only if the toast is still there afterwards; a removed toast keeps `held`.
        const left = held;
        queueMicrotask(() => {
          if (held === left && left?.isConnected && !region?.contains(document.activeElement)) held = null;
        });
      }}
    >
      <For each={props.toasts.list()}>
        {(toast) => {
          const danger = toast.tone === "danger";
          return (
            <div class={danger ? "toast toast-danger" : "toast"} role={danger ? "alert" : undefined}>
              <span class="toast-message">{toast.message}</span>
              <Show when={toast.action}>
                {(action) => (
                  <>
                  <Button
                    variant="ghost"
                    size="sm"
                    class="toast-action"
                    aria-label={`${action().label}: ${toast.message}`}
                    aria-keyshortcuts={action().label === "Undo" ? undoKeyShortcuts() : undefined}
                    onClick={(e) => {
                      // An action that could not start (`false`) leaves the toast for another press.
                      const outcome = action().run();
                      if (outcome === false) return;
                      close(toast.id, e.currentTarget, e.detail === 0, action().restores, outcome instanceof Promise ? outcome : undefined);
                    }}
                  >
                    {action().label}
                  </Button>
                  <Show when={action().label === "Undo"}>
                    <span class="visually-hidden">Undo shortcut: {undoShortcut()}</span>
                  </Show>
                  </>
                )}
              </Show>
              <Button
                variant="ghost"
                size="sm"
                icon
                class="toast-close"
                aria-label={`Dismiss: ${toast.message}`}
                onClick={(e) => close(toast.id, e.currentTarget, e.detail === 0)}
              >
                <svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true">
                  <path d="M2 2l8 8M10 2l-8 8" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
                </svg>
              </Button>
            </div>
          );
        }}
      </For>
    </div>
  );
}
