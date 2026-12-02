import { type Accessor, For, type JSX, createMemo } from "solid-js";
import type { TaskFields, Todo } from "../lib/api";
import type { DateString } from "../lib/dates";
import { ownCheckbox } from "../lib/focus";
import type { FillNote } from "../lib/todoChips";
import type { KeyedNode } from "../lib/todos";
import type { TodoCollapse } from "../state/todoCollapse";
import { TodoRow } from "./TodoRow";

/** What a tree can do to its todos; the sidebar and the panel each supply theirs. */
export interface TodoTreeActions {
  /** Mark the todo done or open again. */
  setDone: (id: string, done: boolean) => unknown;
  /** Save the editor's fields of a todo (one call). */
  update: (id: string, fields: TaskFields) => unknown;
  /** Add a subtask under `parentId`. */
  addChild: (parentId: string, fields: TaskFields) => unknown;
  /** Move a todo with its subtree under `parentId` (`null`: to the root). Resolves to whether it moved, once the rows have been redrawn if it can tell. */
  move: (id: string, parentId: string | null) => Promise<boolean>;
  /** Delete a todo with its subtree. */
  remove: (id: string) => unknown;
}

/** What a row gets besides the tree's own parts. */
export interface RowExtras {
  /** The line under the row. */
  meta?: JSX.Element;
  /** A control beside the row's text. */
  action?: JSX.Element;
}

/** Props for {@link TodoTree}. */
export interface TodoTreeProps {
  /** The root nodes; the rest of each tree hangs below them. */
  nodes: readonly KeyedNode[];
  /** Accessible name of the tree. */
  label: string;
  /** Today, for the chips. */
  today: DateString;
  /** "Split todos longer than", in minutes, or `null` when off: an open leaf with a longer estimate is "Too long". */
  splitThreshold: number | null;
  /** The collapsed nodes of the surface this tree is on. */
  collapse: TodoCollapse;
  /** The writes. */
  actions: TodoTreeActions;
  /**
   * The meta line and action of the row of `node`, as an accessor made once per
   * row. The row redraws them when the accessor's result changes, so work that
   * should not rebuild the buttons (and drop their focus) belongs in memos
   * created by this function.
   */
  extras?: (node: KeyedNode) => Accessor<RowExtras>;
  /** The chip that says why the fill does not place the todo of `node`, or `null`. Read inside the row, so it follows the plan without redrawing the row. */
  fill?: (node: KeyedNode) => FillNote | null;
  /** How many proposals the fill has for todos in the subtree of `node`; a collapsed parent shows them as "+n proposed". Read inside the row. */
  proposedBelow?: (node: KeyedNode) => number;
  /**
   * The parent of a todo as the app's lists know it: `null` for a root,
   * `undefined` when it is unknown. Only a list whose roots can have a parent
   * that is not drawn (the panel's) needs it: it says where a root goes when
   * outdented. Without an answer, such a root cannot be outdented.
   */
  parentOf?: (id: string) => string | null | undefined;
}

/** How many animation frames to look for a moved row before giving up on putting focus on it. */
const FOCUS_FRAMES = 30;

/**
 * A list of todo trees, as the sidebar's sections and the panel's "Todos for
 * this block" show them: nested `ul`/`li` lists, one `li` per todo (see
 * {@link TodoRow}) with its children in a list inside it. Children are drawn
 * one step in per level up to six; deeper rows stay put and show their
 * level. Open leaves over `splitThreshold` are marked "Too long". Which todos are collapsed comes from `collapse` (everything is
 * expanded by default and the choice is remembered per surface).
 *
 * Indenting (Alt+→) moves a todo under the sibling above it, outdenting
 * (Alt+←) to the level of its parent, both with one `move`. A root of the
 * panel can have a parent that is not drawn: it is only indented under a
 * sibling that has the same parent, and outdented to the parent's own parent
 * (see `parentOf`). Once the move went through, the parent that received the
 * todo is expanded and, when the row has been drawn at its new place (also in
 * another section of the sidebar), focus goes back to it.
 */
