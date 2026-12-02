/**
 * Shared setup of the todo tests that drive the whole app (`App.todos`,
 * `App.blockTodos`, `App.drawer`): a week of task blocks with todos linked to
 * them, a todo api that remembers its writes, and finders for the sidebar.
 */
import { screen, within } from "@solidjs/testing-library";
import type { Api, Item, Todo } from "../lib/api";
import { makeItem, makeOccurrence } from "./fixtures";
import { renderApp } from "./renderApp";
import { createTodoApi, makeTodo } from "./todoApi";

/** Tuesday 13 Oct, 9am to 11am: a task block in the shown week, before "today" (Wed 14). */
const DEEP: Item = makeItem("dw", { type_id: "core/block", title: "Deep work", dur_min: 120 });
/** Wednesday 14 Oct 2pm, today. */
const ESSAY: Item = makeItem("essay", { type_id: "core/block", title: "Essay draft", date: "2026-10-14", start_min: 840, dur_min: 120 });
/** Friday 16 Oct 9am. */
const FRIDAY: Item = makeItem("fri", { type_id: "core/block", title: "Deep work", date: "2026-10-16", dur_min: 120 });
/** Thursday 22 Oct 9am, in the next week. */
const LATER: Item = makeItem("later", { type_id: "core/block", title: "Review", date: "2026-10-22" });
/** A plain event on Thursday 15 Oct. */
const LUNCH: Item = makeItem("lunch", { title: "Lunch", date: "2026-10-15", start_min: 720 });

export const ITEMS = [DEEP, ESSAY, FRIDAY, LATER, LUNCH];
export const OCCURRENCES = ITEMS.map((i) =>
  makeOccurrence(i.id, i.date, [i.start_min, i.start_min + i.dur_min], { title: i.title, type_id: i.type_id }),
);

export const TODOS: Todo[] = [
  makeTodo("outline", { text: "Outline section 3", link: { item_id: "dw", date: "2026-10-13" } }),
  makeTodo("reply", { text: "Reply to review comments" }),
  makeTodo("physio", { text: "Book physio" }),
  makeTodo("intro", { text: "Essay: intro pass", link: { item_id: "essay", date: "2026-10-14" } }),
  makeTodo("expense", { text: "Expense report", link: { item_id: "fri", date: "2026-10-16" } }),
  makeTodo("slides", { text: "Slides", link: { item_id: "later", date: "2026-10-22" } }),
  makeTodo("old", { text: "Old chore", done: true }),
];

/** Render the app on a todo api holding `todos`; `overrides` replace api commands. Returns the api's window and the render result. */
export function setupTodoApp(todos: Todo[] = TODOS, overrides: Partial<Api> = {}) {
  const fake = createTodoApi({ todos, items: ITEMS, occurrences: OCCURRENCES, overrides });
  return { ...fake, ...renderApp({ api: fake.api }) };
}

/** The sidebar landmark. */
export const sidebar = () => screen.getByRole("complementary", { name: "Sidebar" });
/** A section of the sidebar by its heading. */
export const section = (name: string) => within(sidebar()).getByRole("region", { name });
