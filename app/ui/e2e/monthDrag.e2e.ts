/**
 * Real-browser checks of dragging an item chip across the month view's cells (D123): the drop moves the item to that
 * day at the same time with one Undo, a series occurrence moves alone, Escape and a hardly-moved press change nothing, a
 * finger held on a chip picks it up, and the drag in progress (faint source chip, ringed target cell with a solid chip)
 * is drawn right in both themes.
 */
import type { Locator, Page } from "playwright";
import { expect } from "vitest";
import { PHONE, THEMES, addWithQuickAdd, flow, snap, useBrowser } from "./harness";

useBrowser();

/** The centre of an element's box, after scrolling it into view. */
async function centre(target: Locator): Promise<{ x: number; y: number }> {
  await target.scrollIntoViewIfNeeded();
  const box = await target.boundingBox();
  if (!box) throw new Error("the element has no box");
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
}

/** Press at `from`, move to `to` in a few steps and, unless `hold`, let go. */
async function dragFromTo(page: Page, from: { x: number; y: number }, to: { x: number; y: number }, hold = false) {
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(to.x, to.y, { steps: 8 });
  if (!hold) await page.mouse.up();
}

/** What a real touch screen does, sent to Chromium's input layer (the same path as a finger), not synthesised in the page. */
async function fingerOn(page: Page) {
  const cdp = await page.context().newCDPSession(page);
  const send = (type: "touchStart" | "touchMove" | "touchEnd", at?: { x: number; y: number }) =>
    cdp.send("Input.dispatchTouchEvent", { type, touchPoints: at ? [{ x: at.x, y: at.y }] : [] });
  return {
    down: (at: { x: number; y: number }) => send("touchStart", at),
    move: (at: { x: number; y: number }) => send("touchMove", at),
    up: () => send("touchEnd"),
  };
}

/** The cell of a day in the month view. */
const cellOf = (page: Page, date: string) => page.locator(`.mo-cell[data-date="${date}"]`);

/** The chip of `title` in the cell of `date`. */
const chipIn = (page: Page, date: string, title: string) => cellOf(page, date).locator(".mo-item:not(.mo-drag)", { hasText: title });

/** The solid chip a drag draws in the cell it would land on. */
const preview = (page: Page) => page.getByTestId("month-drag-preview");

/** Add "Haircut" on Wed Oct 14 at 6am for an hour (first in its cell, which lists three items; the day has more) and show the month. */
async function haircutInMonth(page: Page) {
  await addWithQuickAdd(page, "Haircut wed 6am 1h");
  await page.keyboard.press("Escape");
  await page.getByRole("radio", { name: "Month" }).click();
  await chipIn(page, "2026-10-14", "Haircut").waitFor();
  await closePanel(page);
}

/** The panel the add opened on the new item is closed, so a later "the item did not open" means something. */
async function closePanel(page: Page) {
  const panel = page.getByRole("complementary", { name: "Item details" });
  if ((await panel.count()) > 0) {
    await page.getByRole("button", { name: "Close details" }).click();
    await panel.waitFor({ state: "detached" });
  }
}

flow("drags a chip to another cell, across rows: the item moves to that day at the same time, and Undo puts it back", async (page) => {
  await haircutInMonth(page);
  const from = await centre(chipIn(page, "2026-10-14", "Haircut"));
  await dragFromTo(page, from, await centre(cellOf(page, "2026-10-22")));
  await page.locator(".toast", { hasText: /^Moved Haircut to Thu, Oct 22 6am/ }).waitFor();
  await chipIn(page, "2026-10-22", "Haircut").waitFor();
  expect(await chipIn(page, "2026-10-14", "Haircut").count()).toBe(0);
  expect(await chipIn(page, "2026-10-22", "Haircut").textContent()).toContain("6am");
  await preview(page).waitFor({ state: "detached" });
  // The day it was released over was not selected, and the item did not open.
  expect(await page.getByRole("complementary", { name: "Item details" }).count()).toBe(0);

  await page.locator(".toast").getByRole("button", { name: "Undo" }).click();
  await chipIn(page, "2026-10-14", "Haircut").waitFor();
  expect(await chipIn(page, "2026-10-22", "Haircut").count()).toBe(0);
});

