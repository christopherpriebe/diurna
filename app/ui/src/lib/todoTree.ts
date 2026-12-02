/**
 * Pure helpers over the todo trees the interface keeps (see `KeyedNode`):
 * walking them, finding a node's ancestors, the trees of one block for the
 * detail panel, and the nodes that "Move from inbox…" can link.
 */
import type { Todo } from "./api";
import { type DateString, type Minutes, minutesFromNow } from "./dates";
import { type KeyedNode, type Moment, PRIORITY_RANK, type TodoLists, blockEnded, hasOpenParts } from "./todos";

/** The four tree lists of `lists`, in the order the sidebar shows them. */
function roots(lists: TodoLists): KeyedNode[][] {
  return [lists.carried, lists.inbox, lists.scheduled, lists.done_recent];
}

/** Call `visit` on every node of `nodes` and below, parents before children, with the nodes on the way down to it (root first). */
export function walkNodes(
  nodes: readonly KeyedNode[],
  visit: (node: KeyedNode, ancestors: readonly KeyedNode[]) => void,
  ancestors: readonly KeyedNode[] = [],
): void {
  for (const node of nodes) {
    visit(node, ancestors);
    walkNodes(node.children, visit, [...ancestors, node]);
  }
}

/** Like {@link walkNodes}, over the four tree lists of `lists` in turn. */
function walkLists(lists: TodoLists, visit: (node: KeyedNode, ancestors: readonly KeyedNode[]) => void): void {
  for (const list of roots(lists)) walkNodes(list, visit);
}

/** Every todo id in `lists`, at any depth. */
export function allTodoIds(lists: TodoLists): Set<string> {
  const ids = new Set<string>();
  walkLists(lists, (node) => ids.add(node.id));
  return ids;
}

/** The node of todo `id` in `lists` and the nodes above it (root first), or `undefined` when it is in none of them. */
function locate(lists: TodoLists, id: string): { node: KeyedNode; ancestors: readonly KeyedNode[] } | undefined {
  let found: { node: KeyedNode; ancestors: readonly KeyedNode[] } | undefined;
  walkLists(lists, (node, ancestors) => {
    if (node.id === id) found = { node, ancestors };
  });
  return found;
}

/** The ids of the ancestors of todo `id`, root first; empty for a root or an unknown id. */
export function ancestorIds(lists: TodoLists, id: string): string[] {
  return locate(lists, id)?.ancestors.map((a) => a.id) ?? [];
}

/** The parent id of todo `id` as the lists know it: `null` for a root, `undefined` when the todo is in none of the lists. */
export function parentIdOf(lists: TodoLists, id: string): string | null | undefined {
  return locate(lists, id)?.node.todo.parent_id;
}

/** The node of todo `id` in `lists` and the texts of its ancestors (root first), or `undefined` when it is in none of them. */
export function findNode(lists: TodoLists, id: string): { node: KeyedNode; path: string[] } | undefined {
  const found = locate(lists, id);
  return found && { node: found.node, path: found.ancestors.map((a) => a.todo.text) };
}

/**
 * Whether the fill considers `node`: an open leaf that no link to a block that
 * has not ended covers (an unlinked todo, or a carried-over one, which
 * includes a todo whose block ended earlier today). Whether it gets a block
 * also depends on its estimate.
 */
export function isPoolLeaf(node: KeyedNode, at: Moment): boolean {
  if (node.todo.done || hasOpenParts(node)) return false;
  return node.covered_by === null || blockEnded(node.covered_by, at);
}

/**
 * Whether the block of any open todo in `lists` ends after minute `from` and
 * up to minute `to` of day `day` (a block that began the day before counts
 * when it ends on `day`). Such a todo is missed at that minute, so the lists
 * are due for a reload.
 */
export function blockEndsBetween(lists: TodoLists, day: DateString, from: Minutes, to: Minutes): boolean {
  let ends = false;
  walkLists(lists, (node) => {
    const block = node.covered_by;
    if (!block || node.todo.done) return;
    const end = minutesFromNow(block.date, block.block_end_min, day);
    if (end > from && end <= to) ends = true;
  });
  return ends;
}

