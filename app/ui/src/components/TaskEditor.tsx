import { Show, createSignal, createUniqueId, onCleanup } from "solid-js";
import type { Priority, TaskFields, Todo } from "../lib/api";
import { parseDurationFor } from "../lib/fieldInput";
import { formatDuration } from "../lib/timeInput";
import { Button } from "./Button";
import { Segmented, type SegmentedOption } from "./Segmented";

/** Props for {@link TaskEditor}. */
export interface TaskEditorProps {
  /** `edit` changes `todo`; `child` adds a subtask under it. */
  mode: "edit" | "child";
  /** The todo being edited, or the parent of the new subtask. */
  todo: Todo;
  /**
   * Save the fields. Called at most once, and only when something changed (in
   * `child` mode: when there is a text). The text is trimmed and not blank.
   */
  onSave: (fields: TaskFields) => void;
  /**
   * The editor is done, after a save or without one. `refocus` says a key or
   * a button closed it, so focus has to be put somewhere (it would otherwise
   * fall back to the page); it is `false` when focus had already left.
   */
  onClose: (refocus: boolean) => void;
}

/** What the priority control can hold: a priority, or the parent's (`null` in the data). */
type PriorityChoice = Priority | "inherit";

const PRIORITIES: readonly SegmentedOption<PriorityChoice>[] = [
  { value: "low", label: "Low" },
  { value: "normal", label: "Normal" },
  { value: "high", label: "High" },
];
const WITH_INHERIT: readonly SegmentedOption<PriorityChoice>[] = [{ value: "inherit", label: "Inherit" }, ...PRIORITIES];

/** The longest estimate the store accepts, in minutes. */
const MAX_ESTIMATE_MIN = 1440;

/**
 * Minutes for a typed estimate (`45`, `45m`, `1h 30m`, `1:30`), or an error
 * message. An empty text is no estimate (`null`).
 */
export function parseEstimate(text: string): { minutes: number | null } | { error: string } {
  const t = text.trim();
  if (t === "") return { minutes: null };
  const seconds = parseDurationFor(t, { unit: null, precision: "minutes" });
  if (seconds === null || seconds % 60 !== 0) return { error: "Write the estimate as 45m, 1h 30m or a number of minutes." };
  const minutes = seconds / 60;
  if (minutes < 1 || minutes > MAX_ESTIMATE_MIN) return { error: "The estimate must be between 1m and 24h." };
  return { minutes };
}

/**
 * The inline editor of a todo, in place of its row: the text, a due date
 * (with a way to clear it), the priority as a segmented control (with
 * "Inherit" on a todo that has a parent) and the estimate. In `child` mode it
 * adds a subtask under the todo instead (a new first child for "+ subtask").
 *
 * It saves with one call. Enter in a field or Save saves; Escape or Cancel
 * discards; leaving the editor (focus goes elsewhere) or the editor being
 * removed saves what was typed, as the old text field did. The editor closes
 * itself once, so the blur that follows a keypress cannot save a second time.
 * An estimate that cannot be read keeps the editor open on Enter and Save
 * (with the reason); when focus simply leaves, the old estimate is kept.
 * Escape is marked handled so the global Escape handler skips it (it would
 * only blur the field, which saves).
 */
