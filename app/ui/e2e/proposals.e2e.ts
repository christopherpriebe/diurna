import { expect } from "vitest";
import { addWithQuickAdd, flow, snap, useBrowser } from "./harness";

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

flow("plans a night with /sleep", async (page) => {
  // No night in the sample week has this bedtime yet.
  await expect.poll(() => page.getByText(/^bed 10:45pm/).count()).toBe(0);
  await addWithQuickAdd(page, "/sleep 10:45pm 6:15am");
  await page.keyboard.press("Escape");
  await page.getByText(/^bed 10:45pm/).first().waitFor();
});
