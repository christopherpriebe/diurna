import { type Accessor, Show, createMemo, createUniqueId } from "solid-js";
import type { Assignment, CoveringLink } from "../lib/api";
import type { DateString, Minutes } from "../lib/dates";
import { NO_ESTIMATE_NOTE, type FillNote, unplacedNote } from "../lib/todoChips";
import { proposalLabel } from "../lib/todoFill";
import { isPoolLeaf, walkNodes } from "../lib/todoTree";
import { type KeyedNode, type Moment, blockEnded, coveringLabel } from "../lib/todos";
import type { Todos } from "../state/todos";
import { AddTodoInput } from "./AddTodoInput";
import { NotFitSection } from "./NotFitSection";
import { SidebarSection } from "./SidebarSection";
import { TentativeLine } from "./TentativeLine";
import { type RowExtras, TodoTree, type TodoTreeActions } from "./TodoTree";

/** What Inbox says when open todos wait for a block and the plan proposes none for want of an estimate or an open block: what makes the fill place one. */
const EMPTY_PLAN_HINT = "Give a todo an estimate and turn on Open for todos in a block.";

/** Props for {@link TodoSections}. */
export interface TodoSectionsProps {
  /** The lists and their actions. */
  todos: Todos;
  /** Today, for the weekday-only labels of this week's blocks. */
  today: DateString;
  /** Open an occurrence in the detail panel and show its day (a click on a scheduled todo's block). */
  onOpen: (itemId: string, date: DateString, startMin: Minutes) => void;
  /** "Add work time" on a todo that does not fit: put `text` into quick-add and focus it. */
  onAddWorkTime: (text: string) => void;
}

/**
 * The sidebar's todo sections, each a tree of todos (see {@link TodoTree}):
 * Carried over (open work whose block has ended, on an earlier day or earlier
 * today), Inbox with the "Add a
 * todo" field, Scheduled (open work on upcoming blocks) and the last done
 * trees with Clear. A todo that has a block of its own says so under its
 * text: `Missed in Deep work, Tue` (`Deep work, today` for a block that ended
 * earlier today) with "Move to inbox" when the block has ended, else a button
 * that opens the block. Every row can be edited in
 * place, given subtasks, indented, outdented and deleted. Carried over,
 * Scheduled and Done only show when they have todos, as in the prototype. A
 * failed action shows its message under the sections.
 *
 * The fill (D59) shows on the leaves that wait for a block (Inbox and
 * Carried over): the block it would put the todo in (`→ Deep work, Tue 9am`,
 * "late" after the due date) with ✓ and ×, or one chip saying why not ("No
 * estimate — won't be planned", "Bigger than every open block", and so on).
 * "Plan all (n)" beside Inbox accepts every proposal in one step; a collapsed
 * parent says "+n proposed" for the proposals inside it, so the count never
 * hides rows. When todos wait for a block but the plan proposes nothing
 * for want of an estimate or an open block, a hint under Inbox says what to
 * do. Todos that got no block are listed under the sections with "Add work time", which
 * puts a block line into quick-add. The list is short: the row has the chip
 * that says why (and Split… for a todo that is too long and bigger than every
 * block, which the list leaves out), so only a todo that misses its due date
 * adds "by Sat" or "overdue". See {@link NotFitSection}.
 */
