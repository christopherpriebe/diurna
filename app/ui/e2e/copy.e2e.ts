import { expect } from "vitest";
import { PHONE, THEMES, addWithQuickAdd, expectAboveCommandLine, flow, snap, useBrowser } from "./harness";

useBrowser();

flow("copies the selected day to another day from the palette, then undoes it from the toast", async (page) => {
  await addWithQuickAdd(page, "Haircut wed 4pm 1h");
  await page.getByRole("button", { name: "Haircut, Wed 4–5pm, planned" }).waitFor();
  await page.keyboard.press("Escape");
  const copy = page.getByRole("button", { name: "Haircut, Fri 4–5pm, planned" });
  expect(await copy.count()).toBe(0);

  await page.keyboard.press("Control+k");
  await page.getByRole("combobox", { name: "Search" }).fill("copy day to fri");
  await page.getByRole("option", { name: "Copy Wed, Oct 14 to Fri, Oct 16" }).waitFor();
  await page.keyboard.press("Enter");

  const toast = page.locator(".toast", { hasText: /^Copied \d+ items? to Fri, Oct 16/ });
  await toast.waitFor();
  await copy.waitFor();
  expect(await page.getByRole("button", { name: "Haircut, Wed 4–5pm, planned" }).count()).toBe(1);

  await toast.getByRole("button", { name: "Undo" }).click();
  await page.getByText("Undid:", { exact: false }).waitFor();
  await copy.waitFor({ state: "detached" });
  expect(await page.getByRole("button", { name: "Haircut, Wed 4–5pm, planned" }).count()).toBe(1);
});

flow("copies the week from the palette and moves to the target week", async (page) => {
  await page.keyboard.press("Control+k");
  await page.getByRole("combobox", { name: "Search" }).fill("copy to oct 21");
  await page.getByRole("option", { name: "Copy the week of Oct 12 to the week of Oct 19" }).waitFor();
  await page.keyboard.press("Enter");
  await page.locator(".toast", { hasText: /^Copied \d+ items? to the week of Oct 19/ }).waitFor();
  await page.getByRole("heading", { level: 1, name: "Oct 19 – 25, 2026" }).waitFor();
});

flow("copies a range of days from the palette", async (page) => {
  await addWithQuickAdd(page, "Haircut wed 4pm 1h");
  await page.getByRole("button", { name: "Haircut, Wed 4–5pm, planned" }).waitFor();
  await page.keyboard.press("Escape");

  await page.keyboard.press("Control+k");
  await page.getByRole("combobox", { name: "Search" }).fill("copy mon-wed to next mon");
  await page.getByRole("option", { name: "Copy Mon, Oct 12 – Wed, Oct 14 to Mon, Oct 26" }).waitFor();
  await page.keyboard.press("Enter");

  const toast = page.locator(".toast", { hasText: /^Copied \d+ items? to Mon, Oct 26 – Wed, Oct 28/ });
  await toast.waitFor();
  await page.getByRole("heading", { level: 1, name: "Oct 26 – Nov 1, 2026" }).waitFor();
  const copy = page.getByRole("button", { name: "Haircut, Wed 4–5pm, planned" });
  await copy.waitFor();

  await toast.getByRole("button", { name: "Undo" }).click();
  await page.getByText("Undid:", { exact: false }).waitFor();
  await copy.waitFor({ state: "detached" });
});

for (const [label, viewport] of [["desktop", undefined], ["phone", PHONE]] as const) {
  for (const theme of THEMES) {
    flow(
      `shows the copy row and its toast, ${label}, ${theme}`,
      async (page) => {
        await page.keyboard.press("Control+k");
        await page.getByRole("combobox", { name: "Search" }).fill("copy day to fri");
        const row = page.getByRole("option", { name: "Copy Wed, Oct 14 to Fri, Oct 16" });
        await row.waitFor();
        const box = await row.boundingBox();
        expect(box, "the row is shown").not.toBeNull();
        expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual((viewport ?? { width: 1440 }).width);
        await snap(page, `copy-palette-${label}-${theme}`);
        await page.keyboard.press("Enter");
        const toast = page.locator(".toast", { hasText: /^Copied \d+ items? to Fri, Oct 16/ });
        await toast.waitFor();
        await expectAboveCommandLine(page, toast);
        await snap(page, `copy-toast-${label}-${theme}`);
      },
      { viewport, theme },
    );
  }
}
