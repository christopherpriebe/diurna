import { Show } from "solid-js";
import { classNames } from "../lib/classNames";
import type { NoteChip as NoteChipFacts, TodoFacts } from "../lib/todoChips";

/** A short warning in the chip line; the full sentence is its tooltip and its accessible name. */
function NoteChip(props: { note: NoteChipFacts }) {
  return (
    <span class="todo-chip todo-chip-warn" title={props.note.label}>
      <span aria-hidden="true">{props.note.text}</span>
      <span class="visually-hidden">{props.note.label}</span>
    </span>
  );
}

/**
 * The chip line under a todo's text: due date, priority, estimate, the guess
 * against the parts, and the subtasks done. The wording comes from
 * `todoFacts`; this only draws it. Every chip gives screen readers the full
 * sentence while the short form is shown. Draw it only when
 * `hasChips` says there is something to show. On a "Too long" todo the
 * warning is followed by a "Split…" button (`onSplit`, left out where the todo
 * cannot be given subtasks), named after the todo. A leaf of the pool that the
 * fill does not place says why in one more chip (`facts.fill`) at the end, in
 * the warning tone, or muted when the row already has the "Too long" warning.
 */
export function TodoChips(props: { facts: TodoFacts; todoText: string; onSplit?: () => void }) {
  return (
    <div class="todo-chips">
      <Show when={props.facts.due}>
        {(due) => (
          <span
            class={classNames("todo-chip todo-chip-due", due().overdue && "todo-chip-danger", due().inherited && "todo-chip-inherited")}
            title={due().label}
          >
            <span class="visually-hidden">Due </span>
            {due().text}
            <Show when={due().from}>{(from) => <span class="visually-hidden"> (from {from()})</span>}</Show>
          </span>
        )}
      </Show>
      <Show when={props.facts.priority}>
        {(priority) => (
          <span
            class={classNames(
              "todo-chip todo-chip-priority",
              priority().text === "low" && "todo-chip-low",
              priority().inherited && "todo-chip-inherited",
            )}
            title={priority().label}
          >
            <span aria-hidden="true">{priority().text}</span>
            <span class="visually-hidden">{priority().label}</span>
          </span>
        )}
      </Show>
      <Show when={props.facts.estimate}>{(estimate) => <span class="todo-chip todo-chip-estimate">{estimate()}</span>}</Show>
      <Show when={props.facts.parts}>
        {(parts) => (
          <>
            <Show when={parts().text}>
              <span class="todo-chip todo-chip-estimate">{parts().text}</span>
            </Show>
            <Show when={parts().splitFoundMore}>{(note) => <NoteChip note={note()} />}</Show>
            <Show when={parts().unestimated}>{(note) => <NoteChip note={note()} />}</Show>
          </>
        )}
      </Show>
      <Show when={props.facts.children}>
        {(counts) => (
          <span class="todo-chip todo-chip-count" title={`${counts().done} of ${counts().total} subtasks done`}>
            <span aria-hidden="true">
              {counts().done}/{counts().total}
            </span>
            <span class="visually-hidden">{`${counts().done} of ${counts().total} subtasks done`}</span>
          </span>
        )}
      </Show>
      <Show when={props.facts.tooLong}>
        {(note) => (
          <>
            <NoteChip note={note()} />
            <Show when={props.onSplit}>
              {(split) => (
                <button type="button" class="linkbtn todo-split" aria-label={`Split ${props.todoText} into subtasks`} onClick={() => split()()}>
                  Split…
                </button>
              )}
            </Show>
          </>
        )}
      </Show>
      <Show when={props.facts.proposed}>
        {(proposed) => (
          <span class="todo-chip todo-chip-fill" title={proposed().label}>
            {proposed().text}
          </span>
        )}
      </Show>
      <Show when={props.facts.fill}>
        {(note) => (
          // After a "Too long" warning the note is muted: one warning per row.
          <span
            class={classNames("todo-chip todo-chip-fill", note().tone === "warn" && !props.facts.tooLong && "todo-chip-warn")}
            title={note().text}
          >
            {note().text}
          </span>
        )}
      </Show>
    </div>
  );
}
