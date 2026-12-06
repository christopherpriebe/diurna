import type { Page } from "playwright";
import { expect } from "vitest";
import { overrunEssay } from "../scripts/shots/scenarios.mjs";
import { PHONE, THEMES, addWithQuickAdd, flow, isClipped, quickAdd, snap, useBrowser } from "./harness";

/** Pixels per hour of the grid. */
const HOUR_PX = 36;

useBrowser();

flow("adds an event from the quick-add line, finds it with search and opens it", async (page) => {
  await addWithQuickAdd(page, "Haircut thu 4pm 1h");
  const block = page.getByRole("button", { name: "Haircut, Thu 4–5pm, planned" });
  await block.waitFor();
  await page.keyboard.press("Escape");

  await page.keyboard.press("Control+k");
  await page.getByRole("combobox", { name: "Search" }).fill("haircut");
  await page.getByRole("option", { name: /^Haircut/ }).waitFor();
  await page.keyboard.press("Enter");

  const details = page.getByRole("complementary", { name: "Item details" });
  await details.waitFor();
  expect(await details.getByRole("textbox", { name: "Title" }).inputValue()).toBe("Haircut");
  expect(await details.getByRole("textbox", { name: "Start", exact: true }).inputValue()).toBe("16:00");
  await snap(page, "item-added-details");
});

flow("undoes an add with Ctrl+Z and says what it undid", async (page) => {
  await addWithQuickAdd(page, "Haircut thu 4pm 1h");
  const block = page.getByRole("button", { name: /^Haircut, Thu/ });
  await block.waitFor();
  await page.keyboard.press("Escape");

  await page.keyboard.press("Control+z");
  await page.getByText('Undid: Added "Haircut"').waitFor();
  await block.waitFor({ state: "detached" });
});

flow("renames an item in the detail panel and the calendar follows", async (page) => {
  await page.getByRole("button", { name: /^Dentist, Thu/ }).click();
  const title = page.getByRole("complementary", { name: "Item details" }).getByRole("textbox", { name: "Title" });
  await title.fill("Dentist cleaning");
  await title.press("Enter");
  await page.getByRole("button", { name: "Dentist cleaning, Thu 10–10:45am, planned" }).waitFor();

  await page.getByRole("button", { name: "Close details" }).click();
  await page.getByRole("complementary", { name: "Item details" }).waitFor({ state: "detached" });
});

flow("stops the running timer from the toolbar pill and the item shows as stopped", async (page) => {
  const pill = page.getByRole("button", { name: "Running: Essay draft, 18 minutes" });
  await pill.waitFor();
  await page.getByRole("button", { name: /^Essay draft, Wed.*live 18m/ }).waitFor();
  await snap(page, "timer-pill");

  await page.getByRole("button", { name: "Stop timer" }).click();
  await pill.waitFor({ state: "detached" });
  await page.getByRole("button", { name: "Stop timer" }).waitFor({ state: "detached" });
  const stopped = page.getByRole("button", { name: /^Essay draft, Wed.*, actual / });
  await stopped.waitFor();
  expect(await stopped.getAttribute("aria-label")).not.toContain("live");
});

flow("opens the running item from the pill without stopping it", async (page) => {
  await page.getByRole("button", { name: "Running: Essay draft, 18 minutes" }).click();
  const details = page.getByRole("complementary", { name: "Item details" });
  await details.waitFor();
  expect(await details.getByRole("textbox", { name: "Title" }).inputValue()).toBe("Essay draft");
  await page.getByRole("button", { name: "Stop timer" }).waitFor();
});

flow("turns the pill to its overrun look once the timer passes the planned end", async (page) => {
  await overrunEssay(page);
  const pill = page.getByRole("button", { name: "Running: Essay draft, 18 minutes, 10 minutes over plan" });
  await pill.waitFor();
  expect(await pill.innerText()).toContain("+10m over");
  expect(await page.locator(".running-pill").getAttribute("data-over")).toBe("true");
  await snap(page, "timer-pill-over");
});

for (const theme of THEMES) {
  flow(
    `keeps the pill, with Stop, inside a phone-sized window in ${theme}`,
    async (page) => {
      for (const over of [false, true]) {
        if (over) await overrunEssay(page);
        const box = await page.locator(".running-pill").boundingBox();
        expect(box, "the pill is shown").not.toBeNull();
        expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual(PHONE.width);
        // Compact: the title is hidden but stays in the button's name.
        expect(await page.locator(".running-title").isVisible()).toBe(false);
        const stop = await page.getByRole("button", { name: "Stop timer" }).boundingBox();
        expect((stop?.x ?? 0) + (stop?.width ?? 0)).toBeLessThanOrEqual(PHONE.width);
        await snap(page, `timer-pill-phone-${over ? "over-" : ""}${theme}`);
      }
    },
    { viewport: PHONE, theme },
  );
}

/** Click the empty part of a day column at `hour` (a fraction of hours from midnight), 4px in from its left edge. */
async function clickSlot(page: Page, day: string, hour: number): Promise<void> {
  await page.getByRole("group", { name: day }).click({ position: { x: 4, y: hour * HOUR_PX } });
}

flow("clicking an empty slot fills the command line, and adding makes the item at that day and time", async (page) => {
  await clickSlot(page, "Friday, October 16", 15.6);
  const line = quickAdd(page);
  expect(await line.inputValue()).toBe("fri 3:30pm ");
  await expect.poll(() => line.evaluate((el) => document.activeElement === el)).toBe(true);
  await page.getByTestId("quick-preview").waitFor();
  await snap(page, "click-to-add-filled");

  await line.pressSequentially("Piano lesson 1h");
  await line.press("Enter");
  await page.getByRole("button", { name: "Piano lesson, Fri 3:30–4:30pm, planned" }).waitFor();
});

