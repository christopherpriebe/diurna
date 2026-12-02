import { Show, createUniqueId } from "solid-js";

/** Props for {@link LabeledInput}. */
export interface LabeledInputProps {
  label: string;
  /** `text` for a title, `time` (the default) for a clock time. */
  type?: "text" | "time";
  value: string;
  onInput: (value: string) => void;
  /** Receives the input element, e.g. to focus it. */
  ref?: (el: HTMLInputElement) => void;
}

/** A label and its input: one row of the card's `.pc-times` grid. */
export function LabeledInput(props: LabeledInputProps) {
  const id = createUniqueId();
  return (
    <>
      <label for={id}>{props.label}</label>
      <input id={id} ref={props.ref} type={props.type ?? "time"} value={props.value} onInput={(e) => props.onInput(e.currentTarget.value)} />
    </>
  );
}

/** A form's error line, announced to assistive technology; nothing while `message` is `null`. */
export function FormError(props: { message: string | null }) {
  return (
    <Show when={props.message}>
      {(message) => (
        <p class="pc-error" role="alert">
          {message()}
        </p>
      )}
    </Show>
  );
}