export function TodoSections(props: TodoSectionsProps) {
  const ids = {
    carried: createUniqueId(),
    inbox: createUniqueId(),
    scheduled: createUniqueId(),
    done: createUniqueId(),
    notFit: createUniqueId(),
  };
  const groups = () => props.todos.groups();
  const actions: TodoTreeActions = {
    setDone: (id, done) => props.todos.setDone(id, done),
    update: (id, fields) => props.todos.update(id, fields),
    addChild: (parentId, fields) => props.todos.addChild(parentId, fields),
    move: (id, parentId) => props.todos.move(id, parentId),
    remove: (id) => props.todos.remove(id),
  };

  /** The block a todo missed: `Deep work, Tue`, or `Deep work, today` when it ended earlier today. */
  const missedLabel = (block: CoveringLink, at: Moment) =>
    block.date === at.today ? `${block.block_title}, today` : coveringLabel(block, props.today, false);

  /**
   * What a row says about the block it missed: the block as {@link missedLabel}
   * writes it, or `null` when the todo has no block of its own, is done, or its
   * block has not ended. A memo, so a row redraws when the answer flips and not
   * with every new minute the lists were read at.
   */
  const missedIn = (node: KeyedNode) =>
    createMemo(() => {
      const block = node.covered_by;
      const at = props.todos.asOf();
      return node.todo.link && block && !node.todo.done && blockEnded(block, at) ? missedLabel(block, at) : null;
    });

  /** Where a todo with a block of its own is, and what to do about it. Nothing for a todo without one, a done one, or one covered by an ancestor's block. */
  const blockLine = (node: KeyedNode, missed: string | null): RowExtras => {
    const block = node.covered_by;
    if (!node.todo.link || !block || node.todo.done) return {};
    if (missed !== null) {
      return {
        meta: (
          <>
            Missed in {missed}{" "}
            <button
              type="button"
              class="linkbtn linkbtn-block"
              aria-label={`Move to inbox: ${node.todo.text}`}
              onClick={() => void props.todos.unlink(node.id)}
            >
              Move to inbox
            </button>
          </>
        ),
      };
    }
    return {
      meta: (
        <button
          type="button"
          class="linkbtn"
          aria-label={`Open ${coveringLabel(block, props.today)}`}
          onClick={() => props.onOpen(block.item_id, block.date, block.block_start_min)}
        >
          {coveringLabel(block, props.today)}
        </button>
      ),
    };
  };

  /** The tentative block of a pool leaf, under its text. */
  const tentative = (node: KeyedNode, assignment: Assignment) => {
    const label = () => {
      const block = props.todos.blockFor(assignment.item_id, assignment.date);
      return block ? proposalLabel(block, assignment.date, props.today) : "→ a block";
    };
    return (
      <TentativeLine
        todoText={node.todo.text}
        label={label()}
        late={assignment.late}
        onAccept={() => void props.todos.accept(assignment)}
        onSkip={() => void props.todos.skip(node.id, assignment.item_id, assignment.date)}
      />
    );
  };

  /**
   * A node's extras: where its block is, and the fill's proposal if it waits
   * for one. Whether the block has ended and whether the todo is in the pool
   * are decided in memos of their own, so the row keeps its buttons (and their
   * focus) when the lists are read again in a new minute that changes neither.
   */
  const extras = (node: KeyedNode): Accessor<RowExtras> => {
    const missed = missedIn(node);
    const inPool = createMemo(() => isPoolLeaf(node, props.todos.asOf()));
    return () => {
      const block = blockLine(node, missed());
      const assignment = inPool() ? props.todos.assignmentFor(node.id) : undefined;
      if (!assignment) return block;
      return {
        ...block,
        meta: (
          <>
            {block.meta}
            {tentative(node, assignment)}
          </>
        ),
      };
    };
  };

  /** Why the fill does not place a leaf that waits for a block: it has no estimate, or no block took it. */
  const fillNote = (node: KeyedNode): FillNote | null => {
    if (!isPoolLeaf(node, props.todos.asOf())) return null;
    const reason = props.todos.unplacedFor(node.id);
    if (reason) return unplacedNote(reason);
    return node.todo.estimate_min === null ? NO_ESTIMATE_NOTE : null;
  };

  /** How many proposals the fill has for todos at or below `node` (only pool leaves have one). */
  const proposedBelow = (node: KeyedNode): number => {
    let count = 0;
    walkNodes([node], (n) => {
      if (props.todos.assignmentFor(n.id)) count++;
    });
    return count;
  };

  /** The open leaves that wait for a block (Inbox and Carried over): whether there are any, and whether any has an estimate. */
  const pool = createMemo(() => {
    const found = { any: false, estimated: false };
    const lists = groups();
    if (!lists) return found;
    const at = props.todos.asOf();
    for (const list of [lists.inbox, lists.carried]) {
      walkNodes(list, (node) => {
        if (!isPoolLeaf(node, at)) return;
        found.any = true;
        if (node.todo.estimate_min !== null) found.estimated = true;
      });
    }
    return found;
  });

  /**
   * Todos wait for a block and the plan proposes nothing, for want of an
   * estimate or of an open block. When estimated todos and open blocks exist
   * but nothing fits, the hint would be wrong; the not-fit notice says why.
   */
  const emptyHint = () => pool().any && props.todos.assignments().length === 0 && (!pool().estimated || !props.todos.hasBlocks());

  const tree = (label: string, nodes: readonly KeyedNode[] | undefined) => (
    <TodoTree
      nodes={nodes ?? []}
      label={label}
      today={props.today}
      splitThreshold={props.todos.threshold()}
      collapse={props.todos.collapse}
      actions={actions}
      extras={extras}
      fill={fillNote}
      proposedBelow={proposedBelow}
    />
  );

  return (
    <>
      <Show when={groups()?.carried.length}>
        <SidebarSection id={ids.carried} title="Carried over" warn>
          {tree("Carried over todos", groups()?.carried)}
        </SidebarSection>
      </Show>
      <SidebarSection
        id={ids.inbox}
        title="Inbox"
        focusFallback
        action={
          <Show when={props.todos.assignments().length > 0}>
            <button type="button" class="linkbtn" onClick={() => void props.todos.applyFill(props.todos.assignments())}>
              Plan all ({props.todos.assignments().length})
            </button>
          </Show>
        }
      >
        <Show
          when={groups()?.inbox.length}
          fallback={
            <Show when={groups()}>
              <Show when={!emptyHint()} fallback={<p class="sb-empty">{EMPTY_PLAN_HINT}</p>}>
                <p class="sb-empty">Nothing unscheduled. Open a task block to assign todos to it.</p>
              </Show>
            </Show>
          }
        >
          {tree("Inbox todos", groups()?.inbox)}
        </Show>
        <Show when={groups()?.inbox.length && emptyHint()}>
          <p class="sb-empty">{EMPTY_PLAN_HINT}</p>
        </Show>
        <AddTodoInput label="Add a todo" onAdd={props.todos.add} />
      </SidebarSection>
      <Show when={groups()?.scheduled.length}>
        <SidebarSection id={ids.scheduled} title="Scheduled">
          {tree("Scheduled todos", groups()?.scheduled)}
        </SidebarSection>
      </Show>
      <Show when={groups()?.done_count}>
        {(count) => (
          <SidebarSection
            id={ids.done}
            title={`Done (${count()})`}
            action={
              <button
                type="button"
                class="linkbtn"
                aria-label="Clear done todos"
                onClick={() => void props.todos.clearDone()}
              >
                Clear
              </button>
            }
          >
            {tree("Done todos", groups()?.done_recent)}
          </SidebarSection>
        )}
      </Show>
      <NotFitSection id={ids.notFit} todos={props.todos} today={props.today} onAddWorkTime={props.onAddWorkTime} />
      <Show when={props.todos.error()}>
        {(message) => (
          <p class="sb-error" role="alert">
            {message()}
          </p>
        )}
      </Show>
    </>
  );
}
