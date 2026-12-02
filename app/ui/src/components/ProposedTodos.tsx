import { For, Show } from "solid-js";
import type { Assignment } from "../lib/api";
import { formatDuration } from "../lib/timeInput";
import type { Detail } from "../state/detail";
import { LateTag, ProposalButtons } from "./TentativeLine";

/** A todo's text and its ancestors' texts (root first), as the sidebar's lists know them. */
export type TodoDescription = { text: string; path: readonly string[] };

/** Props for {@link ProposedTodos}. */
export interface ProposedTodosProps {
  /** The panel's actions for a proposal. */
  detail: Pick<Detail, "acceptTodoFill" | "skipTodoFill">;
  /** The fill's proposals for the shown occurrence, most urgent first. */
  proposed: readonly Assignment[];
  /** The text and ancestors' texts (root first) of a todo as the lists know it, or `undefined` when it is in none of them (its row is then left out). */
  describe: (todoId: string) => TodoDescription | undefined;
}

/**
 * The dashed "Proposed" rows under "Todos for this block" (D59): the todos the
 * fill would put in this block, with their ancestors, length and "late" after
 * the due date, and ✓ / × as in the sidebar. Tentative: nothing is linked
 * until ✓. Not drawn without proposals.
 */
export function ProposedTodos(props: ProposedTodosProps) {
  return (
    <Show when={props.proposed.length > 0}>
      <ul class="bt-proposed" aria-label="Proposed todos">
        <For each={props.proposed}>
          {(assignment) => (
            <Show when={props.describe(assignment.todo_id)}>
              {(todo) => (
                <li class="bt-proposed-row" data-todo-id={assignment.todo_id}>
                  <div class="bt-proposed-head">
                    <span class="bt-proposed-tag">Proposed</span>
                    <span class="bt-proposed-text">{todo().text}</span>
                  </div>
                  <div class="bt-proposed-meta">
                    <Show when={todo().path.length > 0}>
                      <span class="todo-path">{todo().path.join(" › ")}</span>
                    </Show>
                    <span>{formatDuration(assignment.minutes)}</span>
                    <Show when={assignment.late}>
                      <LateTag />
                    </Show>
                    <ProposalButtons
                      todoText={todo().text}
                      onAccept={() => void props.detail.acceptTodoFill(assignment)}
                      onSkip={() => void props.detail.skipTodoFill(assignment.todo_id)}
                    />
                  </div>
                </li>
              )}
            </Show>
          )}
        </For>
      </ul>
    </Show>
  );
}
