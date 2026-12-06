import { Show, createEffect, createSignal, on } from "solid-js";
import { Button } from "./Button";
import { Kbd } from "./Kbd";

/** Props for {@link PanelFooter}. */
export interface PanelFooterProps {
  /** Whether the selected item is a series (Skip and the delete confirmation apply). */
  recurring: boolean;
  /** Identifies the selection; the confirmation resets when it changes. */
  selectionKey: string;
  /** Skip this day. */
  onSkip: () => void;
  /** Delete the item, or the whole series; the deletion is announced with an Undo (D92, D98). */
  onDelete: () => void;
  /** Changes with each press of the delete key on a series: the confirmation opens, as if Delete series was clicked. */
  askToken?: number;
}

/**
 * The panel's footer, a fixed strip below the scrolling body: Skip this day
 * (series only), Delete and a "Tab: next field" hint. Deleting a series takes
 * a second, inline confirmation, since it removes every day and its detached
 * copies; a one-off is deleted at once. The delete key opens the same question
 * for a series (`askToken`). Escape or "Keep it" backs out of the
 * confirmation and returns focus to Delete.
 */
export function PanelFooter(props: PanelFooterProps) {
  const [confirming, setConfirming] = createSignal(false);
  let keepButton: HTMLButtonElement | undefined;
  let deleteButton: HTMLButtonElement | undefined;
  createEffect(
    on(
      () => props.selectionKey,
      () => setConfirming(false),
      { defer: true },
    ),
  );
  createEffect(
    on(
      () => props.askToken,
      () => {
        if (!props.recurring) return;
        setConfirming(true);
        queueMicrotask(() => keepButton?.focus());
      },
      { defer: true },
    ),
  );

  const cancelConfirm = () => {
    setConfirming(false);
    queueMicrotask(() => deleteButton?.focus());
  };

  const askOrDelete = () => {
    if (!props.recurring) return props.onDelete();
    setConfirming(true);
    queueMicrotask(() => keepButton?.focus());
  };

  return (
    <footer class="dp-foot">
      <Show
        when={confirming()}
        fallback={
          <>
            <Button size="sm" variant="ghost" ref={deleteButton} aria-keyshortcuts="Delete Backspace" onClick={askOrDelete}>
              {props.recurring ? "Delete series" : "Delete"} <Kbd aria-hidden="true">Del</Kbd>
            </Button>
            <Show when={props.recurring}>
              <Button size="sm" onClick={props.onSkip}>
                Skip this day
              </Button>
            </Show>
            <span class="dp-foot-hint" aria-hidden="true">
              <Kbd>Tab</Kbd> next field
            </span>
          </>
        }
      >
        <div
          class="dp-confirm"
          role="group"
          aria-label="Confirm delete"
          onKeyDown={(e) => {
            // Escape backs out of the question first; the global handler skips handled keys.
            if (e.key === "Escape") {
              e.preventDefault();
              cancelConfirm();
            }
          }}
        >
          <span>Delete the whole series, every day of it?</span>
          <Button size="sm" variant="danger" onClick={() => props.onDelete()}>
            Yes, delete series
          </Button>
          <Button size="sm" ref={keepButton} onClick={cancelConfirm}>
            Keep it
          </Button>
        </div>
      </Show>
    </footer>
  );
}
