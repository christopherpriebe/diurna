import { screen, waitFor } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { mockNarrow, restoreMatchMedia } from "./test/narrow";
import { box, options, palette, pressSearch, setupSearchApp } from "./test/searchApp";

const heading = () => screen.getByRole("heading", { level: 1 }).textContent;
const goTo = (name: string | RegExp) => screen.queryByRole("option", { name });

beforeEach(() => {
  // jsdom has no layout, hence no scrollIntoView.
  Element.prototype.scrollIntoView = vi.fn();
});
afterEach(() => {
  restoreMatchMedia();
  Reflect.deleteProperty(Element.prototype, "scrollIntoView");
});

/** Open the palette and type `text` (the clock is Wed 14 Oct 2026). */
async function typeQuery(text: string) {
  await pressSearch();
  await userEvent.clear(box()); // the palette keeps the last query
  await userEvent.type(box(), text);
}

describe("jumping to a date from the palette", () => {
  it("selects the typed date on Enter and closes the palette", async () => {
    setupSearchApp();
    expect(heading()).toBe("Oct 12 – 18, 2026");
    await typeQuery("dec 3");
    await userEvent.keyboard("{Enter}");
    expect(palette()).toBeNull();
    expect(heading()).toBe("Nov 30 – Dec 6, 2026");
    expect(document.querySelector('.wk-col[data-date="2026-12-03"]')).not.toBeNull();
  });

  it("lists a Go to row first, active, before the hits, with the date in its name", async () => {
    setupSearchApp();
    await typeQuery("dec 3");
    await screen.findAllByRole("option", { name: /Deep work/ });
    const all = options();
    expect(all[0]).toHaveAccessibleName("Go to Thu, Dec 3, 2026");
    expect(all[0]).toHaveAttribute("aria-selected", "true");
    expect(box()).toHaveAttribute("aria-activedescendant", all[0]?.id);
    expect(all.length).toBeGreaterThan(1);
  });

  it("is reachable with the arrow keys, and a hit below it still opens on Enter", async () => {
    setupSearchApp();
    await typeQuery("dec 3");
    await screen.findAllByRole("option", { name: /Deep work/ });
    await userEvent.keyboard("{ArrowDown}");
    expect(options()[0]).toHaveAttribute("aria-selected", "false");
    expect(options()[1]).toHaveAttribute("aria-selected", "true");
    await userEvent.keyboard("{ArrowUp}");
    expect(options()[0]).toHaveAttribute("aria-selected", "true");
    await userEvent.keyboard("{ArrowDown}{Enter}");
    expect(palette()).toBeNull();
    expect(heading()).toBe("Oct 12 – 18, 2026"); // the hit is on Tue 13: this week; not the jump
    expect(await screen.findByRole("complementary", { name: "Item details" })).toBeInTheDocument();
  });

  it("jumps on a click too", async () => {
    setupSearchApp();
    await typeQuery("tomorrow");
    await userEvent.click(await screen.findByRole("option", { name: "Go to Thu, Oct 15, 2026" }));
    expect(palette()).toBeNull();
    expect(heading()).toBe("Oct 12 – 18, 2026");
    await typeQuery("12/25/2026");
    await userEvent.click(await screen.findByRole("option", { name: "Go to Fri, Dec 25, 2026" }));
    expect(heading()).toBe("Dec 21 – 27, 2026");
  });

  it("keeps the view mode", async () => {
    setupSearchApp();
    await userEvent.click(screen.getByRole("radio", { name: "Day" }));
    await typeQuery("3 dec");
    await userEvent.keyboard("{Enter}");
    expect(heading()).toBe("Thu, Dec 3, 2026");
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    await typeQuery("feb 2 2027");
    await userEvent.keyboard("{Enter}");
    expect(heading()).toBe("February 2027");
  });

  it("just selects the date when the window is narrow and week falls back to day", async () => {
    mockNarrow();
    setupSearchApp();
    await typeQuery("dec 3");
    await userEvent.keyboard("{Enter}");
    expect(palette()).toBeNull();
    expect(heading()).toBe("Thu, Dec 3, 2026");
  });

  it("jumps at once, without waiting for the search to answer", async () => {
    setupSearchApp(() => new Promise(() => {})); // never answers
    await typeQuery("dec 3");
    await userEvent.keyboard("{Enter}");
    expect(palette()).toBeNull();
    expect(heading()).toBe("Nov 30 – Dec 6, 2026");
  });

  it("offers no Go to row for a query that is not a date", async () => {
    setupSearchApp();
    await typeQuery("dec 3 dentist");
    await screen.findAllByRole("option", { name: /Deep work/ });
    expect(goTo(/^Go to/)).toBeNull();
    await userEvent.clear(box());
    await userEvent.type(box(), "deep");
    await screen.findAllByRole("option", { name: /Deep work/ });
    expect(goTo(/^Go to/)).toBeNull();
    await userEvent.clear(box());
    await userEvent.type(box(), "feb 30");
    expect(goTo(/^Go to/)).toBeNull();
  });

  it("drops the Go to row when the text stops being a date", async () => {
    setupSearchApp();
    await typeQuery("dec 3");
    expect(goTo("Go to Thu, Dec 3, 2026")).toBeInTheDocument();
    await userEvent.type(box(), "x");
    expect(goTo(/^Go to/)).toBeNull();
  });
});

