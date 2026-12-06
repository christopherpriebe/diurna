/**
 * Real-browser checks of dragging items on the grid (D101): a drag moves an
 * item to another time or day, its bottom edge changes the end and its top edge the start, one drop is one
 * change with an Undo, Escape cancels, a plain click still opens the item, and
 * the drag in progress is drawn right in both themes at desktop and phone width.
 * A drag on an empty slot selects a range and pre-fills the command line with it
 * (D103); adding the line makes the item.
 */
import type { Locator, Page } from "playwright";
import { expect } from "vitest";
import { PHONE, THEMES, flow, snap, useBrowser } from "./harness";

useBrowser();

/** Pixels per hour of the grid. */
const HOUR_PX = 36;

/** The centre of an element's box, after scrolling it into the grid's view. */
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

/** The preview of the drag in progress. */
const preview = (page: Page) => page.getByTestId("drag-preview");

flow("drags an item to a later time, and Undo puts it back", async (page) => {
  const dentist = page.getByRole("button", { name: "Dentist, Thu 10–10:45am, planned" });
  const from = await centre(dentist);
  await dragFromTo(page, from, { x: from.x, y: from.y + HOUR_PX }, true);
  await preview(page).waitFor();
  expect(await preview(page).textContent()).toContain("11–11:45am");
  await page.mouse.up();
  await page.getByRole("button", { name: "Dentist, Thu 11–11:45am, planned" }).waitFor();
  await preview(page).waitFor({ state: "detached" });
  await page.getByText("Moved Dentist to 11am").waitFor();

  await page.getByRole("button", { name: "Undo" }).click();
  await page.getByRole("button", { name: "Dentist, Thu 10–10:45am, planned" }).waitFor();
});

flow("drags an item to another day of the week", async (page) => {
  const dentist = page.getByRole("button", { name: "Dentist, Thu 10–10:45am, planned" });
  const from = await centre(dentist);
  const friday = await page.locator('.wk-col[data-date="2026-10-16"]').boundingBox();
  if (!friday) throw new Error("no Friday column");
  await dragFromTo(page, from, { x: friday.x + friday.width / 2, y: from.y });
  await page.getByRole("button", { name: "Dentist, Fri 10–10:45am, planned" }).waitFor();
  await page.getByText("Moved Dentist to Fri 10am").waitFor();
  expect(await page.getByRole("button", { name: /^Dentist, Thu/ }).count()).toBe(0);
});

flow("drags the bottom edge to change the end, and the logged time stays", async (page) => {
  const sam = page.getByRole("button", { name: /^1:1 with Sam, Wed 1–1:30pm, planned/ });
  const handle = await centre(sam.getByTestId("resize-handle"));
  await dragFromTo(page, handle, { x: handle.x, y: handle.y + HOUR_PX / 2 });
  const resized = page.getByRole("button", { name: /^1:1 with Sam, Wed 1–2pm, planned, actual 1–1:35pm/ });
  await resized.waitFor();
  await page.getByText("Resized 1:1 with Sam to 1h").waitFor();
});

flow("drags the top edge to change the start, the end stays, and Undo puts it back", async (page) => {
  const sam = page.getByRole("button", { name: /^1:1 with Sam, Wed 1–1:30pm, planned/ });
  const handle = await centre(sam.getByTestId("resize-top-handle"));
  await dragFromTo(page, handle, { x: handle.x, y: handle.y - HOUR_PX / 2 }, true);
  await preview(page).waitFor();
  expect(await preview(page).textContent()).toContain("12:30–1:30pm");
  await page.mouse.up();
  const resized = page.getByRole("button", { name: /^1:1 with Sam, Wed 12:30–1:30pm, planned, actual 1–1:35pm/ });
  await resized.waitFor();
  await page.getByText("Resized 1:1 with Sam to 12:30–1:30pm").waitFor();
  await preview(page).waitFor({ state: "detached" });

  await page.getByRole("button", { name: "Undo" }).click();
  await page.getByRole("button", { name: /^1:1 with Sam, Wed 1–1:30pm, planned, actual 1–1:35pm/ }).waitFor();
});

