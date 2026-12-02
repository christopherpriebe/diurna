/**
 * Renders a {@link TodoTree} on todos given as a flat list (the trees are
 * built by the demo's `todoForest`, see `treesOf`), with spies for every
 * action and a collapse state kept in the given storage.
 */
import { render } from "@solidjs/testing-library";
import { createMemo, createSignal } from "solid-js";
import { vi } from "vitest";
import type { Todo } from "../lib/api";
import type { CollapseStorage, TodoSurface } from "../lib/todoCollapse";
import { TodoTree, type TodoTreeActions } from "../components/TodoTree";
import { createTodoCollapse } from "../state/todoCollapse";
import type { KeyedNode } from "../lib/todos";
import { walkNodes } from "../lib/todoTree";
import { TODAY, treesOf } from "./todoFixtures";

/** Options for {@link renderTree}. */
export interface RenderTreeOptions {
  /** The day the chips are written for. */
  today?: string;
  /** The surface whose collapse state the tree uses. */
  surface?: TodoSurface;
  /** Where the collapse state is kept; the browser's `localStorage` by default. */
  storage?: CollapseStorage;
  /** What `move` resolves to. */
  moved?: boolean;
  /**
   * Make `move` real: the todo gets its new parent and the trees are drawn
   * again (as new rows, like the app's reload does) this many milliseconds
   * after `move` has resolved. Needs `moved` left out or `true`.
   */
  redrawAfter?: number;
  /** Draw only the trees of these todos as the roots of the list, like the panel's list of linked todos (their `parent_id` stays). */
  only?: string[];
  /** "Split todos longer than" in minutes; off when left out. */
  splitThreshold?: number | null;
  /** The `parentOf` of the tree. */
  parentOf?: (id: string) => string | null | undefined;
}

/** The nodes of `trees` with these ids, each with its subtree, in the order given. */
function pick(trees: readonly KeyedNode[], ids: readonly string[]): KeyedNode[] {
  const found = new Map<string, KeyedNode>();
  walkNodes(trees, (node) => found.set(node.id, node));
  return ids.flatMap((id) => found.get(id) ?? []);
}

/** Render a tree of `todos` and return its spies. */
export function renderTree(todos: Todo[], options: RenderTreeOptions = {}) {
  const collapse = createTodoCollapse(options.surface ?? "sidebar", options.storage);
  const [current, setCurrent] = createSignal(todos);
  const redrawAfter = options.redrawAfter;
  const actions = {
    setDone: vi.fn(),
    update: vi.fn(),
    addChild: vi.fn(),
    move: vi.fn(async (id: string, parentId: string | null) => {
      if (redrawAfter !== undefined) {
        setTimeout(() => setCurrent((all) => all.map((t) => (t.id === id ? { ...t, parent_id: parentId } : t))), redrawAfter);
      }
      return options.moved ?? true;
    }),
    remove: vi.fn(),
  } satisfies TodoTreeActions;
  const today = options.today ?? TODAY;
  const result = render(() => {
    const nodes = createMemo(() => {
      const trees = treesOf(current(), today);
      return options.only ? pick(trees, options.only) : trees;
    });
    return (
      <TodoTree
        nodes={nodes()}
        label="Todos"
        today={today}
        splitThreshold={options.splitThreshold ?? null}
        collapse={collapse}
        actions={actions}
        parentOf={options.parentOf}
      />
    );
  });
  return { ...result, actions, collapse };
}