flow("a move of less than a week names only the weekday in the toast", async (page) => {
  await haircutInMonth(page);
  const from = await centre(chipIn(page, "2026-10-14", "Haircut"));
  await dragFromTo(page, from, await centre(cellOf(page, "2026-10-16")));
  await page.locator(".toast", { hasText: /^Moved Haircut to Fri 6am/ }).waitFor();
  await chipIn(page, "2026-10-16", "Haircut").waitFor();
});

flow("drags a chip onto a dimmed cell of the next month", async (page) => {
  await haircutInMonth(page);
  const from = await centre(chipIn(page, "2026-10-14", "Haircut"));
  await dragFromTo(page, from, await centre(cellOf(page, "2026-11-01")));
  await page.locator(".toast", { hasText: /^Moved Haircut to Sun, Nov 1 6am/ }).waitFor();
  await chipIn(page, "2026-11-01", "Haircut").waitFor();
});

flow("cancels a drag with Escape: nothing changes and the item does not open", async (page) => {
  await haircutInMonth(page);
  const from = await centre(chipIn(page, "2026-10-14", "Haircut"));
  await dragFromTo(page, from, await centre(cellOf(page, "2026-10-22")), true);
  await preview(page).waitFor();
  await page.keyboard.press("Escape");
  await preview(page).waitFor({ state: "detached" });
  await page.mouse.up();
  await chipIn(page, "2026-10-14", "Haircut").waitFor();
  expect(await chipIn(page, "2026-10-22", "Haircut").count()).toBe(0);
  expect(await page.getByRole("complementary", { name: "Item details" }).count()).toBe(0);
  expect(await page.locator(".toast", { hasText: /^Moved/ }).count()).toBe(0);
});

flow("a release outside every cell, or on the chip's own cell, does nothing and says nothing", async (page) => {
  await haircutInMonth(page);
  const chip = chipIn(page, "2026-10-14", "Haircut");
  const from = await centre(chip);
  await dragFromTo(page, from, { x: from.x + 3, y: from.y + 20 }); // a drag that stays in its cell
  await dragFromTo(page, from, { x: 2, y: 2 }); // off the grid
  await chip.waitFor();
  expect(await page.getByRole("complementary", { name: "Item details" }).count()).toBe(0);
  expect(await page.locator(".toast").count()).toBe(0);
});

flow("a press that hardly moves is a click and opens the item", async (page) => {
  await haircutInMonth(page);
  const from = await centre(chipIn(page, "2026-10-14", "Haircut"));
  await dragFromTo(page, from, { x: from.x + 1, y: from.y + 2 });
  const details = page.getByRole("complementary", { name: "Item details" });
  await details.waitFor();
  expect(await details.getByRole("textbox", { name: "Title" }).inputValue()).toBe("Haircut");
  expect(await preview(page).count()).toBe(0);
});

flow("dragging one occurrence of a daily series moves only that day", async (page) => {
  await addWithQuickAdd(page, "Stretch wed 6am 1h daily until fri");
  await page.keyboard.press("Escape");
  await page.getByRole("radio", { name: "Month" }).click();
  for (const date of ["2026-10-14", "2026-10-15", "2026-10-16"]) await chipIn(page, date, "Stretch").waitFor();

  const from = await centre(chipIn(page, "2026-10-15", "Stretch"));
  await dragFromTo(page, from, await centre(cellOf(page, "2026-10-20")));
  await page.locator(".toast", { hasText: /^Moved Stretch to Tue 6am/ }).waitFor();
  await chipIn(page, "2026-10-20", "Stretch").waitFor();
  expect(await chipIn(page, "2026-10-15", "Stretch").count()).toBe(0);
  expect(await chipIn(page, "2026-10-14", "Stretch").count()).toBe(1);
  expect(await chipIn(page, "2026-10-16", "Stretch").count()).toBe(1);
});

