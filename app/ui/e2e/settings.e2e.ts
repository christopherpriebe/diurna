import { expect } from "vitest";
import { flow, snap, useBrowser } from "./harness";

useBrowser();

flow("switches to the dark theme from Settings", async (page) => {
  await page.keyboard.press(",");
  await page.getByRole("navigation", { name: "Settings sections" }).getByRole("button", { name: "General" }).click();
  await page.getByRole("radiogroup", { name: "Theme" }).getByRole("radio", { name: /^Dark/ }).click();
  await expect.poll(() => page.evaluate(() => document.documentElement.dataset.theme)).toBe("dark");
  await snap(page, "settings-dark");

  await page.keyboard.press("Escape");
  await page.getByRole("navigation", { name: "Settings sections" }).waitFor({ state: "detached" });
});

flow("changes a plugin setting and resets it to its default", async (page) => {
  await page.keyboard.press(",");
  await page.getByRole("navigation", { name: "Settings sections" }).waitFor();
  await page.getByRole("button", { name: /^Geometry Dash/ }).click();
  const quiet = page.getByLabel("Quiet time before bedtime");
  const before = await quiet.inputValue();
  await quiet.fill("90");
  await quiet.press("Enter");

  const reset = page.getByRole("button", { name: "Reset Quiet time before bedtime to default" });
  await reset.click();
  await expect.poll(() => quiet.inputValue()).toBe(before);
});