flow("dragging the top edge down stops 15 minutes before the end", async (page) => {
  const dentist = page.getByRole("button", { name: "Dentist, Thu 10–10:45am, planned" });
  const handle = await centre(dentist.getByTestId("resize-top-handle"));
  await dragFromTo(page, handle, { x: handle.x, y: handle.y + 3 * HOUR_PX });
  await page.getByRole("button", { name: "Dentist, Thu 10:30–10:45am, planned" }).waitFor();
  await page.getByText("Resized Dentist to 10:30–10:45am").waitFor();
});

flow("cancels a drag of the top edge with Escape: nothing changes and the item does not open", async (page) => {
  const dentist = page.getByRole("button", { name: "Dentist, Thu 10–10:45am, planned" });
  const handle = await centre(dentist.getByTestId("resize-top-handle"));
  await dragFromTo(page, handle, { x: handle.x, y: handle.y - HOUR_PX }, true);
  await preview(page).waitFor();
  await page.keyboard.press("Escape");
  await preview(page).waitFor({ state: "detached" });
  await page.mouse.up();
  await page.getByRole("button", { name: "Dentist, Thu 10–10:45am, planned" }).waitFor();
  expect(await page.getByRole("complementary", { name: "Item details" }).count()).toBe(0);
  expect(await page.getByText(/^Resized/).count()).toBe(0);
});

flow("cancels a drag with Escape: nothing changes and the item does not open", async (page) => {
  const dentist = page.getByRole("button", { name: "Dentist, Thu 10–10:45am, planned" });
  const from = await centre(dentist);
  await dragFromTo(page, from, { x: from.x, y: from.y + 2 * HOUR_PX }, true);
  await preview(page).waitFor();
  await page.keyboard.press("Escape");
  await preview(page).waitFor({ state: "detached" });
  await page.mouse.up();
  await page.getByRole("button", { name: "Dentist, Thu 10–10:45am, planned" }).waitFor();
  expect(await page.getByRole("complementary", { name: "Item details" }).count()).toBe(0);
  expect(await page.getByText(/^Moved/).count()).toBe(0);
});

flow("a press that hardly moves is a click and opens the item", async (page) => {
  const dentist = page.getByRole("button", { name: "Dentist, Thu 10–10:45am, planned" });
  const from = await centre(dentist);
  await dragFromTo(page, from, { x: from.x + 1, y: from.y + 2 });
  const details = page.getByRole("complementary", { name: "Item details" });
  await details.waitFor();
  expect(await details.getByRole("textbox", { name: "Title" }).inputValue()).toBe("Dentist");
  expect(await preview(page).count()).toBe(0);
});

flow("a click on an empty part of a column still fills the command line", async (page) => {
  const column = page.locator('.wk-col[data-date="2026-10-17"]');
  await column.scrollIntoViewIfNeeded();
  const box = await column.boundingBox();
  if (!box) throw new Error("no Saturday column");
  // Saturday 8:30am: after last night's wake line, before the long run at 9.
  await page.mouse.click(box.x + 6, box.y + 8.5 * HOUR_PX);
  expect(await page.getByRole("combobox", { name: "Quick add" }).inputValue()).toBe("sat 8:30am ");
});

/**
 * The point of an empty part of a day column at `hour` (hours from midnight): the grid is scrolled so the hour is on
 * screen, and the point is the column's middle, which no item box covers on the days these flows use.
 */
async function slotPoint(page: Page, date: string, hour: number): Promise<{ x: number; y: number }> {
  await page.locator(".wk-scroll").evaluate((el, top) => {
    el.scrollTop = top;
  }, Math.max(0, (hour - 4) * HOUR_PX));
  const box = await page.locator(`.wk-col[data-date="${date}"]`).boundingBox();
  if (!box) throw new Error(`no column for ${date}`);
  return { x: box.x + box.width / 2, y: box.y + hour * HOUR_PX };
}

/** The selection a drag on an empty slot draws. */
const selection = (page: Page) => page.getByTestId("slot-selection");

