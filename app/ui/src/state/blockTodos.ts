/**
 * The todos linked to the occurrence shown in the detail panel, for its
 * "Todos for this block" section, as trees with their subtasks. Only task
 * blocks have the section, so only a selected `core/block` is read.
 *
 * The block says which todos are linked to it; their subtrees (and the
 * effective due date, priority and parts of every node) come from the
 * sidebar's lists, see `blockTrees`.
 *
 * Its load (done of all, free time) is read with the list, from
 * `blockLoads` for the occurrence's day. When only the load cannot be read
 * there is none (the header line goes) and the list is shown all the same.
 *
 * The list is read again when the occurrence changes and whenever the
 * sidebar's lists have reloaded (`Todos.loads`), which is what every todo
 * or calendar change leads to; so the section and the sidebar always agree.
 * Answers are numbered and a stale one is dropped. Changing the occurrence
 * clears the list first, so another block's todos are never shown. A read is
 * merged into the list shown, so unchanged rows keep their elements. The
 * writes are not here: they are actions of the panel (see `detail`).
 *
 * @module
 */
import { type Accessor, createEffect, createMemo, createSignal, on } from "solid-js";
import { createStore, reconcile } from "solid-js/store";
import { type Api, type BlockLoad, normalizeError } from "../lib/api";
import { focusPanelTodo } from "../lib/focus";
import { BLOCK_TYPE_ID, type KeyedNode } from "../lib/todos";
import { allTodoIds, ancestorIds, blockTrees, walkNodes } from "../lib/todoTree";
import type { Detail } from "./detail";
import type { Selection } from "./detailPanel";
import type { Todos } from "./todos";
import { type TodoCollapse, createTodoCollapse } from "./todoCollapse";

/** The linked todos of the selected block. */
export interface BlockTodoList {
  /** The trees of the todos linked to the selected block (done ones too), or `null` while they load or when no block is shown. */
  nodes: Accessor<KeyedNode[] | null>;
  /** How full the shown occurrence is (leaf counts and free time), or `null` while it loads, when no block is shown, or when the backend has no load for it. */
  load: Accessor<BlockLoad | null>;
  /** Message of the latest failed read, or `null`. */
  error: Accessor<string | null>;
  /** Which todos of the panel are collapsed (remembered in `localStorage`, apart from the sidebar's). */
  collapse: TodoCollapse;
  /**
   * Expand the ancestors of todo `id` in the panel, so its row is shown, and
   * put focus on its checkbox as soon as the panel has its list and has
   * placed focus itself (on its heading). `block` is the occurrence that is
   * about to be shown (call this before opening it). Nothing is focused when
   * the block's list turns out not to have the todo, when reading it fails, or
   * when the selection moves to another occurrence first.
   */
  reveal: (id: string, block: Selection) => void;
}

/** Whether two selections name the same occurrence (`null` only equals `null`). */
const sameTarget = (a: Selection | null, b: Selection | null) =>
  a?.itemId === b?.itemId && a?.date === b?.date;

/** Follow the selection of `detail` and the reloads of `todos`. */
export function createBlockTodoList(
  api: Api,
  todos: Pick<Todos, "loads" | "groups">,
  detail: Pick<Detail, "selection" | "item" | "focusPending">,
): BlockTodoList {
  // A store, reconciled by id on each read, so rows that did not change keep their elements (and the focus in them).
  const [state, setState] = createStore<{ list: KeyedNode[] | null }>({ list: null });
  const [error, setError] = createSignal<string | null>(null);
  const [load, setLoad] = createSignal<BlockLoad | null>(null);
  const collapse = createTodoCollapse("panel");
  let latest = 0;
  /** The todo that a search asked for in `block`, to be focused once the list has it and the panel is done placing focus. */
  const [wanted, setWanted] = createSignal<{ id: string; block: Selection } | null>(null);

  /** Whether the list shown has todo `id`. */
  const has = (id: string): boolean => {
    let found = false;
    if (state.list) walkNodes(state.list, (node) => (found ||= node.id === id));
    return found;
  };

  createEffect(() => {
    const id = wanted()?.id;
    if (id === undefined || detail.focusPending() || !has(id)) return;
    setWanted(null);
    // After the rows that were collapsed have been drawn.
    requestAnimationFrame(() => focusPanelTodo(id));
  });

  // The user moved on before the todo could be focused: a later list must not take focus from where they went.
  createEffect(
    on(
      detail.selection,
      (sel) => {
        const request = wanted();
        if (request && !sameTarget(sel, request.block)) setWanted(null);
      },
      { defer: true },
    ),
  );

  /** The occurrence to read: the selection, once its item is known to be a task block. */
  const target = createMemo<Selection | null>(
    () => {
      const sel = detail.selection();
      const item = detail.item();
      return sel && item?.id === sel.itemId && item.type_id === BLOCK_TYPE_ID ? sel : null;
    },
    null,
    { equals: sameTarget },
  );

  createEffect(
    on([target, todos.loads], ([sel], previous) => {
      const request = ++latest;
      if (!previous || !sameTarget(previous[0], sel)) {
        setState("list", null);
        setLoad(null);
        setError(null);
      }
      if (!sel) return;
      // The load is only a header line: when it cannot be read, the linked todos still show.
      Promise.all([
        api.todosForOccurrence(sel.itemId, sel.date),
        api.blockLoads(sel.date, sel.date).catch((): BlockLoad[] => []),
      ])
        .then(([found, loads]) => {
          if (request !== latest) return;
          const lists = todos.groups();
          setState("list", reconcile(blockTrees(found, lists, sel), { key: "id" }));
          setLoad(loads.find((l) => l.item_id === sel.itemId && l.date === sel.date) ?? null);
          if (lists) collapse.prune(allTodoIds(lists));
          setError(null);
          const id = wanted()?.id;
          if (id !== undefined && !has(id)) setWanted(null); // not in this block's list: nothing to focus
        })
        .catch((e: unknown) => {
          if (request !== latest) return;
          setError(normalizeError(e).message);
          setWanted(null); // no list to focus in; a later one is not what the search was for
        });
    }),
  );

  return {
    nodes: () => state.list,
    load,
    error,
    collapse,
    reveal: (id, block) => {
      const lists = todos.groups();
      if (lists) collapse.expandAll(ancestorIds(lists, id));
      setWanted({ id, block });
    },
  };
}
