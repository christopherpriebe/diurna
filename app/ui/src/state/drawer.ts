/**
 * The todo drawer of a narrow window. The sidebar is always on screen in a
 * wide window; in a narrow one it slides in over the calendar on request. This
 * module holds whether it is open (derived from the window width, see
 * `narrow`) and moves focus in and out; `app` decides what else closes it and
 * `useShortcuts` stops the calendar's shortcuts while it covers the calendar.
 *
 * @module
 */
import { type Accessor, createEffect, createSignal, on } from "solid-js";

/** The todo drawer of the narrow window: the sidebar slides in over the calendar. */
export interface Drawer {
  /** Whether the drawer is open. Never true in a wide window, where the sidebar is always shown. */
  open: Accessor<boolean>;
  /** Open the drawer. */
  show: () => void;
  /** Close the drawer. */
  hide: () => void;
  /** Receives the drawer's close button: focus moves to it when the drawer opens. */
  closeRef: (el: HTMLButtonElement) => void;
  /** Receives the button that opens the drawer: focus returns to it when the drawer closes. */
  openerRef: (el: HTMLButtonElement) => void;
}

/**
 * Create the drawer state. `narrow` says whether the window is narrow; a drawer
 * left open when the window grows wide closes with it (it would otherwise
 * reopen the next time the window narrows). The drawer also looks after focus
 * (see {@link Drawer.closeRef} and {@link Drawer.openerRef}). Call it inside a
 * reactive owner.
 */
export function createDrawer(narrow: Accessor<boolean>): Drawer {
  const [wanted, setWanted] = createSignal(false);
  createEffect(() => {
    if (!narrow()) setWanted(false);
  });
  const open = () => wanted() && narrow();

  let closeButton: HTMLButtonElement | undefined;
  let opener: HTMLButtonElement | undefined;
  // Focus goes into the drawer when it opens and back to the opener when it closes. A webview may
  // still count the drawer as hidden in the frame it appears in, so the first focus waits for the next frame.
  createEffect(
    on(
      open,
      (isOpen, wasOpen) => {
        if (isOpen) requestAnimationFrame(() => open() && closeButton?.focus());
        else if (wasOpen) opener?.focus();
      },
      { defer: true },
    ),
  );

  return {
    open,
    show: () => setWanted(true),
    hide: () => setWanted(false),
    closeRef: (el) => (closeButton = el),
    openerRef: (el) => (opener = el),
  };
}
