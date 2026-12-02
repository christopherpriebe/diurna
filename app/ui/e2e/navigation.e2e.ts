import { expect } from "vitest";
import { flow, useBrowser, viewTitle } from "./harness";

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