const line = (page: Page) => page.getByRole("combobox", { name: "Quick add" });

flow("drags on an empty slot, types a title and presses Enter: the item has the dragged range", async (page) => {
  // Wednesday 4pm to 5:30pm, after the 1:1 with Sam.
  const from = await slotPoint(page, "2026-10-14", 16.1);
  await dragFromTo(page, from, { x: from.x, y: from.y + 1.5 * HOUR_PX }, true);
  await selection(page).waitFor();
  expect(await selection(page).textContent()).toContain("4–5:30pm");
  expect(await line(page).inputValue()).toBe(""); // nothing is written until the pointer is up
  await page.mouse.up();
  expect(await line(page).inputValue()).toBe("today 4pm-5:30pm ");
  expect(await line(page).evaluate((el) => document.activeElement === el)).toBe(true);
  await selection(page).waitFor(); // it stays while the line holds the range
  await page.keyboard.type("Pottery");
  await page.keyboard.press("Enter");
  await page.getByRole("button", { name: /^Pottery, Wed 4–5:30pm, planned/ }).waitFor();
  await selection(page).waitFor({ state: "detached" });
  expect(await line(page).inputValue()).toBe("");
});

flow("drags upward on an empty slot: the range starts at the higher point", async (page) => {
  const from = await slotPoint(page, "2026-10-14", 17.4);
  await dragFromTo(page, from, { x: from.x, y: from.y - 1.5 * HOUR_PX });
  expect(await line(page).inputValue()).toBe("today 4pm-5:30pm ");
  await page.keyboard.type("Pottery");
  await page.keyboard.press("Enter");
  await page.getByRole("button", { name: /^Pottery, Wed 4–5:30pm, planned/ }).waitFor();
});

flow("cancels a drag on an empty slot with Escape: nothing is written", async (page) => {
  const from = await slotPoint(page, "2026-10-14", 16);
  await dragFromTo(page, from, { x: from.x, y: from.y + 2 * HOUR_PX }, true);
  await selection(page).waitFor();
  await page.keyboard.press("Escape");
  await selection(page).waitFor({ state: "detached" });
  await page.mouse.up();
  expect(await line(page).inputValue()).toBe("");
  expect(await selection(page).count()).toBe(0);
});

flow("the selection goes when the line is emptied with Escape", async (page) => {
  const from = await slotPoint(page, "2026-10-14", 16);
  await dragFromTo(page, from, { x: from.x, y: from.y + HOUR_PX });
  await selection(page).waitFor();
  await page.keyboard.press("Escape");
  await selection(page).waitFor({ state: "detached" });
  expect(await line(page).inputValue()).toBe("");
});

for (const [label, viewport] of [["desktop", undefined], ["phone", PHONE]] as const) {
  for (const theme of THEMES) {
    flow(
      `draws the range of a drag on an empty slot and the line it fills, ${label}, ${theme}`,
      async (page) => {
        const from = await slotPoint(page, "2026-10-14", 16.1);
        await dragFromTo(page, from, { x: from.x, y: from.y + 1.5 * HOUR_PX }, true);
        await selection(page).waitFor();
        const box = await selection(page).boundingBox();
        const view = viewport ?? { width: 1440, height: 900 };
        expect(box, "the selection is drawn").not.toBeNull();
        expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual(view.width);
        await snap(page, `drag-create-${label}-${theme}`);
        await page.mouse.up();
        expect(await line(page).inputValue()).toBe("today 4pm-5:30pm ");
        await page.getByTestId("quick-preview").waitFor();
        await page.mouse.move(0, 0);
        await snap(page, `drag-create-filled-${label}-${theme}`);
      },
      { viewport, theme },
    );
  }
}

