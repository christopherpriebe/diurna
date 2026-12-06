import { screen, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ApiError } from "./lib/api";
import { SEARCH_DEBOUNCE_MS } from "./state/search";
import { tick } from "./test/async";
import { mockNarrow, restoreMatchMedia } from "./test/narrow";
import { HITS, box, options, palette, pressSearch, searchFor, setupSearchApp } from "./test/searchApp";
import { itemHit, page, todoHit } from "./test/searchHits";

const searchButton = () => screen.getByRole("button", { name: "Search" });

beforeEach(() => {
  // jsdom has no layout, hence no scrollIntoView.
  Element.prototype.scrollIntoView = vi.fn();
});
afterEach(() => {
  restoreMatchMedia();
  Reflect.deleteProperty(Element.prototype, "scrollIntoView");
});

describe("opening the palette", () => {
  it("opens with Ctrl+K, focusing the field and showing the prompt", async () => {
    setupSearchApp();
    expect(palette()).toBeNull();
    await pressSearch();
    expect(palette()).toBeInTheDocument();
    expect(box()).toHaveFocus();
    expect(screen.getByRole("status")).toHaveTextContent("Search titles, notes and todos.");
  });

  it("opens with f and with the toolbar button", async () => {
    setupSearchApp();
    await userEvent.keyboard("f");
    expect(palette()).toBeInTheDocument();
    expect(box().value).toBe(""); // f was not typed into the field
    await userEvent.keyboard("{Escape}");
    await userEvent.click(searchButton());
    expect(palette()).toBeInTheDocument();
  });

  it("selects the text of the last search, so typing replaces it", async () => {
    setupSearchApp();
    await searchFor("deep");
    await userEvent.keyboard("{Escape}");
    await pressSearch();
    expect(box().value).toBe("deep");
    expect(box().selectionStart).toBe(0);
    expect(box().selectionEnd).toBe(4);
  });

  it("closes the todo drawer", async () => {
    mockNarrow();
    setupSearchApp();
    await userEvent.click(await screen.findByRole("button", { name: /^Todos/ }));
    expect(screen.getByRole("complementary", { name: "Sidebar" })).toHaveClass("open");
    await pressSearch(); // the drawer is modal: the toolbar behind it is out of reach, the shortcut is not
    expect(palette()).toBeInTheDocument();
    expect(screen.getByRole("complementary", { name: "Sidebar" })).not.toHaveClass("open");
  });
});

describe("searching", () => {
  it("asks for the trimmed text once, after the debounce", async () => {
    const search = vi.fn(async () => page(HITS));
    setupSearchApp(search);
    await pressSearch();
    await userEvent.type(box(), " dee");
    await screen.findAllByRole("option");
    expect(search).toHaveBeenCalledExactlyOnceWith("dee");
  });

  it("shows no search for an empty query and the prompt again once it is cleared", async () => {
    const search = vi.fn(async () => page(HITS));
    setupSearchApp(search);
    await searchFor("dee");
    await userEvent.clear(box());
    expect(screen.queryAllByRole("option")).toHaveLength(0);
    expect(screen.getByRole("status")).toHaveTextContent("Search titles, notes and todos.");
    await tick(SEARCH_DEBOUNCE_MS * 2);
    expect(search).toHaveBeenCalledTimes(1);
  });

  it("says nothing matches, quoting the query", async () => {
    setupSearchApp(async () => page([]));
    await pressSearch();
    await userEvent.type(box(), "zzz");
    expect(await screen.findByText("Nothing matches “zzz”.")).toBeInTheDocument();
    expect(screen.queryAllByRole("option")).toHaveLength(0);
  });

  it("shows a failed search", async () => {
    setupSearchApp(async () => {
      throw new ApiError("internal", "database is locked");
    });
    await pressSearch();
    await userEvent.type(box(), "abc");
    expect(await within(palette() as HTMLElement).findByRole("alert")).toHaveTextContent("database is locked");
  });

  it("writes the hits like the prototype", async () => {
    setupSearchApp();
    await searchFor("dee");
    const [deep, gym, intro, physio] = options();
    expect(deep).toHaveAccessibleName("Deep work, Tue, Oct 13, 2026, 9–11am");
    expect(within(deep as HTMLElement).getByText("Deep").tagName).toBe("MARK");
    expect(gym).toHaveAccessibleName("Gym, Weekly, next Tue, Oct 20, 9–10am, …bring towel");
    expect(within(gym as HTMLElement).getByText("towel").tagName).toBe("MARK");
    expect(intro).toHaveAccessibleName("Essay: intro pass, Todo, in Essay draft, Wed 2pm");
    expect(physio).toHaveAccessibleName("Book physio, Todo, in inbox");
    expect(within(physio as HTMLElement).getByText("Book").tagName).toBe("MARK");
  });

  it("highlights after an emoji by scalar offsets", async () => {
    setupSearchApp(async () => page([
      { ...(HITS[0] as object), type: "item", title: "🏃 run club", title_match: { start: 2, end: 5 } } as (typeof HITS)[number],
    ]));
    await searchFor("run");
    expect(within(options()[0] as HTMLElement).getByText("run").tagName).toBe("MARK");
  });
});

