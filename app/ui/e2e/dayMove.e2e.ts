/**
 * Real-browser checks of the keys that move the selected item to another day (D117): Alt+→ and Alt+← move it one day
 * later and earlier at the same time, as a drag to another column does, with a toast and an Undo; focus stays on the
 * item and the view follows it. The browser's own use of Alt+← (history back) must not take the key.
 */
import { expect } from "vitest";
import { PHONE, THEMES, flow, snap, useBrowser, viewTitle } from "./harness";

useBrowser();

flow("Alt+→ moves the selected item to the next day and Alt+← back, keeping its time and focus", async (page) => {
  const dentist = page.getByRole("button", { name: "Dentist, Thu 10–10:45am, planned" });
  await dentist.click();
  await page.getByRole("complementary", { name: "Item details" }).waitFor();
  // The panel takes focus on opening; a keyboard user comes back to the box and presses the keys there.
  await dentist.focus();
  const url = page.url();

  await page.keyboard.press("Alt+ArrowRight");
  await page.getByRole("button", { name: "Dentist, Fri 10–10:45am, planned" }).waitFor();
  await page.getByText("Moved Dentist to Fri 10am").waitFor();
  expect(await page.getByRole("button", { name: /^Dentist, Thu/ }).count()).toBe(0);
  await page.waitForFunction(() => document.activeElement?.getAttribute("aria-label")?.startsWith("Dentist, Fri") === true);
  expect(await page.getByLabel("Date", { exact: true }).inputValue()).toBe("2026-10-16");
  await snap(page, "day-move-later");

  await page.keyboard.press("Alt+ArrowLeft");
  await page.getByRole("button", { name: "Dentist, Thu 10–10:45am, planned" }).waitFor();
  await page.getByText("Moved Dentist to Thu 10am").waitFor();
  await page.waitForFunction(() => document.activeElement?.getAttribute("aria-label")?.startsWith("Dentist, Thu") === true);
  expect(page.url()).toBe(url); // not the browser's "back"
});

flow("Alt+→ announces the move with an Undo that puts the item back", async (page) => {
  await page.getByRole("button", { name: "Dentist, Thu 10–10:45am, planned" }).click();
  await page.getByRole("complementary", { name: "Item details" }).waitFor();
  await page.keyboard.press("Alt+ArrowRight");
  await page.getByText("Moved Dentist to Fri 10am").waitFor();
  await page.getByRole("button", { name: /^Undo/ }).click();
  await page.getByRole("button", { name: "Dentist, Thu 10–10:45am, planned" }).waitFor();
  expect(await page.getByRole("button", { name: /^Dentist, Fri/ }).count()).toBe(0);
});

flow("Alt+→ does nothing with no item open", async (page) => {
  await page.keyboard.press("Alt+ArrowRight");
  await page.getByRole("button", { name: "Dentist, Thu 10–10:45am, planned" }).waitFor();
  expect(await page.getByText(/^Moved /).count()).toBe(0);
});

for (const theme of THEMES) {
  flow(
    `shows the moved item and its toast on a phone in the ${theme} theme`,
    async (page) => {
      // The phone shows one day (Wednesday): the move takes the view to the day the item went to.
      expect(await viewTitle(page).textContent()).toContain("Wed");
      const sam = page.getByRole("button", { name: /^1:1 with Sam, Wed 1–1:30pm/ });
      await sam.click();
      await page.getByRole("complementary", { name: "Item details" }).waitFor();
      await sam.focus();
      await page.keyboard.press("Alt+ArrowRight");
      await page.getByText("Moved 1:1 with Sam to Thu 1pm").waitFor();
      await page.getByRole("button", { name: /^1:1 with Sam, Thu 1–1:30pm/ }).waitFor();
      expect(await viewTitle(page).textContent()).toContain("Thu");
      await snap(page, `day-move-phone-${theme}`);
    },
    { viewport: PHONE, theme },
  );
}
