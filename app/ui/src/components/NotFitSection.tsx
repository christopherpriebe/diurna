import { For, Show, createMemo } from "solid-js";
import type { DateString } from "../lib/dates";
import { isTooLongLeaf } from "../lib/todoChips";
import { dueNote, notFitOrder, workTimeLine } from "../lib/todoFill";
import { findNode } from "../lib/todoTree";
import type { Todos } from "../state/todos";
import { SidebarSection } from "./SidebarSection";

/** Props for {@link NotFitSection}. */
export interface NotFitSectionProps {
  /** The lists, the fill's leftovers and the split threshold. */
  todos: Todos;
  /** Today, for the due note and the day "Add work time" asks for. */
  today: DateString;
  /** The section's id, for the sidebar's section navigation. */
  id: string;
  /** "Add work time" on a todo: put `text` into quick-add and focus it. */
  onAddWorkTime: (text: string) => void;
}

/**
 * The sidebar's "Doesn't fit" section: the todos with an estimate that no
 * open block can take, those with a due date they miss first, each with a
 * note when its due date is the problem ("by Sat", "overdue") and "Add work
 * time". Hidden when the list is empty. A todo bigger than every block is
 * left out only while its row shows "Too long" with Split…; see
 * {@link notFitOrder}.
 */
export function NotFitSection(props: NotFitSectionProps) {
  const entries = createMemo(() => {
    const lists = props.todos.groups();
    if (!lists) return [];
    const threshold = props.todos.threshold();
    const showsTooLong = (id: string) => {
      const found = findNode(lists, id);
      return found !== undefined && isTooLongLeaf(found.node, threshold);
    };
    return notFitOrder(props.todos.unplaced(), showsTooLong).flatMap((u) => {
      const found = findNode(lists, u.todo_id);
      return found ? [{ reason: u.reason, node: found.node }] : [];
    });
  });

  return (
    <Show when={entries().length > 0}>
      <SidebarSection id={props.id} title="Doesn't fit">
        <p class="sb-note">Open blocks have no room for these.</p>
        <ul class="nf-list" aria-label="Todos that do not fit">
          <For each={entries()}>
            {(entry) => (
              <li class="nf-item">
                <span class="nf-text">{entry.node.todo.text}</span>
                <Show when={dueNote(entry.reason, entry.node.effective_due, props.today)}>
                  {(note) => <span class="nf-due">{note()}</span>}
                </Show>
                <button
                  type="button"
                  class="linkbtn"
                  aria-label={`Add work time for ${entry.node.todo.text}`}
                  onClick={() => props.onAddWorkTime(workTimeLine(entry.node.effective_due, props.today))}
                >
                  Add work time
                </button>
              </li>
            )}
          </For>
        </ul>
      </SidebarSection>
    </Show>
  );
}
