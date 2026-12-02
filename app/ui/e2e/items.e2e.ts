import { expect } from "vitest";
import { addWithQuickAdd, flow, snap, useBrowser } from "./harness";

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
