import { screen, waitFor } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { makeItem, makeOccurrence } from "./test/fixtures";
import { renderApp } from "./test/renderApp";
import { itemHit, page, todoHit } from "./test/searchHits";
import { createTodoApi } from "./test/todoApi";
import { makeTodo } from "./test/todoFixtures";
import { mockNarrow, restoreMatchMedia } from "./test/narrow";
import { HITS, box, options, palette, pressSearch, searchFor, setupSearchApp } from "./test/searchApp";

const heading = () => screen.getByRole("heading", { level: 1 }).textContent;
const detailPanel = () => screen.findByRole("complementary", { name: "Item details" });
const scopeRadio = (name: string) => screen.getByRole("radio", { name });

beforeEach(() => {
  Element.prototype.scrollIntoView = vi.fn();
});
afterEach(() => {
  restoreMatchMedia();
  Reflect.deleteProperty(Element.prototype, "scrollIntoView");
});

/** Search, move to the hit at `index` with the arrows and press Enter. */
async function pickWithKeys(index: number) {
  await searchFor("x");
  for (let i = 0; i < index; i++) await userEvent.keyboard("{ArrowDown}");
  await userEvent.keyboard("{Enter}");
}

describe("picking an item", () => {
  it("closes the palette, opens the panel and shows the item's week", async () => {
    setupSearchApp(async () => page([itemHit("later", { title: "Review", date: "2026-10-22" })]));
    expect(heading()).toBe("Oct 12 – 18, 2026");
    await searchFor("rev");
    await userEvent.keyboard("{Enter}");
    expect(palette()).toBeNull();
    await detailPanel();
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Title" })).toHaveValue("Review"));
    expect(heading()).toBe("Oct 19 – 25, 2026");
    await waitFor(() => expect((screen.getByRole("complementary", { name: "Item details" })).contains(document.activeElement)).toBe(true));
  });

  it("picks the hit for the text typed so far when Enter comes before the debounce", async () => {
    const search = vi.fn(async (q: string) => page([itemHit("dw", { title: `Deep work ${q}` })]));
    setupSearchApp(search);
    await pressSearch();
    await userEvent.type(box(), "dee{Enter}");
    expect(search).toHaveBeenCalledExactlyOnceWith("dee");
    expect(palette()).toBeNull();
    await detailPanel();
  });

  it("scrolls the grid to the occurrence, 80px above its start", async () => {
    const scrollSet = vi.fn();
    vi.spyOn(HTMLElement.prototype, "scrollTop", "set").mockImplementation(scrollSet);
    try {
      setupSearchApp(async () => page([itemHit("later", { title: "Review", date: "2026-10-22", start_min: 600 })]));
      await searchFor("rev");
      await userEvent.keyboard("{Enter}");
      await detailPanel();
      expect(scrollSet).toHaveBeenLastCalledWith(280); // 10am: 360px below midnight, minus 80
    } finally {
      vi.restoreAllMocks();
    }
  });

  it("scrolls the grid that the month view gave way to", async () => {
    const scrollSet = vi.fn();
    vi.spyOn(HTMLElement.prototype, "scrollTop", "set").mockImplementation(scrollSet);
    try {
      setupSearchApp(async () => page([itemHit("dw", { start_min: 600 })]));
      await userEvent.click(screen.getByRole("radio", { name: "Month" }));
      await searchFor("dee");
      await userEvent.keyboard("{Enter}");
      await detailPanel();
      expect(scrollSet).toHaveBeenLastCalledWith(280);
    } finally {
      vi.restoreAllMocks();
    }
  });

  it("scrolls to the block that a click on a scheduled todo opens", async () => {
    const scrollSet = vi.fn();
    vi.spyOn(HTMLElement.prototype, "scrollTop", "set").mockImplementation(scrollSet);
    try {
      setupSearchApp();
      await userEvent.click(await screen.findByRole("button", { name: /^Open Essay draft, Wed/ }));
      await detailPanel();
      expect(scrollSet).toHaveBeenLastCalledWith(424); // 2pm: 504px below midnight, minus 80
    } finally {
      vi.restoreAllMocks();
    }
  });

  it("is picked by a click as well", async () => {
    setupSearchApp();
    await searchFor("dee");
    await userEvent.click(options()[0] as HTMLElement);
    expect(palette()).toBeNull();
    await detailPanel();
  });

  it("leaves the month view for the week", async () => {
    setupSearchApp();
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    await pickWithKeys(0);
    await detailPanel();
    expect(screen.getByRole("radio", { name: "Week" })).toBeChecked();
    expect(heading()).toBe("Oct 12 – 18, 2026");
  });

  it("leaves the month view for the day in a narrow window", async () => {
    mockNarrow();
    setupSearchApp();
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    await pickWithKeys(0);
    await detailPanel();
    expect(screen.getByRole("radio", { name: "Day" })).toBeChecked();
    expect(heading()).toBe("Tue, Oct 13, 2026");
  });

  it("keeps the day view", async () => {
    setupSearchApp();
    await userEvent.click(screen.getByRole("radio", { name: "Day" }));
    await pickWithKeys(0);
    await detailPanel();
    expect(screen.getByRole("radio", { name: "Day" })).toBeChecked();
    expect(heading()).toBe("Tue, Oct 13, 2026");
  });

  it("resets the scope of the occurrence it opens", async () => {
    const gym = makeItem("gym", { title: "Gym", date: "2026-10-06", recur: "weekly" });
    const { api } = createTodoApi({
      items: [gym],
      occurrences: [makeOccurrence("gym", "2026-10-13", [540, 600], { title: "Gym", recurring: true })],
      overrides: { search: async () => page([itemHit("gym", { kind: { type: "series", rule: "weekly", upcoming: true } })]) },
    });
    renderApp({ api });
    await searchFor("gym");
    await userEvent.keyboard("{Enter}");
    await detailPanel();
    await waitFor(() => expect(scopeRadio("All days")).toBeInTheDocument());
    await userEvent.click(scopeRadio("All days"));
    expect(scopeRadio("All days")).toBeChecked();
    await pressSearch();
    await screen.findAllByRole("option");
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(scopeRadio("This day")).toBeChecked());
  });
});