flow(
  "touch: a finger held on a chip picks it up, and dragging to another cell moves it",
  async (page) => {
    await haircutInMonth(page);
    const from = await centre(chipIn(page, "2026-10-14", "Haircut"));
    const to = await centre(cellOf(page, "2026-10-22"));
    const scrolled = () => page.locator(".mo").evaluate((el) => el.scrollTop);
    const before = await scrolled();
    const finger = await fingerOn(page);
    await finger.down(from);
    await page.waitForTimeout(500); // the hold that picks a chip up is 350 ms
    await cellOf(page, "2026-10-14").locator(".mo-item--dragging").waitFor();
    for (let step = 1; step <= 8; step++) await finger.move({ x: from.x + ((to.x - from.x) * step) / 8, y: from.y + ((to.y - from.y) * step) / 8 });
    await preview(page).waitFor();
    expect(await scrolled(), "the page must not pan under a picked-up chip").toBe(before);
    await finger.up();
    await page.locator(".toast", { hasText: /^Moved Haircut to Thu, Oct 22 6am/ }).waitFor();
    await chipIn(page, "2026-10-22", "Haircut").waitFor();
  },
  { touch: true },
);

flow(
  "touch: a finger that moves at once scrolls and picks nothing up",
  async (page) => {
    await haircutInMonth(page);
    const from = await centre(chipIn(page, "2026-10-14", "Haircut"));
    const finger = await fingerOn(page);
    await finger.down(from);
    for (let step = 1; step <= 10; step++) await finger.move({ x: from.x + step * 12, y: from.y });
    await finger.up();
    expect(await preview(page).count()).toBe(0);
    expect(await page.locator(".toast", { hasText: /^Moved/ }).count()).toBe(0);
  },
  { touch: true },
);

for (const theme of THEMES) {
  flow(
    `draws a chip being dragged across the month, ${theme}`,
    async (page) => {
      await haircutInMonth(page);
      const from = await centre(chipIn(page, "2026-10-14", "Haircut"));
      const to = await centre(cellOf(page, "2026-10-21"));
      await dragFromTo(page, from, to, true);
      await preview(page).waitFor();
      expect(await preview(page).textContent()).toContain("6am");
      expect(await cellOf(page, "2026-10-21").getAttribute("class")).toContain("mo-cell--drop");
      expect(await cellOf(page, "2026-10-21").locator(".mo-head + *").getAttribute("data-testid")).toBe("month-drag-preview");
      await cellOf(page, "2026-10-14").locator(".mo-item--dragging").waitFor();
      await snap(page, `month-drag-${theme}`);
      await page.mouse.up();
      await chipIn(page, "2026-10-21", "Haircut").waitFor();
      await page.mouse.move(0, 0);
      await snap(page, `month-drag-dropped-${theme}`);
    },
    { theme },
  );
}

flow(
  "in a narrow window the dots are not dragged: a press and a move change nothing",
  async (page) => {
    await addWithQuickAdd(page, "Haircut wed 6am 1h");
    await page.keyboard.press("Escape");
    await page.getByRole("radio", { name: "Month" }).click();
    const dot = chipIn(page, "2026-10-14", "Haircut");
    await dot.waitFor();
    await closePanel(page);
    const from = await centre(dot);
    await dragFromTo(page, from, await centre(cellOf(page, "2026-10-21")), true);
    expect(await preview(page).count()).toBe(0);
    await page.mouse.up();
    await snap(page, "month-drag-narrow");
    expect(await page.locator(".toast", { hasText: /^Moved/ }).count()).toBe(0);
  },
  { viewport: PHONE },
);
