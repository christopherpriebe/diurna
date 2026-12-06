import { fireEvent, screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SearchPage } from "./lib/api";
import { SHORTCUTS_KEY } from "./state/shortcutPrefs";
import { deferred, tick } from "./test/async";
import { itemHit, page } from "./test/searchHits";
import { box, options, palette, pressSearch, setupSearchApp } from "./test/searchApp";

const heading = () => screen.getByRole("heading", { level: 1 }).textContent;
const nav = () => screen.getByRole("navigation", { name: "Settings sections" });

beforeEach(() => {
  Element.prototype.scrollIntoView = vi.fn(); // jsdom has no layout
});
afterEach(() => {
  Reflect.deleteProperty(Element.prototype, "scrollIntoView");
  localStorage.removeItem(SHORTCUTS_KEY);
});

/** Open the palette and type `text` (the clock is Wed 14 Oct 2026). */
async function typeQuery(text: string) {
  await pressSearch();
  await userEvent.clear(box());
  await userEvent.type(box(), text);
}

describe("places in the palette (D115)", () => {
  it("lists Plugins settings under a Go to heading with the ⌘ and , key caps", async () => {
    setupSearchApp(async () => page([]));
    await typeQuery("plug");
    const row = await screen.findByRole("option", { name: "Plugins settings" });
    expect(options()).toHaveLength(1);
    const group = row.closest('[role="group"]') as HTMLElement;
    expect(group).toHaveAccessibleName("Go to");
    expect(within(row).getAllByText(/^[⌘,]$/).map((k) => k.textContent)).toEqual(["⌘", ","]);
    expect(row.querySelector(".palette-title mark")).toHaveTextContent("Plug");
  });

  it("opens Settings on that section on Enter, and closes the palette", async () => {
    setupSearchApp(async () => page([]));
    await typeQuery("plug");
    await screen.findByRole("option", { name: "Plugins settings" });
    await userEvent.keyboard("{Enter}");
    expect(palette()).toBeNull();
    expect(await screen.findByRole("heading", { level: 2, name: "Plugins" })).toBeInTheDocument();
    expect(within(nav()).getByRole("button", { name: /^Plugins/ })).toHaveAttribute("aria-current", "page");
  });

  it("opens another section when that is the one chosen", async () => {
    setupSearchApp(async () => page([]));
    await typeQuery("backup");
    await userEvent.click(await screen.findByRole("option", { name: "Data and backup settings" }));
    expect(await screen.findByRole("heading", { level: 2, name: "Data and backup" })).toBeInTheDocument();
    expect(within(nav()).getByRole("button", { name: /^Data and backup/ })).toHaveAttribute("aria-current", "page");
  });

  it("switches the view on Enter for 'week' and says so", async () => {
    setupSearchApp(async () => page([]));
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    await typeQuery("week");
    const row = await screen.findByRole("option", { name: "Week view" });
    expect(within(row).getByText("W")).toBeInTheDocument();
    await userEvent.keyboard("{Enter}");
    expect(palette()).toBeNull();
    expect(screen.getByRole("radio", { name: "Week" })).toBeChecked();
    expect(await screen.findByText("Week view", { selector: ".toast *" })).toBeInTheDocument();
  });

  it("goes to today on Enter for 'today'; the Date row, which is first for a date, comes before it", async () => {
    setupSearchApp(async () => page([]));
    await userEvent.click(screen.getByRole("button", { name: /Next/ }));
    expect(heading()).toBe("Oct 19 – 25, 2026");
    await typeQuery("today");
    await screen.findByRole("option", { name: "Today" });
    const all = options();
    expect(all[0]).toHaveAccessibleName("Go to Wed, Oct 14, 2026"); // "today" is a date too (D88)
    expect(all[all.length - 1]).toHaveAccessibleName("Today");
    await userEvent.keyboard("{ArrowDown}{Enter}");
    expect(palette()).toBeNull();
    expect(heading()).toBe("Oct 12 – 18, 2026");
  });

  it("keeps the Date row first for 'fri' and offers no place", async () => {
    setupSearchApp(async () => page([]));
    await typeQuery("fri");
    await screen.findByRole("option", { name: "Go to Fri, Oct 16, 2026" });
    expect(options()).toHaveLength(1);
    expect(options()[0]).toHaveAttribute("aria-selected", "true");
  });

  it("lists places after the hits, and the first hit is still what Enter opens", async () => {
    setupSearchApp(async () => page([itemHit("dw", { title: "Plugins talk", title_match: { start: 0, end: 4 } })]));
    await typeQuery("plug");
    await screen.findByRole("option", { name: /Plugins talk/ });
    const names = options().map((o) => o.getAttribute("aria-label"));
    expect(names[0]).toMatch(/^Plugins talk/);
    expect(names[1]).toBe("Plugins settings");
    await userEvent.keyboard("{Enter}");
    expect(await screen.findByRole("complementary", { name: "Item details" })).toBeInTheDocument();
  });

  it("shows no places for an empty query", async () => {
    setupSearchApp(async () => page([]));
    await pressSearch();
    expect(screen.queryByRole("option")).toBeNull();
  });

  it("shows no single-key caps when the single keys are off (D109)", async () => {
    localStorage.setItem(SHORTCUTS_KEY, JSON.stringify({ singleKeys: false }));
    setupSearchApp(async () => page([]));
    await typeQuery("week");
    const row = await screen.findByRole("option", { name: "Week view" });
    expect(row.querySelector("kbd")).toBeNull();
  });

  it("leaves focus inside the Settings nav after Go to Settings (it takes focus itself, D115)", async () => {
    setupSearchApp(async () => page([]));
    await typeQuery("plug");
    await screen.findByRole("option", { name: "Plugins settings" });
    await userEvent.keyboard("{Enter}");
    expect(await screen.findByRole("heading", { level: 2, name: "Plugins" })).toBeInTheDocument();
    await waitFor(() => expect(nav().contains(document.activeElement)).toBe(true));
  });

  it("leaves focus inside the Settings nav when the screen is open already and another section is chosen", async () => {
    setupSearchApp(async () => page([]));
    await typeQuery("plug");
    await screen.findByRole("option", { name: "Plugins settings" });
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("heading", { level: 2, name: "Plugins" });
    await typeQuery("backup");
    await userEvent.click(await screen.findByRole("option", { name: "Data and backup settings" }));
    expect(await screen.findByRole("heading", { level: 2, name: "Data and backup" })).toBeInTheDocument();
    await waitFor(() => expect(nav().contains(document.activeElement)).toBe(true));
  });
});

