import { expect } from "vitest";
import { PHONE, THEMES, flow, snap, useBrowser, viewTitle } from "./harness";

useBrowser();

const search = (page: import("playwright").Page) => page.getByRole("combobox", { name: "Search" });

flow("finds a proposal in the palette and opens its card on the grid (D114)", async (page) => {
  await page.keyboard.press("Control+k");
  // "8 km" only the proposal has: the demo's stored "Tempo run · 7 km" would come first for "tempo".
  await search(page).fill("8 km");
  const row = page.getByRole("option", { name: /^Tempo run · 8 km, Proposal · Fri/ });
  await row.waitFor();
  expect(await row.locator(".palette-glyph-proposal").count()).toBe(1);
  await expect.poll(() => row.getAttribute("aria-selected")).toBe("true");
  await page.keyboard.press("Enter");
  await page.getByRole("dialog", { name: "Tempo run · 8 km" }).waitFor();
  expect(await viewTitle(page).textContent()).toBe("Oct 12 – 18, 2026");
  expect(await page.getByRole("dialog", { name: "Search" }).count()).toBe(0);
});

flow("lists no proposal once it is accepted", async (page) => {
  await page.keyboard.press("Shift+A");
  await page.getByRole("region", { name: "Proposals" }).waitFor({ state: "detached" });
  await page.keyboard.press("Control+k");
  await search(page).fill("tempo");
  await expect.poll(() => page.getByRole("option", { name: /Proposal/ }).count()).toBe(0);
});

flow("goes to Settings → Plugins from the palette, with ⌘, on its row (D115)", async (page) => {
  await page.keyboard.press("Control+k");
  await search(page).fill("plug");
  const row = page.getByRole("option", { name: "Plugins settings" });
  await row.waitFor();
  expect(await row.locator("kbd").allTextContents()).toEqual(["⌘", ","]);
  await page.keyboard.press("Enter");
  await page.getByRole("navigation", { name: "Settings sections" }).waitFor();
  await page.getByRole("heading", { level: 2, name: "Plugins" }).waitFor();
  expect(await page.getByRole("dialog", { name: "Search" }).count()).toBe(0);
});

flow("switches the view from the palette, and goes to today", async (page) => {
  await page.keyboard.press("Control+k");
  await search(page).fill("month");
  await page.getByRole("option", { name: "Month view" }).waitFor();
  await page.keyboard.press("Enter");
  await page.getByRole("region", { name: "Month view" }).waitFor();
  await page.keyboard.press("ArrowRight");
  await expect.poll(() => viewTitle(page).textContent()).toBe("November 2026");
  await page.keyboard.press("Control+k");
  await search(page).fill("today");
  await page.getByRole("option", { name: "Today" }).waitFor();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect.poll(() => viewTitle(page).textContent()).toBe("October 2026");
});

for (const [label, viewport] of [["desktop", undefined], ["phone", PHONE]] as const) {
  for (const theme of THEMES) {
    flow(
      `shows the proposal and place rows, ${label}, ${theme}`,
      async (page) => {
        await page.keyboard.press("Control+k");
        await search(page).fill("run");
        const proposal = page.getByRole("option", { name: /Proposal/ }).first();
        await proposal.waitFor();
        await page.getByRole("group", { name: "Items" }).waitFor(); // the answer for "run" is in: items first, then the proposals
        await snap(page, `search-proposals-${label}-${theme}`);
        await search(page).fill("week");
        const place = page.getByRole("option", { name: "Week view" });
        await place.waitFor();
        await page.getByRole("option", { name: /^Weekly review/ }).waitFor(); // the answer for "week" is in: the item first, the place after it
        const box = await place.boundingBox();
        expect(box, "the row is shown").not.toBeNull();
        expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual((viewport ?? { width: 1440 }).width);
        await snap(page, `search-places-${label}-${theme}`);
        await page.keyboard.press("ArrowDown");
        await page.keyboard.press("ArrowDown");
        await expect.poll(() => place.getAttribute("aria-selected")).toBe("true");
        await snap(page, `search-place-active-${label}-${theme}`);
        // A proposal below an item hit, the arrows moved onto it.
        await search(page).fill("tempo");
        await page.getByRole("option", { name: /^Tempo run · 7 km/ }).waitFor(); // the answer for "tempo" is in
        // The hits come first (a stored "Tempo run" and maybe more), so the arrows go down to the proposal at the end.
        const entries = await page.getByRole("option").count();
        for (let i = 1; i < entries; i++) await page.keyboard.press("ArrowDown");
        await expect.poll(() => page.getByRole("option", { name: /Proposal/ }).getAttribute("aria-selected")).toBe("true");
        await snap(page, `search-proposal-active-${label}-${theme}`);
      },
      { viewport, theme },
    );
  }
}
