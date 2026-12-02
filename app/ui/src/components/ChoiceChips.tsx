import { For } from "solid-js";
import { toggleChoice } from "../lib/fieldKinds";

/** Props for {@link ChoiceChips}. */
export interface ChoiceChipsProps {
  /** The options of the field's `choices` kind, in the order the manifest declares them. */
  options: readonly string[];
  /** The chosen options. */
  chosen: readonly string[];
  /** Accessible name of the group. */
  label: string;
  /** Id of the element that describes the group (an error). */
  describedBy?: string;
  /** The selection is refused: marked `aria-invalid`. */
  invalid?: boolean;
  /** No option can be switched. */
  disabled?: boolean;
  /** Called with the new selection, always in declared order, when the user switches an option. */
  onChange: (chosen: string[]) => void;
}

/**
 * The control of a `choices` field: every option a toggle chip (a pressed
 * button), any number of them on. The selection handed to `onChange` is in
 * the order the options are declared, so two selections of the same options
 * are stored the same way. Tab moves between the chips and Space or Enter
 * switches one.
 */
export function ChoiceChips(props: ChoiceChipsProps) {
  return (
    <div class="chips" role="group" aria-label={props.label} aria-describedby={props.describedBy} aria-invalid={props.invalid ? "true" : undefined}>
      <For each={props.options}>
        {(option) => (
          <button
            type="button"
            class="chip"
            aria-pressed={props.chosen.includes(option)}
            disabled={props.disabled}
            onClick={() => props.onChange(toggleChoice(props.options, props.chosen, option))}
          >
            {option}
          </button>
        )}
      </For>
    </div>
  );
}
