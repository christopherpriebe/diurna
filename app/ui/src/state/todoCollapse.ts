/**
 * Which todos of a surface are collapsed. Everything is expanded by default;
 * the collapsed ids are remembered per surface (the sidebar and the detail
 * panel keep their own) in `localStorage`, see `lib/todoCollapse`. Todos that
 * no longer exist are dropped from the stored ids when {@link TodoCollapse.prune}
 * is told which ones do.
 *
 * @module
 */
import { createSignal } from "solid-js";
import {
  type CollapseStorage,
  type TodoSurface,
  browserStorage,
  readCollapsed,
  writeCollapsed,
} from "../lib/todoCollapse";

/** The collapsed todos of one surface and how to change them. */
export interface TodoCollapse {
  /** Whether the children of todo `id` are hidden. Reactive. */
  isCollapsed: (id: string) => boolean;
  /** Hide the children of `id`. */
  collapse: (id: string) => void;
  /** Show the children of `id`. */
  expand: (id: string) => void;
  /** Flip it. */
  toggle: (id: string) => void;
  /** Show the children of all of `ids` (the ancestors of a todo that has to be seen). */
  expandAll: (ids: readonly string[]) => void;
  /** Forget the collapsed ids that are not in `known`. */
  prune: (known: ReadonlySet<string>) => void;
}

/** Create the collapse state of `surface`, reading what was stored. `storage` is the browser's unless given. */
export function createTodoCollapse(
  surface: TodoSurface,
  storage: CollapseStorage | null = browserStorage(),
): TodoCollapse {
  const [ids, setIds] = createSignal<ReadonlySet<string>>(readCollapsed(storage, surface));
  /** Set the ids and remember them. */
  const change = (next: ReadonlySet<string>) => {
    setIds(next);
    writeCollapsed(storage, surface, next);
  };
  const without = (drop: readonly string[]) => new Set([...ids()].filter((id) => !drop.includes(id)));
  return {
    isCollapsed: (id) => ids().has(id),
    collapse: (id) => {
      if (!ids().has(id)) change(new Set([...ids(), id]));
    },
    expand: (id) => {
      if (ids().has(id)) change(without([id]));
    },
    toggle: (id) => change(ids().has(id) ? without([id]) : new Set([...ids(), id])),
    expandAll: (list) => {
      if (list.some((id) => ids().has(id))) change(without(list));
    },
    prune: (known) => {
      const kept = [...ids()].filter((id) => known.has(id));
      if (kept.length !== ids().size) change(new Set(kept));
    },
  };
}