describe("picking a todo", () => {
  it("opens the block it is linked to", async () => {
    setupSearchApp(async () => page([HITS[2] ?? itemHit("none")]));
    await searchFor("intro");
    await userEvent.keyboard("{Enter}");
    await detailPanel();
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Title" })).toHaveValue("Essay draft"));
  });

  it("focuses the todo's row in the sidebar when it is in the inbox", async () => {
    setupSearchApp(async () => page([HITS[3] ?? itemHit("none")]));
    await searchFor("physio");
    await screen.findByRole("checkbox", { name: "Book physio" });
    await userEvent.keyboard("{Enter}");
    expect(palette()).toBeNull();
    expect(screen.getByRole("checkbox", { name: "Book physio" })).toHaveFocus();
    expect(screen.queryByRole("complementary", { name: "Item details" })).toBeNull();
  });

  it("falls back to the Inbox heading when the todo has no row", async () => {
    setupSearchApp(async () => page([todoHit("gone", { todo: makeTodo("gone", { text: "Gone", done: true }) })]));
    await searchFor("gone");
    await userEvent.keyboard("{Enter}");
    expect(screen.getByRole("heading", { name: "Inbox" })).toHaveFocus();
  });

  it("opens the todo drawer in a narrow window", async () => {
    mockNarrow();
    setupSearchApp(async () => page([HITS[3] ?? itemHit("none")]));
    await searchFor("physio");
    await userEvent.keyboard("{Enter}");
    expect(screen.getByRole("complementary", { name: "Sidebar" })).toHaveClass("open");
    // The drawer takes focus first (next frame); then the todo does.
    await waitFor(() => expect(screen.getByRole("checkbox", { name: "Book physio" })).toHaveFocus());
  });
});

describe("the palette field", () => {
  it("does not pick on Enter while composing text", async () => {
    setupSearchApp();
    await searchFor("dee");
    box().dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, isComposing: true }));
    expect(palette()).toBeInTheDocument();
  });
});
