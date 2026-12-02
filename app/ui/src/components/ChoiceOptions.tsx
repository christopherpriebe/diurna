import { For, Show } from "solid-js";

/** Props for {@link ChoiceOptions}. */
export interface ChoiceOptionsProps {
  /** The options of the field's `choice` kind. */
  choices: readonly string[];
  /** The option that is stored; `""` if none is. */
  chosen: string;
  /** The text of an extra, empty first option for a field that was never set; `null` for no such option. */
  unsetLabel: string | null;
}

/**
 * The `<option>`s of a plugin field's select (a `choice` field), shared by the
 * detail panel's cells and the Settings form. A field that was never set gets
 * an empty option first, selected, so the select does not claim a value.
 */
export function ChoiceOptions(props: ChoiceOptionsProps) {
  return (
    <>
      <Show when={props.unsetLabel}>
        {(label) => (
          <option value="" selected>
            {label()}
          </option>
        )}
      </Show>
      <For each={props.choices}>
        {(choice) => (
          <option value={choice} selected={choice === props.chosen}>
            {choice}
          </option>
        )}
      </For>
    </>
  );
}