describe("Enter before the answer (D114 amended)", () => {
  const slowSearch = () => {
    const answer = deferred<SearchPage>();
    return { answer, search: vi.fn(() => answer.promise) };
  };

  it("opens the row that was arrowed onto, without waiting for the slow answer", async () => {
    const { answer, search } = slowSearch();
    setupSearchApp(search);
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    await pressSearch();
    await userEvent.type(box(), "week");
    expect(options().map((o) => o.getAttribute("aria-label"))).toEqual(["Week view"]);
    await userEvent.keyboard("{ArrowDown}{Enter}"); // the answer is still out
    expect(palette()).toBeNull();
    expect(screen.getByRole("radio", { name: "Week" })).toBeChecked();
    answer.resolve(page([itemHit("dw", { title: "Deep work" })]));
    await tick();
    expect(screen.queryByRole("complementary", { name: "Item details" })).toBeNull(); // the first hit was not opened too
  });

  it("does not count a row appearing under a resting pointer as a choice: the events that come without movement leave Enter waiting for the first hit", async () => {
    const { answer, search } = slowSearch();
    setupSearchApp(search);
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    await pressSearch();
    await userEvent.type(box(), "week");
    const row = options()[0] as HTMLElement;
    for (const type of ["pointerOver", "pointerEnter", "mouseOver", "mouseEnter"] as const) fireEvent[type](row); // what a list re-rendered under the pointer sends
    await userEvent.keyboard("{Enter}");
    expect(palette()).not.toBeNull();
    expect(screen.getByRole("radio", { name: "Month" })).toBeChecked();
    answer.resolve(page([itemHit("dw", { title: "Deep work" })]));
    expect(await screen.findByRole("complementary", { name: "Item details" })).toBeInTheDocument();
    expect(palette()).toBeNull();
  });

  it("counts a real pointer move onto a row as a choice: Enter opens it at once", async () => {
    const { answer, search } = slowSearch();
    setupSearchApp(search);
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    await pressSearch();
    await userEvent.type(box(), "week");
    await userEvent.hover(options()[0] as HTMLElement);
    await userEvent.keyboard("{Enter}");
    expect(palette()).toBeNull();
    expect(screen.getByRole("radio", { name: "Week" })).toBeChecked();
    answer.resolve(page([itemHit("dw", { title: "Deep work" })]));
    await tick();
    expect(screen.queryByRole("complementary", { name: "Item details" })).toBeNull();
  });

  it("without arrowing, still waits for the answer and opens its first hit", async () => {
    const { answer, search } = slowSearch();
    setupSearchApp(search);
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    await pressSearch();
    await userEvent.type(box(), "week{Enter}");
    expect(palette()).not.toBeNull();
    expect(screen.getByRole("radio", { name: "Month" })).toBeChecked();
    answer.resolve(page([itemHit("dw", { title: "Deep work" })]));
    expect(await screen.findByRole("complementary", { name: "Item details" })).toBeInTheDocument();
    expect(palette()).toBeNull();
  });
});
