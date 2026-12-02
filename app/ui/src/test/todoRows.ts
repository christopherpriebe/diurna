/**
 * Queries for todo rows. A row is an `li.todo` named by its checkbox (a list
 * item has no name of its own), and its level is the number of rows it hangs
 * under, plus one.
 */
import { screen, within } from "@solidjs/testing-library";

/** Something rows can be looked up in: the whole `screen`, or `within(element)`. */
type Scope = ReturnType<typeof within>;

/** The row of the todo called `name`. */
export function todoItem(name: string, scope: Scope = screen): HTMLElement {
  return rowOf(scope.getByRole("checkbox", { name }));
}

/** The row of the todo called `name`, once it is there. */
export async function findTodoItem(name: string, scope: Scope = screen): Promise<HTMLElement> {
  return rowOf(await scope.findByRole("checkbox", { name }));
}

/** Whether the todo called `name` is drawn. */
export function hasTodoItem(name: string, scope: Scope = screen): boolean {
  return scope.queryByRole("checkbox", { name }) !== null;
}

/** The level of a row: 1 for a root. */
export function todoLevel(item: Element): number {
  let level = 1;
  for (let up = item.parentElement?.closest("li.todo"); up; up = up.parentElement?.closest("li.todo")) level++;
  return level;
}

/** The twisty button of the row `item` itself (not of its children). */
export function twistyOf(item: HTMLElement): HTMLButtonElement {
  const button = item.querySelector<HTMLButtonElement>(":scope > .todo-main > button.todo-twisty");
  if (!button) throw new Error("the row has no twisty");
  return button;
}

function rowOf(box: HTMLElement): HTMLElement {
  const row = box.closest<HTMLElement>("li.todo");
  if (!row) throw new Error("the checkbox is not in a todo row");
  return row;
}