flow("a second click on another slot moves the words and keeps the title typed", async (page) => {
  await clickSlot(page, "Friday, October 16", 15.6);
  const line = quickAdd(page);
  await line.pressSequentially("Piano lesson");
  await clickSlot(page, "Saturday, October 17", 9.1);
  expect(await line.inputValue()).toBe("sat 9am Piano lesson");
});

flow(
  "clicking an empty slot on a phone fills the command line",
  async (page) => {
    await page.getByRole("radio", { name: "Day" }).click();
    await clickSlot(page, "Wednesday, October 14", 18.1);
    expect(await quickAdd(page).inputValue()).toBe("today 6pm ");
    await page.getByTestId("quick-preview").waitFor();
    await snap(page, "click-to-add-phone");
  },
  { viewport: PHONE },
);

flow("nudges the selected item with Alt+Down and undoes one nudge from the toast", async (page) => {
  await page.getByRole("button", { name: /^Dentist, Thu/ }).click();
  const details = page.getByRole("complementary", { name: "Item details" });
  const start = details.getByRole("textbox", { name: "Start", exact: true });
  await start.waitFor();
  expect(await start.inputValue()).toBe("10:00");
  await details.locator(".dp-keys").waitFor();

  await page.keyboard.press("Alt+ArrowDown");
  await page.getByText("Moved Dentist to 10:15am").waitFor();
  await page.keyboard.press("Alt+ArrowDown");
  await page.getByText("Moved Dentist to 10:30am").waitFor();
  await expect.poll(() => start.inputValue()).toBe("10:30");

  const toast = page.locator(".toast", { hasText: "Moved Dentist to 10:30am" });
  await toast.getByRole("button", { name: "Undo" }).click();
  await page.getByText("Undid:", { exact: false }).waitFor();
  await expect.poll(() => start.inputValue()).toBe("10:15");
});

flow("keeps focus on the item's box after a nudge and after a resize key (the grid draws its boxes again)", async (page) => {
  const dentist = page.getByRole("button", { name: /^Dentist, Thu 10–10:45am/ });
  await dentist.click();
  await page.getByRole("complementary", { name: "Item details" }).waitFor();
  // The panel takes focus on opening; a keyboard user comes back to the box and presses the keys there.
  await dentist.focus();
  const onDentist = () => document.activeElement?.getAttribute("aria-label")?.startsWith("Dentist, Thu") === true;

  await page.keyboard.press("Alt+ArrowDown");
  await page.getByText("Moved Dentist to 10:15am").waitFor();
  await page.getByRole("button", { name: /^Dentist, Thu 10:15–11am/ }).waitFor();
  await page.waitForFunction(onDentist);

  await page.keyboard.press("Alt+Shift+ArrowDown");
  await page.getByText(/^Resized Dentist to /).waitFor();
  await page.getByRole("button", { name: /^Dentist, Thu 10:15–11:15am/ }).waitFor();
  await page.waitForFunction(onDentist);
});

for (const [label, viewport] of [["desktop", undefined], ["phone", PHONE]] as const) {
  for (const theme of THEMES) {
    flow(
      `shows the item keys where they act in the panel, ${label}, ${theme}`,
      async (page) => {
        await page.getByRole("button", { name: /^Essay draft, Wed/ }).click();
        const details = page.getByRole("complementary", { name: "Item details" });
        const keys = details.locator(".dp-keys");
        await keys.waitFor();
        const panel = await details.boundingBox();
        for (const target of [keys, details.getByRole("button", { name: "Stop", exact: true }), details.getByRole("button", { name: "Delete", exact: true })]) {
          const box = await target.boundingBox();
          expect(box, "the hint is shown").not.toBeNull();
          expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual((panel?.x ?? 0) + (panel?.width ?? 0) + 1);
        }
        await snap(page, `item-keys-panel-${label}-${theme}`);
      },
      { viewport, theme },
    );
  }
}

for (const [label, viewport] of [["desktop", undefined], ["phone", PHONE]] as const) {
  for (const theme of THEMES) {
    flow(
      `says in a toast that the S key started a timer, ${label}, ${theme}`,
      async (page) => {
        const dentist = page.getByRole("button", { name: /^Gym, Wed/ });
        await dentist.click();
        await page.getByRole("complementary", { name: "Item details" }).waitFor();
        await dentist.focus();
        await page.keyboard.press("s");
        const toast = page.locator(".toast", { hasText: "Started timer: Gym" });
        await toast.waitFor();
        const box = await toast.boundingBox();
        const window = page.viewportSize();
        expect(box, "the toast is shown").not.toBeNull();
        expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual((window?.width ?? 0) + 1);
        // The Time row's actual cell ("2:20pm–now −3h 4m") shows all of its text inside its own box and the panel, wrapping the difference if it must.
        const actual = page.locator(".pa-actual").first();
        expect(await isClipped(actual), "the actual cell's text runs past its box").toBe(false);
        const cell = await actual.boundingBox();
        const panel = await page.getByRole("complementary", { name: "Item details" }).boundingBox();
        expect((cell?.x ?? 0) + (cell?.width ?? 0)).toBeLessThanOrEqual((panel?.x ?? 0) + (panel?.width ?? 0));
        await snap(page, `timer-started-toast-${label}-${theme}`);
        await page.keyboard.press("s");
        await page.getByText(/^Stopped Gym/).waitFor();
      },
      { viewport, theme },
    );
  }
}
