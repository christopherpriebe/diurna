import { expect } from "vitest";
import { DESKTOP, LAPTOP, PHONE, THEMES, flow, isClipped, overlaps, snap, useBrowser } from "./harness";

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

/** Open Settings → Keyboard with the shortcut and turn the single-key switch off. */
async function turnSingleKeysOff(page: import("playwright").Page) {
  await page.keyboard.press(",");
  const nav = page.getByRole("navigation", { name: "Settings sections" });
  await nav.getByRole("button", { name: "Keyboard" }).click();
  const toggle = page.getByRole("switch", { name: "Single-key shortcuts" });
  await expect.poll(() => toggle.isChecked()).toBe(true);
  await page.locator(".switch-field").filter({ has: toggle }).click();
  await expect.poll(() => toggle.isChecked()).toBe(false);
  await page.getByRole("status").filter({ hasText: "Single-key shortcuts are off" }).waitFor();
}

for (const [theme, viewport, label] of [
  ["light", DESKTOP, "desktop-light"],
  ["dark", DESKTOP, "desktop-dark"],
  ["light", PHONE, "phone-light"],
  ["dark", PHONE, "phone-dark"],
] as const) {
  flow(
    `turns the single-key shortcuts off in Settings → Keyboard (${label}) and a single key then does nothing`,
    async (page) => {
      await turnSingleKeysOff(page);
      await snap(page, `settings-keyboard-single-keys-off-${label}`);
      await page.keyboard.press("Escape");
      await page.getByRole("navigation", { name: "Settings sections" }).waitFor({ state: "detached" });
      // `m` would switch to the month view; with the keys off the week stays.
      await page.keyboard.press("m");
      await expect.poll(() => page.getByRole("radio", { name: /^Month/ }).isChecked()).toBe(false);
      // The choice is kept for the next start of the app.
      expect(await page.evaluate(() => localStorage.getItem("diurna.shortcuts"))).toBe('{"singleKeys":false}');
    },
    { theme, viewport },
  );
}

// A narrow plugin list (the detail panel is open on a laptop window, or a phone) keeps the status badge beside the name,
// whole and clear of the switch: it was drawn under the switch and cut to "DEGRADE".
for (const theme of THEMES) {
  for (const viewport of [LAPTOP, PHONE]) {
    flow(
      `keeps a degraded plugin's badge whole and clear of its switch at ${viewport.width}px in ${theme}`,
      async (page) => {
        await page.keyboard.press(",");
        await page.getByRole("navigation", { name: "Settings sections" }).getByRole("button", { name: "Plugins" }).click();
        await page.getByRole("button", { name: /^Geometry Dash/ }).click();
        const line = page.locator(".st-rowline").filter({ hasText: "Geometry Dash" });
        const badge = line.locator(".badge");
        await badge.waitFor();
        expect(await overlaps(badge, line.locator(".st-switch-cell")), "the badge is under the switch").toBe(false);
        expect(await isClipped(badge), "the badge is cut off").toBe(false);
        expect(await overlaps(badge, line.locator(".st-row-name")), "the badge is over the name").toBe(false);
        await snap(page, `settings-degraded-row-${viewport.width}-${theme}`);
      },
      { viewport, theme },
    );
  }
}

// Data and backup: the daily backup switch disables the keep-count field and says why; the app log block shows the
// demo's lines, newest last, inside its region and clear of the page's edge on a phone (D119, D120).
for (const theme of THEMES) {
  for (const viewport of [DESKTOP, PHONE]) {
    flow(
      `switches the daily backup off and shows the app log at ${viewport.width}px in ${theme}`,
      async (page) => {
        await page.keyboard.press(",");
        await page.getByRole("navigation", { name: "Settings sections" }).getByRole("button", { name: "Data and backup" }).click();
        const toggle = page.getByRole("switch", { name: "Daily backup" });
        await expect.poll(() => toggle.isChecked()).toBe(true);
        await page.locator(".switch-field").filter({ has: toggle }).click();
        await expect.poll(() => toggle.isChecked()).toBe(false);
        await page.getByText("The daily backup is off").waitFor();
        expect(await page.getByRole("spinbutton", { name: "Daily backups to keep" }).isDisabled()).toBe(true);

        const log = page.getByRole("log", { name: "App log" });
        await log.scrollIntoViewIfNeeded();
        const lines = log.getByRole("listitem");
        expect(await lines.count()).toBeGreaterThan(1);
        expect(await lines.last().textContent()).toContain("INFO");
        expect(await isClipped(log), "the log is cut off").toBe(false);
        expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth), "the page scrolls sideways").toBe(true);
        await snap(page, `settings-daily-backup-off-${viewport.width}-${theme}`);
      },
      { viewport, theme },
    );
  }
}
