import { expect } from "vitest";
import { PHONE, flow, snap, useBrowser, viewTitle } from "./harness";

useBrowser();

flow("switches views and steps through time with the keyboard", async (page) => {
  const title = viewTitle(page);
  expect(await title.textContent()).toBe("Oct 12 – 18, 2026");

  await page.keyboard.press("ArrowRight");
  await expect.poll(() => title.textContent()).toBe("Oct 19 – 25, 2026");
  await page.keyboard.press("t");
  await expect.poll(() => title.textContent()).toBe("Oct 12 – 18, 2026");

  await page.keyboard.press("d");
  await expect.poll(() => title.textContent()).toBe("Wed, Oct 14, 2026");
  await page.getByRole("radio", { name: /^Day/, checked: true }).waitFor();
  await page.keyboard.press("ArrowRight");
  await expect.poll(() => title.textContent()).toBe("Thu, Oct 15, 2026");

  await page.keyboard.press("m");
  await expect.poll(() => title.textContent()).toBe("October 2026");
  await page.getByRole("region", { name: "Month view" }).waitFor();
  await page.getByRole("radio", { name: /^Month/, checked: true }).waitFor();
  await page.keyboard.press("ArrowRight");
  await expect.poll(() => title.textContent()).toBe("November 2026");

  await page.keyboard.press("w");
  await page.keyboard.press("t");
  await expect.poll(() => title.textContent()).toBe("Oct 12 – 18, 2026");
});

flow("opens a day from the month view", async (page) => {
  await page.getByRole("radio", { name: "Month" }).click();
  await page.getByRole("button", { name: "Open Friday, October 16" }).click();
  await expect.poll(() => viewTitle(page).textContent()).toBe("Fri, Oct 16, 2026");
  await page.locator('.wk-col[data-date="2026-10-16"]').waitFor();
});

flow("opens settings with the comma key and closes it with Escape", async (page) => {
  await page.keyboard.press(",");
  const sections = page.getByRole("navigation", { name: "Settings sections" });
  await sections.waitFor();
  await page.keyboard.press("Escape");
  await sections.waitFor({ state: "detached" });
});

flow("jumps to a date typed into the palette", async (page) => {
  const title = viewTitle(page);
  await page.keyboard.press("Control+k");
  await page.getByRole("combobox", { name: "Search" }).fill("dec 3");
  const row = page.getByRole("option", { name: "Go to Thu, Dec 3, 2026" });
  await row.waitFor();
  expect(await row.getAttribute("aria-selected")).toBe("true");
  await snap(page, "palette-jump");
  await page.keyboard.press("Enter");
  await page.getByRole("dialog", { name: "Search" }).waitFor({ state: "detached" });
  await expect.poll(() => title.textContent()).toBe("Nov 30 – Dec 6, 2026");
  await page.locator('.wk-col[data-date="2026-12-03"]').waitFor();

  // The view mode stays: in the day view the title is the day. A weekday is read from today (Wed 14 Oct), not from the selected day.
  await page.keyboard.press("d");
  await page.keyboard.press("Control+k");
  await page.getByRole("combobox", { name: "Search" }).fill("fri");
  await page.getByRole("option", { name: "Go to Fri, Oct 16, 2026" }).click();
  await expect.poll(() => title.textContent()).toBe("Fri, Oct 16, 2026");
});

flow("jumps to a date from the palette on a phone", async (page) => {
  await page.getByRole("button", { name: "Search" }).click();
  await page.getByRole("combobox", { name: "Search" }).fill("3 dec");
  await page.getByRole("option", { name: "Go to Thu, Dec 3, 2026" }).waitFor();
  await snap(page, "palette-jump-phone");
  await page.keyboard.press("Enter");
  await expect.poll(() => viewTitle(page).textContent()).toBe("Thu, Dec 3, 2026");
}, { viewport: PHONE, theme: "dark" });