describe("combobox semantics", () => {
  it("wires the field, the listbox and the options", async () => {
    setupSearchApp();
    await pressSearch();
    const field = box();
    const list = screen.getByRole("listbox", { hidden: true });
    expect(field).toHaveAttribute("aria-controls", list.id);
    expect(field).toHaveAttribute("aria-expanded", "false");
    expect(field).not.toHaveAttribute("aria-activedescendant");
    await userEvent.type(field, "dee");
    const found = await screen.findAllByRole("option");
    expect(field).toHaveAttribute("aria-expanded", "true");
    expect(field).toHaveAttribute("aria-activedescendant", found[0]?.id);
    expect(found[0]).toHaveAttribute("aria-selected", "true");
    expect(found[1]).toHaveAttribute("aria-selected", "false");
    expect(within(screen.getByRole("listbox")).getAllByRole("option")).toHaveLength(4);
  });

  it("draws a solid glyph and says so in the name for a hit with an actual, an outline for one without", async () => {
    setupSearchApp(async () => page([
      itemHit("dw", { title: "Deep work", has_actual: true }),
      itemHit("gym", { title: "Gym" }),
      todoHit("physio"),
    ]));
    await searchFor("dee");
    const [logged, planned, todo] = options();
    const glyph = (o: HTMLElement | undefined) => o?.querySelector(".palette-glyph");
    expect(glyph(logged)).toHaveClass("palette-glyph-actual");
    expect(logged).toHaveAccessibleName("Deep work, Tue, Oct 13, 2026, 9–10am, actual logged");
    expect(glyph(planned)).not.toHaveClass("palette-glyph-actual");
    expect(planned).toHaveAccessibleName("Gym, Tue, Oct 13, 2026, 9–10am");
    expect(glyph(todo)).not.toHaveClass("palette-glyph-actual");
  });

  it("groups the hits under Items and Todos, with options only inside the groups", async () => {
    setupSearchApp();
    await searchFor("dee");
    const list = screen.getByRole("listbox");
    const groups = within(list).getAllByRole("group");
    expect(groups.map((g) => g.getAttribute("aria-labelledby"))).toSatisfy((ids: (string | null)[]) =>
      ids.every((id) => id !== null && document.getElementById(id) !== null),
    );
    expect(groups).toHaveLength(2);
    expect(groups[0]).toHaveAccessibleName("Items");
    expect(groups[1]).toHaveAccessibleName("Todos");
    expect(within(groups[0] as HTMLElement).getAllByRole("option")).toHaveLength(2);
    expect(within(groups[1] as HTMLElement).getAllByRole("option")).toHaveLength(2);
    expect(list.querySelectorAll("[role=presentation]")).toHaveLength(0);
    // The active index runs across the groups.
    await userEvent.keyboard("{ArrowDown}{ArrowDown}");
    expect(options()[2]).toHaveAttribute("aria-selected", "true");
  });

  it("is a modal dialog", async () => {
    setupSearchApp();
    await pressSearch();
    expect(palette()).toHaveAttribute("aria-modal", "true");
  });
});

