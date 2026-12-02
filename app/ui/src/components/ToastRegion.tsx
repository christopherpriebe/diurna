import { For, createEffect, createSignal, on } from "solid-js";
import type { Toasts } from "../state/toasts";
import { Button } from "./Button";

/** Props for {@link ToastRegion}. */
export interface ToastRegionProps {
  /** The toasts to show. */
  toasts: Toasts;
}

/**
 * The Toast of the design system: small cards at the bottom right, each with
 * an ink edge (a failure has the danger edge) and a close button. All toasts
 * are in one list in the order they were shown, so what a screen reader reads
 * follows what is on screen and the cap in `createToasts` (the oldest goes
 * first). The list is a polite live region that is always in the page, so a
 * plain message is announced when it is added; a failure is also an alert
 * (assertive), which is announced as it appears, and stays until it is closed.
 * While the pointer is over the toasts or one has focus, their timers are held
 * (see `Toasts.setPaused`) so a message can be read to the end.
 */
export function ToastRegion(props: ToastRegionProps) {
  const [hovered, setHovered] = createSignal(false);
  const [focused, setFocused] = createSignal(false);
  createEffect(on([hovered, focused], ([over, inside]) => props.toasts.setPaused(over || inside)));
  let region: HTMLDivElement | undefined;

  // A toast that had focus and goes (closed, or pushed out by a newer one) sends no "focus out" in every browser, so a hold on its account is let go here.
  createEffect(
    on(
      () => props.toasts.list(),
      () => {
        if (focused() && !region?.contains(document.activeElement)) setFocused(false);
      },
      { defer: true },
    ),
  );

  /**
   * Close a toast. After a keyboard activation focus moves to the next close
   * button (or the one before the last) so keyboard use is not dropped on the
   * page; after a click it does not, or the focus would hold the timers of the
   * others after the pointer has left.
   */
  const close = (id: number, button: HTMLElement, byKeyboard: boolean) => {
    const buttons = Array.from(region?.querySelectorAll<HTMLElement>(".toast-close") ?? []);
    const at = buttons.indexOf(button);
    const next = buttons[at + 1] ?? buttons[at - 1];
    // The removed toast can send no more "leave" events, so the flags are cleared here; the next event on a remaining toast sets them again.
    setHovered(false);
    setFocused(false);
    props.toasts.dismiss(id);
    if (byKeyboard) next?.focus();
  };

  return (
    <div
      ref={region}
      class="toast-region"
      aria-live="polite"
      aria-relevant="additions"
      onMouseOver={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
      onFocusIn={() => setFocused(true)}
      onFocusOut={(e) => setFocused(e.relatedTarget instanceof Node && !!region?.contains(e.relatedTarget))}
    >
      <For each={props.toasts.list()}>
        {(toast) => {
          const danger = toast.tone === "danger";
          return (
            <div class={danger ? "toast toast-danger" : "toast"} role={danger ? "alert" : undefined}>
              <span class="toast-message">{toast.message}</span>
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