export function TaskEditor(props: TaskEditorProps) {
  const ids = { due: createUniqueId(), estimate: createUniqueId(), error: createUniqueId() };
  const isChild = () => props.mode === "child" || props.todo.parent_id !== null;
  const initial = props.mode === "edit" ? props.todo : null;

  let root: HTMLDivElement | undefined;
  let textField: HTMLInputElement | undefined;
  let estimateField: HTMLInputElement | undefined;
  /** The editor has been closed (saved or cancelled); whatever happens after must not save again. */
  let closed = false;

  const [due, setDue] = createSignal(initial?.due ?? "");
  const [priority, setPriority] = createSignal<PriorityChoice>(initial?.priority ?? (isChild() ? "inherit" : "normal"));
  const [problem, setProblem] = createSignal<string | null>(null);

  /** The priority as stored: a root's "normal" is the same as none. */
  const stored = (p: TaskFields["priority"]): TaskFields["priority"] => (p === "normal" && !isChild() ? null : p);

  /**
   * The fields as typed. An estimate that cannot be read is an error when
   * `strict`, else the todo's own is kept.
   */
  const read = (strict: boolean): { fields: TaskFields } | { error: string } => {
    const parsed = parseEstimate(estimateField?.value ?? "");
    if ("error" in parsed && strict) return parsed;
    const chosen = priority();
    return {
      fields: {
        text: textField?.value.trim() ?? "",
        due: due() === "" ? null : due(),
        priority: chosen === "inherit" ? null : stored(chosen),
        estimate_min: "error" in parsed ? (initial?.estimate_min ?? null) : parsed.minutes,
      },
    };
  };

  /** Whether `fields` is worth saving: in `edit` mode a change, in `child` mode a text. */
  const worthSaving = (fields: TaskFields): boolean =>
    fields.text !== "" &&
    (initial === null ||
      fields.text !== initial.text ||
      fields.due !== initial.due ||
      stored(fields.priority) !== stored(initial.priority) ||
      fields.estimate_min !== initial.estimate_min);

  /**
   * Close the editor, saving first when `save`. A key or button closes with
   * `refocus`; focus leaving does not. Does nothing once closed.
   */
  const finish = (save: boolean, refocus: boolean) => {
    if (closed) return;
    let fields: TaskFields | null = null;
    if (save) {
      const result = read(refocus);
      if ("error" in result) {
        setProblem(result.error);
        estimateField?.focus();
        return;
      }
      fields = result.fields;
    }
    closed = true;
    if (fields && worthSaving(fields)) props.onSave(fields);
    props.onClose(refocus);
  };

  // Removed while open (the todo moved section on a reload): keep what was typed.
  onCleanup(() => {
    if (closed) return;
    closed = true;
    const result = read(false);
    if ("fields" in result && worthSaving(result.fields)) props.onSave(result.fields);
  });

  /** Fill a freshly shown field with the text, once (a reload while typing must not overwrite it), then focus it with the text selected. */
  const startText = (el: HTMLInputElement) => {
    textField = el;
    el.value = initial?.text ?? "";
    queueMicrotask(() => {
      el.focus();
      el.select();
    });
  };

  /** A button of the editor must not take focus from the field on press, or leaving the field would save before the click lands. */
  const keepFocus = (e: MouseEvent) => e.preventDefault();

  return (
    <div
      ref={root}
      class="task-editor"
      role="group"
      aria-label={props.mode === "edit" ? `Edit ${props.todo.text}` : `New subtask of ${props.todo.text}`}
      onKeyDown={(e) => {
        if (e.isComposing) return;
        if (e.key === "Escape") {
          e.preventDefault();
          finish(false, true);
        } else if (e.key === "Enter" && e.target instanceof HTMLInputElement) {
          e.preventDefault();
          finish(true, true);
        }
      }}
      on:focusout={(e) => {
        const next = e.relatedTarget;
        if (next instanceof Node && root?.contains(next)) return;
        // Focus moving inside the editor can pass through nothing (a native picker): look once it has settled.
        queueMicrotask(() => {
          if (!root?.contains(document.activeElement)) finish(true, false);
        });
      }}
    >
      <input
        class="te-text"
        type="text"
        aria-label={props.mode === "edit" ? `Text of ${props.todo.text}` : `Text of the new subtask of ${props.todo.text}`}
        placeholder={props.mode === "child" ? "New subtask" : undefined}
        autocomplete="off"
        ref={startText}
      />
      <div class="te-row">
        <label class="te-label" for={ids.due}>
          Due
        </label>
        <input
          id={ids.due}
          class="te-due"
          type="date"
          value={due()}
          onInput={(e) => setDue(e.currentTarget.value)}
        />
        <Show when={due() !== ""}>
          <button
            type="button"
            class="linkbtn te-clear"
            aria-label="Clear due date"
            onMouseDown={keepFocus}
            onClick={() => setDue("")}
          >
            Clear
          </button>
        </Show>
      </div>
      <div class="te-row te-row-priority">
        <span class="te-label">Priority</span>
        <Segmented
          class="te-priority"
          aria-label="Priority"
          options={isChild() ? WITH_INHERIT : PRIORITIES}
          value={priority()}
          onChange={setPriority}
        />
      </div>
      <div class="te-row">
        <label class="te-label" for={ids.estimate}>
          Estimate
        </label>
        <input
          id={ids.estimate}
          ref={(el) => {
            estimateField = el;
            el.value = initial?.estimate_min == null ? "" : formatDuration(initial.estimate_min);
          }}
          class="te-estimate"
          type="text"
          placeholder="e.g. 45m"
          autocomplete="off"
          aria-describedby={problem() ? ids.error : undefined}
          aria-invalid={problem() ? true : undefined}
          onInput={() => setProblem(null)}
        />
      </div>
      <Show when={problem()}>
        {(message) => (
          <p class="te-error" id={ids.error} role="alert">
            {message()}
          </p>
        )}
      </Show>
      <div class="te-actions">
        <Button variant="primary" size="sm" onMouseDown={keepFocus} onClick={() => finish(true, true)}>
          Save
        </Button>
        <Button variant="ghost" size="sm" onMouseDown={keepFocus} onClick={() => finish(false, true)}>
          Cancel
        </Button>
      </div>
    </div>
  );
}