for (const [label, viewport] of [["desktop", undefined], ["phone", PHONE]] as const) {
  for (const theme of THEMES) {
    flow(
      `draws a drag in progress, ${label}, ${theme}`,
      async (page) => {
        const sam = page.getByRole("button", { name: /^1:1 with Sam, Wed/ });
        const from = await centre(sam);
        await dragFromTo(page, from, { x: from.x, y: from.y + 2 * HOUR_PX }, true);
        const moving = preview(page);
        await moving.waitFor();
        expect(await moving.textContent()).toContain("3–3:30pm");
        const box = await moving.boundingBox();
        const view = viewport ?? { width: 1440, height: 900 };
        expect(box, "the preview is drawn").not.toBeNull();
        expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual(view.width);
        await snap(page, `drag-move-${label}-${theme}`);
        await page.mouse.up();
        await page.getByRole("button", { name: /^1:1 with Sam, Wed 3–3:30pm/ }).waitFor();

        // The bottom edge, held.
        const edge = await centre(page.getByRole("button", { name: /^1:1 with Sam, Wed 3–3:30pm/ }).getByTestId("resize-handle"));
        await dragFromTo(page, edge, { x: edge.x, y: edge.y + HOUR_PX }, true);
        await moving.waitFor();
        expect(await moving.textContent()).toContain("3–4:30pm");
        await snap(page, `drag-resize-${label}-${theme}`);
        await page.mouse.up();
      },
      { viewport, theme },
    );
  }
}

for (const [label, viewport] of [["desktop", undefined], ["phone", PHONE]] as const) {
  for (const theme of THEMES) {
    flow(
      `draws a resize from the top edge in progress, ${label}, ${theme}`,
      async (page) => {
        const sam = page.getByRole("button", { name: /^1:1 with Sam, Wed/ });
        const handle = await centre(sam.getByTestId("resize-top-handle"));
        await dragFromTo(page, handle, { x: handle.x, y: handle.y - HOUR_PX }, true);
        const resizing = preview(page);
        await resizing.waitFor();
        expect(await resizing.textContent()).toContain("12–1:30pm");
        const box = await resizing.boundingBox();
        const view = viewport ?? { width: 1440, height: 900 };
        expect(box, "the preview is drawn").not.toBeNull();
        expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual(view.width);
        await snap(page, `drag-resize-top-${label}-${theme}`);
        await page.mouse.up();
        await page.getByRole("button", { name: /^1:1 with Sam, Wed 12–1:30pm/ }).waitFor();
      },
      { viewport, theme },
    );
  }
}

flow(
  "touch: a finger held on an item picks it up, and dragging moves it without the grid scrolling under it",
  async (page) => {
    const dentist = page.getByRole("button", { name: "Dentist, Thu 10–10:45am, planned" });
    const from = await centre(dentist);
    const scrolled = () => page.locator(".wk-scroll").evaluate((el) => el.scrollTop);
    const before = await scrolled();
    const finger = await fingerOn(page);
    await finger.down(from);
    await page.waitForTimeout(500); // the hold that picks a box up is 350 ms
    await preview(page).waitFor();
    for (let step = 1; step <= 8; step++) await finger.move({ x: from.x, y: from.y + (step * HOUR_PX) / 8 });
    expect(await preview(page).textContent()).toContain("11–11:45am");
    expect(await scrolled(), "the page must not pan under a picked-up box").toBe(before);
    await finger.up();
    await page.getByRole("button", { name: "Dentist, Thu 11–11:45am, planned" }).waitFor();
    await page.getByText("Moved Dentist to 11am").waitFor();
  },
  { touch: true },
);

flow(
  "touch: a finger that moves at once scrolls the grid and picks nothing up",
  async (page) => {
    const dentist = page.getByRole("button", { name: "Dentist, Thu 10–10:45am, planned" });
    const from = await centre(dentist);
    const before = await page.locator(".wk-scroll").evaluate((el) => el.scrollTop);
    const finger = await fingerOn(page);
    await finger.down(from);
    for (let step = 1; step <= 10; step++) await finger.move({ x: from.x, y: from.y - step * 12 });
    await finger.up();
    expect(await preview(page).count()).toBe(0);
    expect(await page.locator(".wk-scroll").evaluate((el) => el.scrollTop)).toBeGreaterThan(before);
    expect(await page.getByText(/^Moved/).count()).toBe(0);
  },
  { touch: true },
);