/** A node for a todo that is in none of the lists: it stands alone, with its own values. */
function standalone(todo: Todo): KeyedNode {
  return {
    id: todo.id,
    todo,
    children: [],
    effective_due: todo.due,
    effective_priority: todo.priority ?? "normal",
    parts_min: null,
    unestimated_parts: 0,
    covered_by: null,
  };
}

/** The occurrence whose todos are shown. */
interface Block {
  itemId: string;
  date: string;
}

/** Whether `todo` is linked to a different occurrence than `block`. */
const linkedElsewhere = (todo: Todo, block: Block): boolean =>
  todo.link !== null && (todo.link.item_id !== block.itemId || todo.link.date !== block.date);

/** A copy of `node` made of plain objects, without the children linked to another occurrence than `block`. */
function copyForBlock(node: KeyedNode, block: Block): KeyedNode {
  return {
    ...node,
    todo: { ...node.todo, link: node.todo.link && { ...node.todo.link } },
    covered_by: node.covered_by && { ...node.covered_by },
    children: node.children.filter((c) => !linkedElsewhere(c.todo, block)).map((c) => copyForBlock(c, block)),
  };
}

/**
 * The trees the detail panel shows for the todos linked to an occurrence. The
 * linked todos come from the block itself (so a done one is there even when
 * it has left the sidebar's recent list); each is shown with its subtree from
 * `lists`, minus the parts linked to another block, which go with that block.
 * A linked todo with a linked todo anywhere above it (its parent, grandparent
 * and so on) is only shown inside that one. The
 * result is fresh plain objects, ready to be merged into the list on screen.
 */
export function blockTrees(linked: readonly Todo[], lists: TodoLists | null, block: Block): KeyedNode[] {
  const index = new Map<string, KeyedNode>();
  if (lists) walkLists(lists, (node) => index.set(node.id, node));
  const linkedIds = new Set(linked.map((t) => t.id));
  const parents = new Map<string, string | null>(linked.map((t) => [t.id, t.parent_id]));
  if (lists) walkLists(lists, (node) => parents.set(node.id, node.todo.parent_id));
  /** Whether a linked todo is above `todo`; stops at a todo the lists do not know and after as many steps as there are todos (a cycle cannot happen, but this must end). */
  const underLinked = (todo: Todo): boolean => {
    let id = todo.parent_id;
    for (let steps = parents.size; id !== null && steps > 0; steps--) {
      if (linkedIds.has(id)) return true;
      id = parents.get(id) ?? null;
    }
    return false;
  };
  return linked.filter((t) => !underLinked(t)).map((t) => copyForBlock(index.get(t.id) ?? standalone(t), block));
}

/** An open node that can be linked to a block, with the texts of its ancestors. */
export interface Linkable {
  /** The node; it has no open children and no link covers it. */
  node: KeyedNode;
  /** The texts of its ancestors, root first. */
  path: string[];
}

/**
 * The nodes "Move from inbox…" offers: open nodes without open children that
 * no link covers, plus the ones only an ended link covers (carried over: they
 * go back to the pool). They come in fill order: effective due date
 * (overdue counts as today, none comes last), then effective priority
 * (high first), then their place in the inbox and carried over lists. (The
 * store refuses to link a node that has open children, and a node covered by
 * a link that is still ahead already goes with that block.)
 */
export function linkableNodes(lists: TodoLists, at: Moment): Linkable[] {
  const found: Linkable[] = [];
  for (const list of [lists.inbox, lists.carried]) {
    walkNodes(list, (node, ancestors) => {
      if (isPoolLeaf(node, at)) found.push({ node, path: ancestors.map((a) => a.todo.text) });
    });
  }
  /** The day the fill would count the node's due date as: overdue is today, none is `null` (last). */
  const dueDay = (l: Linkable): DateString | null => {
    const d = l.node.effective_due;
    return d === null ? null : d < at.today ? at.today : d;
  };
  return found.sort((a, b) => {
    const [da, db] = [dueDay(a), dueDay(b)];
    if (da !== db) return da === null ? 1 : db === null ? -1 : da < db ? -1 : 1;
    return PRIORITY_RANK[b.node.effective_priority] - PRIORITY_RANK[a.node.effective_priority];
  });
}