export function TodoTree(props: TodoTreeProps) {
  let tree: HTMLUListElement | undefined;

  /**
   * The row of todo `id`, if it is drawn. Looked up in the whole surface the
   * tree is on (its `aside`, else the document), not just in this list: a move can send the todo
   * to another section of the sidebar.
   */
  const rowOf = (id: string): HTMLElement | undefined => {
    const surface: ParentNode = tree?.closest("aside") ?? document;
    return [...surface.querySelectorAll<HTMLElement>("li.todo")].find((el) => el.dataset.todoId === id);
  };

  /** Whether `row` hangs under todo `parentId`: a root when there is none (or when that parent is not drawn at all). */
  const underParent = (row: HTMLElement, parentId: string | null): boolean => {
    const above = row.parentElement?.closest<HTMLElement>("li.todo");
    if (above) return above.dataset.todoId === parentId;
    return parentId === null || rowOf(parentId) === undefined;
  };

  /**
   * Put focus on the checkbox of the row of todo `id` once it is drawn under
   * `parentId`. The row that was there before the move (`old`) is not it: a
   * moved row is a new element, and the old one is still there until the
   * lists have been read again. A row that was never replaced keeps its focus.
   */
  const focusRow = (id: string, parentId: string | null, old: HTMLElement | undefined, framesLeft = FOCUS_FRAMES) => {
    const row = rowOf(id);
    const box = ownCheckbox(row);
    if (row && box && row !== old && underParent(row, parentId)) box.focus();
    else if (framesLeft > 0) requestAnimationFrame(() => focusRow(id, parentId, old, framesLeft - 1));
  };

  const move = async (id: string, parentId: string | null) => {
    const old = rowOf(id);
    if (!(await props.actions.move(id, parentId))) return;
    if (parentId !== null) props.collapse.expand(parentId);
    focusRow(id, parentId, old);
  };

  return (
    <ul ref={tree} aria-label={props.label} class="todo-list todo-tree">
      <Level tree={props} nodes={props.nodes} level={1} parent={null} ancestors={[]} move={move} />
    </ul>
  );
}

/** Props for {@link Level}. */
interface LevelProps {
  tree: TodoTreeProps;
  /** The siblings at this level. */
  nodes: readonly KeyedNode[];
  /** 1 for the roots. */
  level: number;
  /** The node these hang under, or `null` for roots. */
  parent: KeyedNode | null;
  /** The todos above these, root first. */
  ancestors: readonly Todo[];
  /** Move with focus handling. */
  move: (id: string, parentId: string | null) => Promise<void>;
}

/** Where outdenting a node of this level goes: `undefined` when it cannot be outdented, `null` for the root. */
function outdentTarget(
  node: KeyedNode,
  parent: KeyedNode | null,
  parentOf: TodoTreeProps["parentOf"],
): string | null | undefined {
  if (parent) return parent.todo.parent_id;
  // A root of the panel whose parent is not drawn: its parent's parent, if the lists know it.
  return node.todo.parent_id === null ? undefined : parentOf?.(node.todo.parent_id);
}

/** The rows of one level, each with the level below it. */
function Level(props: LevelProps) {
  const { actions, collapse } = props.tree;
  return (
    <For each={props.nodes}>
      {(node, index) => {
        const rowExtras = props.tree.extras?.(node);
        const extras = createMemo(() => rowExtras?.() ?? {});
        const previous = () => props.nodes[index() - 1];
        // The siblings of a root share a parent only when the list holds the todos of one tree; the panel's can be of several.
        const indentUnder = () => {
          const above = previous();
          return above && above.todo.parent_id === node.todo.parent_id ? above.id : undefined;
        };
        const outdentTo = () => outdentTarget(node, props.parent, props.tree.parentOf);
        const children = () => node.children;
        return (
          <TodoRow
            node={node}
            today={props.tree.today}
            ancestors={props.ancestors}
            level={props.level}
            parent={props.parent}
            splitThreshold={props.tree.splitThreshold}
            fill={props.tree.fill?.(node) ?? null}
            hiddenProposals={children().length > 0 && collapse.isCollapsed(node.id) ? (props.tree.proposedBelow?.(node) ?? 0) : 0}
            expanded={children().length > 0 ? !collapse.isCollapsed(node.id) : undefined}
            onToggle={() => collapse.toggle(node.id)}
            onExpand={() => collapse.expand(node.id)}
            onIndent={indentUnder() !== undefined ? () => void props.move(node.id, indentUnder() ?? null) : undefined}
            onOutdent={outdentTo() !== undefined ? () => void props.move(node.id, outdentTo() ?? null) : undefined}
            onDone={(done) => void actions.setDone(node.id, done)}
            onUpdate={(fields) => void actions.update(node.id, fields)}
            onAddChild={(fields) => void actions.addChild(node.id, fields)}
            onDelete={() => void actions.remove(node.id)}
            meta={extras().meta}
            action={extras().action}
          >
            <Level
              tree={props.tree}
              nodes={children()}
              level={props.level + 1}
              parent={node}
              ancestors={[...props.ancestors, node.todo]}
              move={props.move}
            />
          </TodoRow>
        );
      }}
    </For>
  );
}
