import { expect } from "vitest";
import { addWithQuickAdd, flow, useBrowser } from "./harness";

useBrowser();

flow("adds a todo with /todo, ticks it off and undoes the tick", async (page) => {
  await addWithQuickAdd(page, "/todo Call the bank due fri");
  const box = page.getByRole("checkbox", { name: "Call the bank", exact: true });
  await box.waitFor();
  await page.keyboard.press("Escape");

  await box.check();
  await expect.poll(() => box.isChecked()).toBe(true);

  await page.keyboard.press("Control+z");
  await page.getByText(/^Undid:/).waitFor();
  await expect.poll(() => box.isChecked()).toBe(false);
});

flow("deletes a todo from its row", async (page) => {
  await addWithQuickAdd(page, "/todo Call the bank");
  const box = page.getByRole("checkbox", { name: "Call the bank", exact: true });
  await box.waitFor();
  await page.keyboard.press("Escape");

  await box.hover();
  await page.getByRole("button", { name: "Delete Call the bank" }).click();
  await box.waitFor({ state: "detached" });
});