/** A grid item of the shown week, focused as if the keyboard user was on it when they opened the palette. */
async function focusAGridItem() {
  await waitFor(() => expect(document.querySelector(".wk-col [data-item-id]")).not.toBeNull());
  const item = document.querySelector(".wk-col [data-item-id]") as HTMLElement;
  item.focus();
  expect(item).toHaveFocus();
  return item;
}

describe("focus after jumping to a date (D109)", () => {
  it("goes to the calendar when the grid item that opened the palette is not in the new week", async () => {
    setupSearchApp();
    const opener = await focusAGridItem();
    await typeQuery("dec 3");
    await userEvent.keyboard("{Enter}");
    expect(palette()).toBeNull();
    expect(heading()).toBe("Nov 30 – Dec 6, 2026");
    expect(opener.isConnected).toBe(false);
    expect(document.querySelector("main")).toHaveFocus();
  });

  it("goes back to the grid item that opened the palette when the date keeps it on screen", async () => {
    setupSearchApp();
    const opener = await focusAGridItem();
    await typeQuery("thu");
    await userEvent.keyboard("{Enter}");
    expect(palette()).toBeNull();
    expect(opener.isConnected).toBe(true);
    expect(opener).toHaveFocus();
  });

  it("says what it shows in a polite toast", async () => {
    setupSearchApp();
    await typeQuery("dec 3");
    await userEvent.keyboard("{Enter}");
    const message = await screen.findByText("Showing Thu, Dec 3, 2026");
    expect(message.closest(".toast")).not.toHaveAttribute("role", "alert");
    expect(message.closest(".toast-region")).toHaveAttribute("aria-live", "polite");
  });
});

describe("jumping by a span from the palette (D88 amended)", () => {
  it("offers 'in 3 days' as the first row, active, and Enter goes there", async () => {
    setupSearchApp();
    await typeQuery("in 3 days");
    const row = await screen.findByRole("option", { name: "Go to Sat, Oct 17, 2026" });
    expect(options()[0]).toBe(row);
    expect(row).toHaveAttribute("aria-selected", "true");
    await userEvent.keyboard("{Enter}");
    expect(palette()).toBeNull();
    expect(await screen.findByText("Showing Sat, Oct 17, 2026")).toBeInTheDocument();
    await typeQuery("in 2 weeks");
    await userEvent.keyboard("{Enter}");
    expect(heading()).toBe("Oct 26 – Nov 1, 2026");
  });

  it("offers no Go to row for the bare words 'in' and 'week'", async () => {
    setupSearchApp();
    await typeQuery("in");
    expect(goTo(/^Go to/)).toBeNull();
    await userEvent.clear(box());
    await userEvent.type(box(), "week");
    expect(goTo(/^Go to/)).toBeNull();
  });
});
