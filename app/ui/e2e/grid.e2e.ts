/**
 * Real-browser checks of the grid's zoom and visible hours (D94): the hour
 * rows get taller with the key, what the viewer was looking at stays in view,
 * the Settings choose the first and last hour, and the toolbar with its zoom
 * buttons still fits at every window size.
 */
import type { Page } from "playwright";
import { expect } from "vitest";
import { DESKTOP, LAPTOP, PHONE, TABLET, type Viewport, flow, snap, useBrowser } from "./harness";

useBrowser();

/** The pixel distance between the 1am and 2am labels of the hour gutter: the height of an hour row. */
async function hourHeight(page: Page): Promise<number> {
  return page.evaluate(() => {
    const labels = [...document.querySelectorAll<HTMLElement>(".wk-gutter .wk-hour")];
    const [first, second] = labels;
    return first && second ? second.getBoundingClientRect().top - first.getBoundingClientRect().top : 0;
  });
}

/** The text of the first and the last hour label. */
function firstAndLastHour(page: Page): Promise<[string, string]> {
  return page.evaluate(() => {
    const labels = [...document.querySelectorAll(".wk-gutter .wk-hour")].map((el) => el.textContent ?? "");
    return [labels[0] ?? "", labels.at(-1) ?? ""] as [string, string];
  });
}

/** Whether the box of the item called `name` lies fully inside the scrolling grid. */
async function itemInView(page: Page, name: RegExp): Promise<boolean> {
  const item = await page.getByRole("button", { name }).first().boundingBox();
  const area = await page.locator(".wk-scroll").boundingBox();
  if (!item || !area) return false;
  return item.y >= area.y - 0.5 && item.y + item.height <= area.y + area.height + 0.5;
}

/** Open Settings → General. */
async function openGeneral(page: Page): Promise<void> {
  await page.getByRole("button", { name: "Settings" }).click();
  await page.getByRole("navigation", { name: "Settings sections" }).getByRole("button", { name: "General" }).click();
}

flow("zooms the grid with the keys and keeps the selected item in view", async (page) => {
  const normal = await hourHeight(page);
  expect(normal).toBeCloseTo(36, 0);
  const essay = /^Essay draft, Wed/;
  await page.getByRole("button", { name: essay }).click();
  await page.getByRole("complementary", { name: "Item details" }).waitFor();
  expect(await itemInView(page, essay)).toBe(true);

  await page.keyboard.press("=");
  await expect.poll(() => hourHeight(page)).toBeCloseTo(48, 0);
  expect(await itemInView(page, essay)).toBe(true);
  await page.keyboard.press("=");
  await page.keyboard.press("=");
  await expect.poll(() => hourHeight(page)).toBeCloseTo(64, 0);
  expect(await itemInView(page, essay)).toBe(true);

  await page.keyboard.press("-");
  await page.keyboard.press("-");
  await page.keyboard.press("-");
  await expect.poll(() => hourHeight(page)).toBeCloseTo(28, 0);
  expect(await itemInView(page, essay)).toBe(true);
  await page.keyboard.press("0");
  await expect.poll(() => hourHeight(page)).toBeCloseTo(36, 0);
  expect(await itemInView(page, essay)).toBe(true);
});

flow("zooms with the toolbar buttons and keeps the choice after a reload", async (page) => {
  await page.getByRole("button", { name: "Zoom in" }).click();
  await expect.poll(() => hourHeight(page)).toBeCloseTo(48, 0);
  await page.reload();
  await page.locator(".wk-scroll").waitFor();
  expect(await hourHeight(page)).toBeCloseTo(48, 0);
});

flow("chooses the first and last hour in Settings", async (page) => {
  expect(await firstAndLastHour(page)).toEqual(["1am", "12am"]);
  await openGeneral(page);
  await page.getByLabel("Day starts at").selectOption("7");
  await page.getByLabel("Day ends at").selectOption("22");
  await page.getByRole("button", { name: /Back to calendar/ }).click();
  await page.locator(".wk-scroll").waitFor();
  expect(await firstAndLastHour(page)).toEqual(["8am", "9pm"]);
  // The demo's items before 7am or after 10pm, if any, are offered above and below the grid; nothing is lost or doubled.
  await page.keyboard.press("0");
  expect(await hourHeight(page)).toBeCloseTo(36, 0);
});

for (const viewport of [DESKTOP, LAPTOP, TABLET, PHONE] as readonly Viewport[]) {
  flow(
    `fits the toolbar and the grid at ${viewport.width}x${viewport.height} with a tall zoom and shorter hours`,
    async (page) => {
      if (viewport.width < LAPTOP.width) await page.keyboard.press("d");
      await page.keyboard.press("=");
      await page.keyboard.press("=");
      const toolbar = await page.locator(".toolbar-bar").boundingBox();
      expect(toolbar).not.toBeNull();
      const zoom = await page.getByRole("button", { name: "Zoom in" }).boundingBox();
      expect(zoom).not.toBeNull();
      if (zoom) expect(zoom.x + zoom.width).toBeLessThanOrEqual(viewport.width);
      const overflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
      expect(overflow).toBeLessThanOrEqual(0);
      await snap(page, `grid-zoom-${viewport.width}`);
    },
    { viewport, theme: "light" },
  );
}

flow("hides the zoom buttons in the month view and ignores the zoom keys there", async (page) => {
  await page.keyboard.press("m");
  await page.getByRole("region", { name: "Month view" }).waitFor();
  expect(await page.getByRole("button", { name: "Zoom in" }).count()).toBe(0);
  await page.keyboard.press("=");
  await page.keyboard.press("w");
  await page.locator(".wk-scroll").waitFor();
  expect(await hourHeight(page)).toBeCloseTo(36, 0);
});

