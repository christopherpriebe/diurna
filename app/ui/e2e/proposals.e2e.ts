import { expect } from "vitest";
import { PHONE, addWithQuickAdd, expectAboveCommandLine, flow, snap, useBrowser } from "./harness";

useBrowser();

flow("accepts every plugin proposal with Shift+A", async (page) => {
  const banner = page.getByRole("region", { name: "Proposals" });
  await banner.getByText("Running proposes 2 runs this week").waitFor();
  await page.getByRole("button", { name: "Tempo run · 8 km, 7:30–8:20am, proposed by Running" }).waitFor();

  await page.keyboard.press("Shift+A");
  await banner.waitFor({ state: "detached" });
  await page.getByRole("button", { name: "Tempo run · 8 km, Fri 7:30–8:20am, planned" }).waitFor();
  await page.getByRole("button", { name: "Easy run · 7 km, Sun 10–10:45am, planned" }).waitFor();
});

flow("reviews proposals one by one with g: Accept and Dismiss close the card", async (page) => {
  const banner = page.getByRole("region", { name: "Proposals" });
  await banner.waitFor();
  await page.keyboard.press("g");
  const tempo = page.getByRole("dialog", { name: "Tempo run · 8 km" });
  await tempo.getByText("1 of 2").waitFor();
  await snap(page, "proposal-review");

  await tempo.getByRole("button", { name: "Accept" }).click();
  await tempo.waitFor({ state: "detached" });
  await banner.getByText("Running proposes 1 run this week").waitFor();
  await page.getByRole("button", { name: "Tempo run · 8 km, Fri 7:30–8:20am, planned" }).waitFor();

  await page.keyboard.press("g");
  const easy = page.getByRole("dialog", { name: "Easy run · 7 km" });
  await easy.getByRole("button", { name: "Dismiss" }).click();
  await banner.waitFor({ state: "detached" });
  await page.getByRole("button", { name: /^Easy run · 7 km/ }).waitFor({ state: "detached" });
});

flow("undoes an accepted proposal with the Undo button of its toast", async (page) => {
  const banner = page.getByRole("region", { name: "Proposals" });
  await banner.waitFor();
  await page.keyboard.press("g");
  const tempo = page.getByRole("dialog", { name: "Tempo run · 8 km" });
  await tempo.getByRole("button", { name: "Accept" }).click();
  const planned = page.getByRole("button", { name: "Tempo run · 8 km, Fri 7:30–8:20am, planned" });
  await planned.waitFor();

  const toast = page.locator(".toast", { hasText: "Accepted: Tempo run" });
  await toast.waitFor();
  await snap(page, "toast-undo");
  await toast.getByRole("button", { name: "Undo" }).click();

  // The change is gone, the toast says what was undone, and the Accepted toast (with its button) is closed.
  await page.locator(".toast", { hasText: /^Undid: / }).waitFor();
  await planned.waitFor({ state: "detached" });
  await page.getByRole("button", { name: "Undo" }).waitFor({ state: "detached" });
  await banner.getByText("Running proposes 2 runs this week").waitFor();
});

// The toast with its button at a phone width and in the dark theme, for the review of those looks.
flow(
  "shows the Undo button of the inbox toast in the dark theme on a phone",
  async (page) => {
    await addWithQuickAdd(page, "/todo Buy stamps");
    const toast = page.locator(".toast", { hasText: "Added to the inbox: Buy stamps" });
    await toast.getByRole("button", { name: "Undo" }).waitFor();
    await expectAboveCommandLine(page, toast);
    await snap(page, "toast-undo-dark-phone");
    await toast.getByRole("button", { name: "Undo" }).click();
    await page.locator(".toast", { hasText: /^Undid: / }).waitFor();
  },
  { theme: "dark", viewport: PHONE },
);

flow("plans a night with /sleep", async (page) => {
  // No night in the sample week has this bedtime yet.
  await expect.poll(() => page.getByText(/^bed 10:45pm/).count()).toBe(0);
  await addWithQuickAdd(page, "/sleep 10:45pm 6:15am");
  await page.keyboard.press("Escape");
  await page.getByText(/^bed 10:45pm/).first().waitFor();
});

// The sleep proposal's card is tall and its box is at the bottom of the grid: the card stays in the calendar area, clear of the command line.
for (const theme of ["light", "dark"] as const) {
  flow(
    `keeps the night's proposal card above the command line in ${theme}`,
    async (page) => {
      await page.getByRole("button", { name: /^Sleep, Wed.*proposed/ }).first().click();
      const card = page.getByRole("dialog");
      await card.waitFor();
      await card.getByLabel("Actual start").fill("02:00");
      const [box, line, main] = await Promise.all([
        card.boundingBox(),
        page.locator(".cmdline").boundingBox(),
        page.locator("main.main").boundingBox(),
      ]);
      expect(box, "the card is shown").not.toBeNull();
      expect(line, "the command line is shown").not.toBeNull();
      expect(main, "the calendar is shown").not.toBeNull();
      expect((box?.y ?? 0) + (box?.height ?? 0), "the card covers the command line").toBeLessThanOrEqual(line?.y ?? 0);
      expect(box?.y ?? 0, "the card covers the toolbar").toBeGreaterThanOrEqual(main?.y ?? 0);
      await snap(page, `proposal-night-card-${theme}`);
    },
    { theme },
  );
}