describe("a capped answer (D128)", () => {
  /** The "N more" line, whatever N is. */
  const moreLine = () => screen.queryByText(/ more — keep typing$/);

  it("says how many hits were left out, after the last hit", async () => {
    setupSearchApp(async () => page(HITS, HITS.length + 246));
    await searchFor("dee");
    const line = screen.getByText("246 more — keep typing");
    const last = options()[HITS.length - 1] as HTMLElement;
    expect(last.compareDocumentPosition(line) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(line.closest("[role=listbox]")).not.toBeNull();
  });

  it("is text, not an option: the options are the hits, and it is hidden from assistive tech", async () => {
    setupSearchApp(async () => page(HITS, 500));
    await searchFor("dee");
    expect(options()).toHaveLength(HITS.length);
    const line = screen.getByText("496 more — keep typing");
    expect(line).toHaveAttribute("aria-hidden", "true");
    expect(line).not.toHaveAttribute("role");
    expect(line.closest("[role=option]")).toBeNull();
    expect(screen.queryByRole("option", { name: /keep typing/ })).toBeNull();
  });

  it("keeps the accessibility tree of the listbox valid: only groups and options own roles in it, and a group holds only its label and options", async () => {
    setupSearchApp(async () => page(HITS, 500));
    await searchFor("dee");
    const list = screen.getByRole("listbox", { name: "Results" });
    expect(list.querySelectorAll("[role]:not([role=group]):not([role=option])")).toHaveLength(0);
    expect(list.querySelectorAll("[aria-live]")).toHaveLength(0);
    for (const group of list.querySelectorAll("[role=group]")) {
      const strays = [...group.children].filter(
        (child) => child.getAttribute("role") !== "option" && !child.classList.contains("palette-label") && child.getAttribute("aria-hidden") !== "true",
      );
      expect(strays).toHaveLength(0);
    }
  });

  it("announces how many were left out from a live region outside the listbox, once per answer", async () => {
    setupSearchApp(async () => page(HITS, 500));
    await searchFor("dee");
    const status = screen.getByText("496 more results. Keep typing to narrow them.");
    expect(status).toHaveAttribute("aria-live", "polite"); // a region that stays, so a change of its text is announced
    expect(status).toHaveAttribute("aria-atomic", "true");
    expect(status.closest("[role=listbox]")).toBeNull();
    expect(status.closest("[role=dialog]")).not.toBeNull();
    expect(screen.getAllByText(/more results/)).toHaveLength(1);
    await userEvent.clear(box());
    expect(screen.queryByText(/more results/)).toBeNull();
  });

  it("is absent when no hit was left out", async () => {
    setupSearchApp();
    await searchFor("dee");
    expect(moreLine()).toBeNull();
  });

  it("is gone when the query is cleared", async () => {
    setupSearchApp(async () => page(HITS, 500));
    await searchFor("dee");
    expect(moreLine()).not.toBeNull();
    await userEvent.clear(box());
    expect(moreLine()).toBeNull();
  });

  it("does not change the arrows or Enter: the last hit is the last stop, and Enter opens the active hit", async () => {
    setupSearchApp(async () => page(HITS, 500));
    await searchFor("dee");
    await userEvent.keyboard("{ArrowDown}{ArrowDown}{ArrowDown}{ArrowDown}{ArrowDown}{ArrowDown}");
    expect(options()[HITS.length - 1]).toHaveAttribute("aria-selected", "true");
    expect(options().filter((o) => o.getAttribute("aria-selected") === "true")).toHaveLength(1);
    expect(box()).toHaveAttribute("aria-activedescendant", options()[HITS.length - 1]?.id);
    await userEvent.keyboard("{ArrowUp}{ArrowUp}{ArrowUp}{ArrowUp}{ArrowUp}{ArrowUp}");
    expect(options()[0]).toHaveAttribute("aria-selected", "true");
    await userEvent.keyboard("{Enter}");
    expect(palette()).toBeNull();
    expect(await screen.findByRole("complementary", { name: "Item details" })).toBeInTheDocument();
  });
});

describe("keyboard", () => {
  it("moves the active hit with the arrows, stopping at the ends, and scrolls it into view", async () => {
    setupSearchApp();
    await searchFor("dee");
    const scroll = Element.prototype.scrollIntoView as ReturnType<typeof vi.fn>;
    scroll.mockClear();
    await userEvent.keyboard("{ArrowDown}");
    expect(box()).toHaveAttribute("aria-activedescendant", options()[1]?.id);
    expect(options()[1]).toHaveAttribute("aria-selected", "true");
    expect(options()[0]).toHaveAttribute("aria-selected", "false");
    expect(scroll).toHaveBeenCalledWith({ block: "nearest" });
    await userEvent.keyboard("{ArrowDown}{ArrowDown}{ArrowDown}{ArrowDown}");
    expect(options()[3]).toHaveAttribute("aria-selected", "true");
    await userEvent.keyboard("{ArrowUp}{ArrowUp}{ArrowUp}{ArrowUp}{ArrowUp}");
    expect(options()[0]).toHaveAttribute("aria-selected", "true");
    expect(box()).toHaveFocus();
  });

  it("keeps Tab inside the palette", async () => {
    setupSearchApp();
    await searchFor("dee");
    await userEvent.tab();
    expect(box()).toHaveFocus();
    await userEvent.tab({ shift: true });
    expect(box()).toHaveFocus();
  });
});

describe("closing", () => {
  it("closes on Escape and returns focus to the Search button", async () => {
    setupSearchApp();
    await userEvent.click(searchButton());
    await userEvent.keyboard("{Escape}");
    expect(palette()).toBeNull();
    expect(searchButton()).toHaveFocus();
  });

  it("returns focus to the command line it was opened from", async () => {
    setupSearchApp();
    const line = screen.getByRole("combobox", { name: "Quick add" });
    await userEvent.click(line);
    await pressSearch();
    expect(box()).toHaveFocus();
    await userEvent.keyboard("{Escape}");
    expect(line).toHaveFocus();
  });

  it("does not also close the panel", async () => {
    setupSearchApp();
    await userEvent.click(await screen.findByRole("button", { name: /^Deep work, Tue/ }));
    await screen.findByRole("complementary", { name: "Item details" });
    await pressSearch();
    await userEvent.keyboard("{Escape}");
    expect(palette()).toBeNull();
    expect(screen.getByRole("complementary", { name: "Item details" })).toBeInTheDocument();
  });

  it("closes when the overlay is clicked, but not the card", async () => {
    const { container } = setupSearchApp();
    await searchFor("dee");
    await userEvent.click(box());
    await userEvent.click(options()[0] as HTMLElement); // a click on a hit picks it, which also closes
    expect(palette()).toBeNull();
    await pressSearch();
    await userEvent.click(box());
    expect(palette()).toBeInTheDocument();
    const overlay = container.ownerDocument.querySelector(".palette-overlay");
    expect(overlay).not.toBeNull();
    if (overlay) await userEvent.click(overlay);
    expect(palette()).toBeNull();
  });
});
