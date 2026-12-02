import { createSignal, createUniqueId } from "solid-js";

/** What a typed line understands, shown under the field. */
export const TASK_LINE_HINT = "due fri · !high · 45m";

/** Props for {@link AddTodoInput}. */
export interface AddTodoInputProps {
  /** Accessible name, also the placeholder: `Add a todo`. */
  label: string;
  /** Add the (trimmed, non-empty) text; resolves to whether it was added. */
  onAdd: (text: string) => Promise<boolean>;
  /** Replaces the default class (plain text that reads as a list line, as in the sidebar). */
  class?: string;
  /** Class of the hint under the field; the default is the sidebar's. */
  hintClass?: string;
}

/**
 * A one-line field that adds a todo on Enter. The text is a task line: the backend reads a due date,
 * a priority and an estimate out of it, and a small hint under the field says how ({@link TASK_LINE_HINT}).
 * The text is trimmed and a blank one is ignored. The field empties as soon as the text is sent, so a second
 * Enter cannot add it twice, and gets the text back if it was not added
 * (unless the user has typed something else meanwhile).
 */
export function AddTodoInput(props: AddTodoInputProps) {
  const hintId = createUniqueId();
  const [value, setValue] = createSignal("");
  const submit = async (e: SubmitEvent) => {
    e.preventDefault();
    const text = value().trim();
    if (text === "") return;
    setValue("");
    const added = await props.onAdd(text);
    if (!added && value() === "") setValue(text);
  };
  return (
    <form class="todo-add" onSubmit={(e) => void submit(e)}>
      <input
        class={props.class ?? "todo-add-input"}
        type="text"
        aria-label={props.label}
        placeholder={props.label}
        autocomplete="off"
        aria-describedby={hintId}
        value={value()}
        onInput={(e) => setValue(e.currentTarget.value)}
      />
      <span id={hintId} class={props.hintClass ?? "todo-add-hint"}>
        {TASK_LINE_HINT}
      </span>
    </form>
  );
}
