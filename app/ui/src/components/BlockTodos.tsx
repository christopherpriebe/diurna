import { For, Show, createUniqueId } from "solid-js";
import type { Assignment, BlockLoad } from "../lib/api";
import type { DateString } from "../lib/dates";
import { type BlockOpenState, blockSummary } from "../lib/todoFill";
import type { KeyedNode } from "../lib/todos";
import { type Linkable } from "../lib/todoTree";
import { formatDuration } from "../lib/timeInput";
import type { Detail } from "../state/detail";
import type { TodoCollapse } from "../state/todoCollapse";
import { AddTodoInput } from "./AddTodoInput";
import { BlockFillSwitch } from "./BlockFillSwitch";
import { ProposedTodos, type TodoDescription } from "./ProposedTodos";
import { TodoTree, type TodoTreeActions } from "./TodoTree";

/** Props for {@link BlockTodos}. */
export interface BlockTodosProps {
  /** The panel's actions; the todo writes run through its queue. */
  detail: Pick<
    Detail,
    | "addBlockTodo"
    | "assignTodo"
    | "acceptTodoFill"
    | "skipTodoFill"
    | "setBlockOpen"
    | "selectedKey"
    | "clearBlockOpenDay"
    | "setTodoDone"
    | "unlinkTodo"
    | "updateTodo"
    | "addTodoChild"
    | "moveTodo"
    | "deleteTodo"
  >;
  /** The trees of the todos linked to the shown block, or `null` while they load. */
  nodes: readonly KeyedNode[] | null;
  /** Message of a failed read, or `null`. */
  error: string | null;
  /** The todos that "Move from inbox…" can link: open, without open subtasks. */
  linkable: readonly Linkable[];
  /** The parent of a todo as the lists know it (`null` for a root, `undefined` when unknown); lets a panel root whose parent is not drawn here be outdented. */
  parentOf?: (id: string) => string | null | undefined;
  /** Today, for the chips. */
  today: DateString;
  /** "Split todos longer than", in minutes, or `null` when off. */
  splitThreshold: number | null;
  /** The collapsed todos of the panel. */
  collapse: TodoCollapse;
  /** How full the shown occurrence is, or `null` while unknown. */
  load: BlockLoad | null;
  /** The `open` flag ("Fill this block with todos") of the shown block, or `null` while its values load (the switch is not shown before them). */
  open: BlockOpenState | null;
  /** The fill's proposals for this occurrence, most urgent first. Tentative: nothing is linked until accepted. */
  proposed: readonly Assignment[];
  /** The text and ancestors' texts (root first) of a todo as the lists know it, or `undefined` when it is in none of them. */
  describe: (todoId: string) => TodoDescription | undefined;
}

/** An option of "Move from inbox…": the path to the todo, its text, and its estimate (`Write report › Draft · 45m`). */
function linkableLabel({ node, path }: Linkable): string {
  const text = [...path, node.todo.text].join(" › ");
  return node.todo.estimate_min === null ? text : `${text} · ${formatDuration(node.todo.estimate_min)}`;
}

/**
 * The panel's "Todos for this block" section, shown for task blocks only:
 * the linked todos as trees with their subtasks (each with its done box,
 * Remove on the todo that is linked, which sends it back to the inbox, and
 * Edit, + subtask and Delete, as in the sidebar), a field that adds a todo to
 * this block on Enter, and a select that moves a todo from the inbox here
 * (only one without open subtasks; its path is part of its name).
 *
 * Above the list: how full the block is (`2 of 5 done · 45m free`) and the
 * switch "Fill this block with todos" (see {@link BlockFillSwitch}), shown
 * once the block's values have loaded. A linked todo that is part of a
 * bigger one (its parent is not linked here) names its ancestors above its
 * text. Below the list, the todos the fill would put in this block are
 * dashed "Proposed" rows with ✓ and × (see {@link ProposedTodos}).
 */
export function BlockTodos(props: BlockTodosProps) {
  const headingId = createUniqueId();
  const assignId = createUniqueId();
  const actions: TodoTreeActions = {
    setDone: (id, done) => props.detail.setTodoDone(id, done),
    update: (id, fields) => props.detail.updateTodo(id, fields),
    addChild: (parentId, fields) => props.detail.addTodoChild(parentId, fields),
    move: (id, parentId) => props.detail.moveTodo(id, parentId),
    remove: (id) => props.detail.deleteTodo(id),
  };
  /** The ancestors of a linked todo whose parent is not drawn here, muted above its text. */
  const breadcrumb = (node: KeyedNode) => {
    if (node.todo.parent_id === null || !props.nodes?.some((n) => n.id === node.id)) return undefined;
    const path = props.describe(node.id)?.path ?? [];
    return path.length > 0 ? <span class="todo-path">{path.join(" › ")}</span> : undefined;
  };
  return (
    <section class="dp-section" aria-labelledby={headingId}>
      <h3 class="dp-label" id={headingId} tabIndex={-1}>
        Todos for this block
      </h3>
      <Show when={blockSummary(props.load)}>{(text) => <p class="bt-summary">{text()}</p>}</Show>
      <Show when={props.open}>{(open) => <BlockFillSwitch detail={props.detail} open={open()} />}</Show>
      <Show when={props.error}>
        {(message) => (
          <p class="dp-error" role="alert">
            {message()}
          </p>
        )}
      </Show>
      <Show
        when={props.nodes?.length}
        fallback={
          <Show when={props.nodes}>
            <p class="dp-hint">No todos yet.</p>
          </Show>
        }
      >
        <TodoTree
          nodes={props.nodes ?? []}
          label="Linked todos"
          today={props.today}
          splitThreshold={props.splitThreshold}
          collapse={props.collapse}
          actions={actions}
          parentOf={props.parentOf}
          extras={(node) => () => ({
            meta: breadcrumb(node),
            action: node.todo.link ? (
              <button
                type="button"
                class="linkbtn"
                aria-label={`Remove ${node.todo.text}`}
                onClick={() => void props.detail.unlinkTodo(node.id)}
              >
                Remove
              </button>
            ) : undefined,
          })}
        />
      </Show>
      <ProposedTodos detail={props.detail} proposed={props.proposed} describe={props.describe} />
      <AddTodoInput label="Add a todo to this block" class="input dp-control" hintClass="dp-hint todo-add-hint-muted" onAdd={props.detail.addBlockTodo} />
      <Show when={props.linkable.length > 0}>
        <label class="visually-hidden" for={assignId}>
          Move from inbox
        </label>
        <select
          id={assignId}
          class="select dp-control"
          onChange={(e) => {
            const id = e.currentTarget.value;
            e.currentTarget.value = ""; // back to the prompt; the todo leaves the inbox once it is linked
            if (id) void props.detail.assignTodo(id);
          }}
        >
          <option value="">Move from inbox…</option>
          <For each={props.linkable}>{(item) => <option value={item.node.id}>{linkableLabel(item)}</option>}</For>
        </select>
      </Show>
    </section>
  );
}
