/**
 * Where the collapsed todos of a surface (the sidebar, the detail panel) are
 * kept: a JSON list of todo ids in `localStorage`. Storage can be missing,
 * full or blocked, and what is in it can be anything, so every access is
 * guarded: a failed read means "nothing collapsed" and a failed write only
 * means the state is not remembered.
 */

/** The surfaces that remember which todos are collapsed. */
export type TodoSurface = "sidebar" | "panel";

/** The part of `Storage` that is used. */
export type CollapseStorage = Pick<Storage, "getItem" | "setItem">;

/** The `localStorage` key of a surface. */
export function collapseKey(surface: TodoSurface): string {
  return `diurna.todos.collapsed.${surface}`;
}

/** The browser's `localStorage`, or `null` where it is missing or blocked (accessing it can throw). */
export function browserStorage(): CollapseStorage | null {
  try {
    return globalThis.localStorage ?? null;
  } catch {
    return null;
  }
}

/** The collapsed ids stored for `surface`; empty when nothing usable is stored. */
export function readCollapsed(storage: CollapseStorage | null, surface: TodoSurface): Set<string> {
  try {
    const raw = storage?.getItem(collapseKey(surface));
    const parsed: unknown = raw ? JSON.parse(raw) : [];
    return new Set(Array.isArray(parsed) ? parsed.filter((id): id is string => typeof id === "string") : []);
  } catch {
    return new Set();
  }
}

/** Store the collapsed ids of `surface`; a failure is ignored. */
export function writeCollapsed(storage: CollapseStorage | null, surface: TodoSurface, ids: ReadonlySet<string>): void {
  try {
    storage?.setItem(collapseKey(surface), JSON.stringify([...ids]));
  } catch {
    // Not remembered; the next change tries again.
  }
}
