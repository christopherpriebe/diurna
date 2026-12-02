import type { JSX } from "solid-js";
import { Button, type ButtonVariant } from "./Button";

/** Props for {@link UnavailableButton}. */
export interface UnavailableButtonProps {
  /** Id of the element beside the button that says why it does nothing. */
  noteId: string;
  /** Defaults to `secondary`. */
  variant?: ButtonVariant;
  /** The label. */
  children: JSX.Element;
}

/**
 * A button for something the app does not do for this item (Uninstall on a
 * built-in plugin). It stays in place and keeps its focus, but is `aria-disabled`
 * instead of `disabled` and does nothing, and it points at the note that gives
 * the reason.
 */
export function UnavailableButton(props: UnavailableButtonProps) {
  return (
    <Button
      size="sm"
      variant={props.variant}
      aria-disabled="true"
      aria-describedby={props.noteId}
      onClick={(e) => e.preventDefault()}
    >
      {props.children}
    </Button>
  );
}
