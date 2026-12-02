import { Show } from "solid-js";
import { TypeDot } from "./TypeDot";

/** Props for {@link TypeChip}. */
export interface TypeChipProps {
  /** The type's label, such as `Sleep` or `Todo`. */
  label: string;
  /** The type's colour for the dot; `null` or `undefined` for the neutral dot. Ignored with `hideDot`. */
  color?: string | null;
  /** Leave out the dot (a todo has no colour). */
  hideDot?: boolean;
  /** Whether the type picker is open, for `aria-expanded`. */
  open: boolean;
  /** The id of the open picker, for `aria-controls`. */
  pickerId: string;
  /** The tooltip; defaults to the command line's "Change the type (Alt+↓)". */
  title?: string;
  /** A click on the chip; the parent opens or closes the picker. */
  onToggle: () => void;
}

/**
 * The button that names a type (a colour dot and its label) and opens the type
 * picker: in the quick-add summary it names the reading's type, and in the
 * detail panel's Type row the item's. It never takes focus from the input on a
 * mouse press; the picker takes it when it opens.
 */
export function TypeChip(props: TypeChipProps) {
  return (
    <button
      type="button"
      class="type-chip"
      aria-haspopup="listbox"
      aria-expanded={props.open}
      aria-controls={props.open ? props.pickerId : undefined}
      aria-label={`Type: ${props.label}`}
      title={props.title ?? "Change the type (Alt+↓)"}
      // The field keeps focus until the picker takes it.
      onMouseDown={(e) => e.preventDefault()}
      onClick={() => props.onToggle()}
    >
      <Show when={!props.hideDot}>
        <TypeDot color={props.color} />
      </Show>
      {props.label}{" "}
      <span class="type-chip-caret" aria-hidden="true">
        ▾
      </span>
    </button>
  );
}
