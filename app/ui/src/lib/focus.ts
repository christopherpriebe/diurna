/**
 * Where keyboard focus goes: onto an occurrence, a todo or the calendar, off a
 * row that is about to disappear, and around inside a modal dialog (Tab trap).
 */
import type { DateString } from "./dates";

/** Whether a grid box lies inside the scroll container it is in (a box outside any is counted as in view). */
function inView(el: HTMLElement): boolean {
  const area = el.closest(".wk-scroll");
  if (!area) return true;
  const box = el.getBoundingClientRect();
  const frame = area.getBoundingClientRect();
  return box.top >= frame.top && box.bottom <= frame.bottom;
}

/**
 * The grid or month button of one occurrence, found by its `data-item-id` and
 * `data-date`, or `null`. An occurrence may have several boxes on the grid (a
 * night, or an item across midnight, in each column it runs through; the first
 * hour of a day at the bottom of the previous column too, D53). A box marked
 * `data-ahead` (that bottom copy, which is `aria-hidden` and not a tab stop)
 * is only returned when it is the sole box, even when it is the only one in
 * view: focusing the other copy scrolls the grid to it. Among the rest the one
 * in view wins, so that focus returns to what the user is looking at and the
 * grid does not scroll, then the first in document order.
 */
export function findOccurrence(itemId: string, date: DateString): HTMLElement | null {
  const matches = [...document.querySelectorAll<HTMLElement>("[data-item-id]")].filter(
    (el) => el.dataset.itemId === itemId && el.dataset.date === date,
  );
  const reachable = matches.filter((el) => el.dataset.ahead !== "true");
  const pool = reachable.length > 0 ? reachable : matches;
  return pool.find(inView) ?? pool[0] ?? null;
}

/**
 * Move focus to the grid or month button of one occurrence (see
 * {@link findOccurrence}). Returns whether there was one that took focus.
 */
export function focusOccurrence(itemId: string, date: DateString): boolean {
  const el = findOccurrence(itemId, date);
  el?.focus();
  return el !== null && document.activeElement === el;
}

/** Whether keyboard focus is on a grid or month button of the occurrence `itemId` on `date`. */
export function occurrenceHasFocus(itemId: string, date: DateString): boolean {
  const at = document.activeElement;
  return at instanceof HTMLElement && at.dataset.itemId === itemId && at.dataset.date === date;
}

/** Whether focus has fallen to the page itself, as it does when the focused element is removed. */
export function focusIsLost(): boolean {
  const at = document.activeElement;
  return !at || at === document.body || at === document.documentElement || !at.isConnected;
}

/**
 * After the occurrence `itemId`@`date` that had focus was replaced by another (a series occurrence detached into a copy
 * with a new id), put focus on the replacement's box, but only if focus is still lost: the user may have moved it on
 * meanwhile. Call it once the reloaded calendar has landed, since the new box does not exist before. Returns whether it
 * took focus.
 */
export function focusReplacement(itemId: string, date: DateString): boolean {
  return focusIsLost() && focusOccurrence(itemId, date);
}

/**
 * Move focus to the checkbox of the sidebar row of todo `id` (marked
 * `data-todo-id`). Without such a row (a done todo beyond the recent ones),
 * focus goes to the sidebar's fallback element instead. Returns whether
 * something took focus.
 */
export function focusTodo(id: string): boolean {
  for (const row of document.querySelectorAll<HTMLElement>("[data-todo-id]")) {
    if (row.dataset.todoId !== id) continue;
    const box = row.querySelector<HTMLElement>("input[type=checkbox]");
    box?.focus();
    if (box && document.activeElement === box) return true;
  }
  const fallback = document.querySelector<HTMLElement>("aside [data-focus-fallback]");
  fallback?.focus();
  return fallback !== null && document.activeElement === fallback;
}

/** The checkbox of a todo row's own line (the first in document order, before any child's), or `null`. */
export function ownCheckbox(row: Element | null | undefined): HTMLElement | null {
  return row?.querySelector<HTMLElement>(":scope > .todo-main input[type=checkbox]") ?? null;
}

