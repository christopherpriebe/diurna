/**
 * Shared setup of the search tests that drive the whole app: the todo app
 * (a week of blocks with todos) with a scripted `search`, and finders for the
 * palette.
 */
import { screen } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import type { Api, SearchHit } from "../lib/api";
import { makeTodo } from "./todoFixtures";
import { itemHit, page, todoHit } from "./searchHits";
import { TODOS, setupTodoApp } from "./todoApp";

/** The hits the scripted search returns for any query: a one-off, a series, a block todo and an inbox todo. */
export const HITS: SearchHit[] = [
  itemHit("dw", { title: "Deep work", dur_min: 120, title_match: { start: 0, end: 4 } }),
  itemHit("gym", {
    title: "Gym",
    kind: { type: "series", rule: "weekly", upcoming: true },
    date: "2026-10-20",
    note: { text: "…bring towel", highlight: { start: 7, end: 12 } },
  }),
  todoHit("intro", {
    todo: makeTodo("intro", { text: "Essay: intro pass", link: { item_id: "essay", date: "2026-10-14" } }),
    block_title: "Essay draft",
    block_start_min: 840,
  }),
  todoHit("physio", { text_match: { start: 0, end: 4 }, todo: makeTodo("physio", { text: "Book physio" }) }),
];

/** Render the app on the todo api with `search` answering the palette (every query gives {@link HITS} by default). */
export function setupSearchApp(
  search: Api["search"] = async () => page(HITS),
  overrides: Partial<Api> = {},
) {
  return setupTodoApp(TODOS, { search, ...overrides });
}

/** The palette dialog, or `null` when it is closed. */
export const palette = () => screen.queryByRole("dialog", { name: "Search" });
/** The palette's query field. */
export const box = () => screen.getByRole("combobox", { name: "Search" }) as HTMLInputElement;
/** The options of the open palette. */
export const options = () => screen.getAllByRole("option");

/** Press ⌘K (as Ctrl+K, which the app treats the same). */
export const pressSearch = () => userEvent.keyboard("{Control>}k{/Control}");

/** Open the palette, type `text` and wait for the hits to show. */
export async function searchFor(text: string) {
  await pressSearch();
  await userEvent.type(box(), text);
  await screen.findAllByRole("option");
}