/**
 * Move focus to the checkbox of the row of todo `id` in the detail panel's
 * "Todos for this block" (the sidebar has a row for the same todo, which this
 * does not touch). Returns whether something took focus.
 */
export function focusPanelTodo(id: string): boolean {
  for (const row of document.querySelectorAll<HTMLElement>('aside[aria-label="Item details"] [data-todo-id]')) {
    if (row.dataset.todoId !== id) continue;
    const box = ownCheckbox(row);
    box?.focus();
    if (box && document.activeElement === box) return true;
  }
  return false;
}

/** Move focus to the calendar region (`<main>`), the place to land when the focused item is gone. */
export function focusCalendar(): void {
  document.querySelector<HTMLElement>("main")?.focus();
}

/**
 * Where focus can go when `row` (a list item) is removed, best first: the
 * checkbox of the next row, of the previous one, the heading (`h2` or `h3`)
 * of the row's own `<section>`, the headings of the `section.sb-section`s of
 * the enclosing `<aside>` after it, and the element marked
 * `data-focus-fallback`, which the aside always has.
 */
function focusCandidates(row: HTMLElement): HTMLElement[] {
  const checkbox = (el: Element | null) => el?.querySelector<HTMLElement>("input[type=checkbox]") ?? null;
  const heading = (el: Element | null | undefined) => el?.querySelector<HTMLElement>("h2, h3") ?? null;
  const own = row.closest("section");
  const root = row.closest("aside");
  const sections = root ? Array.from(root.querySelectorAll("section.sb-section")) : [];
  const after = own ? sections.slice(sections.indexOf(own) + 1) : [];
  const candidates = [
    checkbox(row.nextElementSibling),
    checkbox(row.previousElementSibling),
    heading(own),
    ...after.map(heading),
    root?.querySelector<HTMLElement>("[data-focus-fallback]") ?? null,
  ];
  return candidates.filter((el): el is HTMLElement => el !== null);
}

/**
 * Keep focus from falling back to the page when `row` is removed while it
 * holds focus: call it from the row's cleanup, which runs before the element
 * is taken out, so its neighbours can still be found. Once the update has
 * finished (a microtask later, since the row's section or neighbours may go
 * away in the same update) focus moves to the first of the
 * {@link focusCandidates} that is still in the page, but only if focus was
 * really lost by then. Does nothing if `row` does not hold focus.
 */
export function rescueFocusFromRemoval(row: HTMLElement | undefined): void {
  if (!row?.isConnected || !row.contains(document.activeElement)) return;
  const candidates = focusCandidates(row);
  queueMicrotask(() => {
    const lost = !document.activeElement || document.activeElement === document.body;
    if (lost) candidates.find((el) => el.isConnected)?.focus();
  });
}

const TABBABLE = 'input:not([disabled]), button:not([disabled]), select:not([disabled]), textarea:not([disabled]), a[href], [tabindex]:not([tabindex="-1"])';

/**
 * Keep Tab inside `container`: from its last control Tab goes to the first,
 * from its first Shift+Tab to the last, and if focus is outside it (or the
 * container has a single control) Tab lands on the container's first / last.
 * Call it from the container's keydown handler for Tab presses; it prevents
 * the default only when it moves focus itself.
 */
export function trapTab(event: KeyboardEvent, container: HTMLElement): void {
  const controls = Array.from(container.querySelectorAll<HTMLElement>(TABBABLE));
  const first = controls[0];
  const last = controls[controls.length - 1];
  if (!first || !last) {
    event.preventDefault();
    return;
  }
  const at = document.activeElement;
  const inside = at instanceof HTMLElement && container.contains(at);
  if (event.shiftKey && (!inside || at === first)) {
    event.preventDefault();
    last.focus();
  } else if (!event.shiftKey && (!inside || at === last)) {
    event.preventDefault();
    first.focus();
  }
}
