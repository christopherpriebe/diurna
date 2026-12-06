/**
 * The screenshot table: each scenario is a file name, a viewport and the
 * steps that bring the freshly loaded demo app (Wednesday 14 October 2026,
 * week view) to the state to capture. {@link SCENARIOS} times {@link THEMES}
 * gives the PNGs, e.g. `week-light.png`, `week-dark.png`.
 *
 * @module
 */

/** The desktop viewport of the design (1440 by 900). */
const DESKTOP = { width: 1440, height: 900 };

/** A phone-sized viewport, where the sidebar becomes a drawer. */
const NARROW = { width: 375, height: 812 };

/** Pixels per hour of the time grid (the Ink design's 36). */
const HOUR_PX = 36;

/** The hour the grid is at the top of when a scenario starts (as close as the range allows). */
export const START_HOUR = 6;

/**
 * Drag over Wednesday 4pm to 5:30pm on the grid and let go: the command line holds the range and the parse is shown.
 *
 * @param {import("playwright").Page} page
 */
async function dragCreate(page) {
  await scrollGridToHour(page, 12);
  const box = await page.locator('.wk-col[data-date="2026-10-14"]').boundingBox();
  if (!box) throw new Error("no Wednesday column");
  const x = box.x + box.width / 2;
  await page.mouse.move(x, box.y + 16.1 * HOUR_PX);
  await page.mouse.down();
  await page.mouse.move(x, box.y + 17.6 * HOUR_PX, { steps: 8 });
  await page.mouse.up();
  await page.getByTestId("quick-preview").waitFor();
  await page.mouse.move(0, 0);
}

/**
 * Scroll the time grid so that `hour` is at its top, or as close to it as the
 * scroll range allows (a window taller than the grid cannot show 6:00 at the top
 * and the end of the day together). The grid draws the whole day (D53) and opens
 * on the current time; the shots start near 6:00, where the design's window
 * began, so they stay comparable between runs.
 *
 * @param {import("playwright").Page} page
 * @param {number} hour
 */
export async function scrollGridToHour(page, hour) {
  await page.locator(".wk-scroll").evaluate((el, top) => {
    el.scrollTop = top;
  }, hour * HOUR_PX);
  // The scroll event has been handled once a frame has passed.
  await page.evaluate(() => new Promise((resolve) => requestAnimationFrame(() => resolve(undefined))));
}

/**
 * The row (`li`) of the todo called `name`: the innermost list item that has
 * its checkbox, since a parent's item contains its children's too.
 *
 * @param {import("playwright").Page} page
 * @param {string} name
 */
export function todoRow(page, name) {
  return page.locator("li.todo").filter({ has: page.getByRole("checkbox", { name, exact: true }) }).last();
}

/**
 * Plan the running Essay draft (2pm, live since 2:02pm) to end at 2:10pm through its panel, so that the demo's
 * 2:20pm leaves the timer ten minutes past the plan: the toolbar's pill turns to its overrun look. The panel is
 * closed again.
 *
 * @param {import("playwright").Page} page
 */
export async function overrunEssay(page) {
  await page.getByRole("button", { name: /^Essay draft, Wed.*live/ }).click();
  const end = page.getByRole("textbox", { name: "End", exact: true });
  await end.fill("14:10");
  await end.blur();
  await page.getByRole("button", { name: /^Running: Essay draft, .*over plan/ }).waitFor();
  await page.getByRole("button", { name: "Close details" }).click();
  await page.getByRole("complementary", { name: "Item details" }).waitFor({ state: "detached" });
  await page.mouse.move(0, 0);
}

/** Open Settings and one of its sections. */
async function openSettingsSection(page, name) {
  await page.getByRole("button", { name: "Settings" }).click();
  const nav = page.getByRole("navigation", { name: "Settings sections" });
  await nav.waitFor();
  await nav.getByRole("button", { name }).click();
}

/**
 * Open the palette and type a date, so that its "Go to" row shows.
 *
 * @param {import("playwright").Page} page
 */
async function openPaletteWithDate(page) {
  await page.keyboard.press("Meta+k");
  await page.getByRole("combobox", { name: "Search" }).fill("dec 3");
  await page.getByRole("option", { name: "Go to Thu, Dec 3, 2026" }).waitFor();
}

/**
 * @typedef {object} Scenario
 * @property {string} name File name stem, e.g. `week` gives `week-light.png`.
 * @property {{ width: number, height: number }} viewport
 * @property {(page: import("playwright").Page) => Promise<void>} run Steps from the freshly loaded demo to the state to capture.
 */

/**
 * Book Tuesday 13 October for ten hours (a day that already has logged sleep),
 * so the sleep plugin warns about it, and open the month view.
 *
 * @param {import("playwright").Page} page
 */
async function openMonthWithSleepAndWarning(page) {
  await page.evaluate(() =>
    // @ts-ignore the demo boot puts its api on the window
    window.__diurnaDemoApi.createItem({ type_id: "core/event", title: "Offsite", date: "2026-10-13", start_min: 420, dur_min: 600 }),
  );
  await page.getByRole("radio", { name: "Month" }).click();
  await page.getByRole("region", { name: "Month view" }).waitFor();
  await page.locator('[data-date="2026-10-13"] .mo-warn').waitFor();
}

/**
 * Log Friday's night, planned for exactly midnight (the sample's 12am bedtime), with a real bedtime of 12am
 * too, and come back to the week view so the grid shows it.
 *
 * @param {import("playwright").Page} page
 */
export async function logMidnightNight(page) {
  await page.evaluate(() =>
    // @ts-ignore the demo boot puts its api on the window
    window.__diurnaDemoApi.acceptProposal("core-sleep", "sleep:2026-10-16", { start: 1440, end: 1950 }),
  );
  // The grid reads the range again when the view changes.
  await page.getByRole("radio", { name: "Month" }).click();
  await page.getByRole("region", { name: "Month view" }).waitFor();
  await page.getByRole("radio", { name: "Week" }).click();
  await page.locator(".wk-sleep-logged--wake").first().waitFor();
}

/**
 * Every view the design review looks at, in the order they are taken.
 *
 * @type {readonly Scenario[]}
 */
export const SCENARIOS = [
  // The start state: no steps.
  { name: "week", viewport: DESKTOP, run: async () => {} },
  {
    // A drag on an empty slot of Wednesday (D103), released: the selected range under the dashed preview of the line it filled.
    name: "week-drag-create",
    viewport: DESKTOP,
    run: dragCreate,
  },
  {
    // The same on a phone, in the day view.
    name: "day-drag-create-narrow",
    viewport: NARROW,
    run: dragCreate,
  },
  {
    // The grid scrolled to the night hours (D53): midnight at the top, with last night's sleep drawn from 0:00 on the Wednesday column.
    name: "week-night",
    viewport: DESKTOP,
    run: async (page) => {
      await scrollGridToHour(page, 0);
    },
  },
  {
    // A short window scrolled to the end of the grid (D53): the evening, midnight and the first hour of the next day, with the nights' bed times at the bottom.
    name: "week-late",
    viewport: { width: 1440, height: 640 },
    run: async (page) => {
      await scrollGridToHour(page, 25);
    },
  },
  {
    // Friday's night logged from exactly 12am: the bed rule and "bed 12am" at the bottom of Friday's column, nothing else.
    name: "week-midnight-bed",
    viewport: { width: 1440, height: 640 },
    run: async (page) => {
      await logMidnightNight(page);
      await scrollGridToHour(page, 25);
    },
  },
  {
    // The same night in Saturday's column: its logged fill from the top to the wake rule and "wake 8:30am", no bed rule.
    name: "week-midnight-wake",
    viewport: { width: 1440, height: 640 },
    run: async (page) => {
      await logMidnightNight(page);
      await scrollGridToHour(page, 0);
    },
  },
  {
    // The smallest hour (28px, D94): the toolbar's zoom buttons, the week at a glance.
    name: "week-zoom-compact",
    viewport: DESKTOP,
    run: async (page) => {
      await page.keyboard.press("-");
      await page.mouse.move(0, 0);
    },
  },
  {
    // A tall hour (48px, D94): the same week with room for the boxes' second lines.
    name: "week-zoom-tall",
    viewport: DESKTOP,
    run: async (page) => {
      await page.keyboard.press("=");
      await page.mouse.move(0, 0);
    },
  },
  {
    // The tallest hour in the phone window, which shows the day view.
    name: "day-zoom-tall-narrow",
    viewport: NARROW,
    run: async (page) => {
      await page.keyboard.press("=");
      await page.keyboard.press("=");
      await page.mouse.move(0, 0);
    },
  },
  {
    // The smallest hour in the phone window.
    name: "day-zoom-compact-narrow",
    viewport: NARROW,
    run: async (page) => {
      await page.keyboard.press("-");
      await page.mouse.move(0, 0);
    },
  },
  {
    // Settings → General: the theme, the day's first and last hour and the todo threshold.
    name: "settings-hours",
    viewport: DESKTOP,
    run: async (page) => {
      await openSettingsSection(page, "General");
      await page.getByLabel("Day starts at").selectOption("7");
      await page.getByLabel("Day ends at").selectOption("22");
      await page.mouse.move(0, 0);
    },
  },
  {
    // Today's column alone.
    name: "day",
    viewport: DESKTOP,
    run: async (page) => {
      await page.getByRole("radio", { name: "Day" }).click();
      // The other days' columns are gone; only today's remains.
      await page.locator('.wk-col[data-date="2026-10-13"]').waitFor({ state: "detached" });
      await page.locator('.wk-col[data-date="2026-10-14"]').waitFor();
    },
  },
  {
    // A day picked from the header strip: its header carries the selected underline.
    name: "day-pick",
    viewport: DESKTOP,
    run: async (page) => {
      await page.getByRole("radio", { name: "Day" }).click();
      await page.getByRole("button", { name: "Friday, October 16" }).click();
      await page.locator('.wk-col[data-date="2026-10-16"]').waitFor();
      // Move the pointer off the header so the shot shows the resting state, not the hover tint.
      await page.mouse.move(0, 0);
    },
  },
  {
    // Tuesday the 13th has logged sleep (7h 25m) and, with a ten-hour offsite added here, a day warning
    // (booked over eight hours): the header holds the number, the sleep and the dot.
    name: "month",
    viewport: DESKTOP,
    run: openMonthWithSleepAndWarning,
  },
  {
    // The same month in a phone-sized window: dots instead of text, the sleep figure hidden, the warning dot kept.
    name: "month-narrow",
    viewport: NARROW,
    run: openMonthWithSleepAndWarning,
  },
  {
    // Tuesday's Deep work: an actual (9:05 to 11:00) and three todos, one done.
    name: "detail",
    viewport: DESKTOP,
    run: async (page) => {
      await page.getByRole("button", { name: /^Deep work, Tue.*actual/ }).click();
      await page.getByText("Todos for this block").waitFor();
      // The overhead section (empty chain) has loaded.
      await page.getByRole("region", { name: /Overhead/ }).waitFor();
    },
  },
  {
    // Tuesday's easy run (2b): distance, pace, type and effort in the plan/actual grid, the overhead chain of core-overhead with presets.
    name: "detail-run",
    viewport: DESKTOP,
    run: async (page) => {
      await page.getByRole("button", { name: /^Easy run · 6 km, Tue/ }).click();
      await page.getByLabel("Distance, actual").waitFor();
      await page.getByRole("combobox", { name: "Apply preset" }).waitFor();
    },
  },
  {
    // Friday's Geometry Dash practice (contract 0.2): a table of runs in the row editor, multi-line notes, and the day warning on Thursday's and Saturday's headers.
    name: "detail-rows",
    // Tall enough for the panel's title and the whole table with its error, without scrolling the panel.
    viewport: { width: 1440, height: 1000 },
    run: async (page) => {
      await page.getByRole("button", { name: /^GD practice, Fri/ }).click();
      await page.getByRole("region", { name: "Runs" }).waitFor();
      await page.getByLabel("Runs row 1 Level", { exact: true }).waitFor();
      // A new row with a refused cell: the error is in the notes line under the row.
      await page.getByRole("region", { name: "Runs" }).getByRole("button", { name: "Add row" }).click();
      const end = page.getByLabel("Runs row 5 To", { exact: true });
      await end.fill("150");
      await end.press("Enter");
      await page.locator(".re-message").first().waitFor();
      await page.mouse.move(0, 0);
    },
  },
  {
    // The same panel at 1100px: it floats over the right edge of the calendar; the toolbar must not clip its buttons.
    name: "detail-run-1100",
    viewport: { width: 1100, height: 800 },
    run: async (page) => {
      await page.getByRole("button", { name: /^Easy run · 6 km, Tue/ }).click();
      await page.getByLabel("Distance, actual").waitFor();
    },
  },
  {
    // Ghost proposals (2c): dashed runs on the grid, the strip under the toolbar and the card of the first one, opened with G.
    name: "ghosts",
    viewport: DESKTOP,
    run: async (page) => {
      await page.getByRole("region", { name: "Proposals" }).waitFor();
      await page.keyboard.press("g");
      await page.getByRole("dialog").waitFor();
      // Move the pointer off the grid so the shot shows the resting state, not a hover.
      await page.mouse.move(0, 0);
    },
  },
  {
    // A night of sleep (D52): the card of tonight's standing night names it, and a start typed after midnight says which night it logs (last night is cleared first, so it is open).
    name: "night-card",
    viewport: DESKTOP,
    run: async (page) => {
      // Last night (Tuesday's) was logged in the demo; clear it so it is open, as it is for someone who has not logged it yet.
      await page.getByRole("button", { name: /^Sleep, Tue.*actual/ }).first().click();
      await page.getByRole("button", { name: "Clear actual" }).click();
      await page.getByRole("button", { name: "Close details" }).click();
      await page.getByRole("button", { name: /^Sleep, Wed.*proposed/ }).first().click();
      const card = page.getByRole("dialog");
      await card.waitFor();
      await card.getByLabel("Actual start").fill("02:00");
      await card.getByLabel("Actual end").fill("09:30");
      await card.getByText("Logs to the night of Tue 13").waitFor();
      await page.mouse.move(0, 0);
    },
  },
  {
    // Settings → Plugins (2e): the degraded Geometry Dash row with its notice, Running selected with its generated settings form.
    name: "settings",
    viewport: DESKTOP,
    run: async (page) => {
      await page.getByRole("button", { name: "Settings" }).click();
      await page.getByRole("navigation", { name: "Settings sections" }).waitFor();
      await page.getByRole("group", { name: "Geometry Dash problem" }).waitFor();
      await page.getByRole("button", { name: /^Running/ }).click();
      await page.getByLabel("Weekly increase").waitFor();
      // Move the pointer off the list so the shot shows the resting state, not a hover.
      await page.mouse.move(0, 0);
    },
  },
  {
    // Settings of a plugin on contract 0.2 kinds: times, chips, steps, declared defaults and Reset to default (two values are changed first).
    name: "settings-kinds",
    viewport: { width: 1440, height: 1100 },
    run: async (page) => {
      await page.getByRole("button", { name: "Settings" }).click();
      await page.getByRole("navigation", { name: "Settings sections" }).waitFor();
      await page.getByRole("button", { name: /^Geometry Dash/ }).click();
      const start = page.getByLabel("Practice from");
      await start.fill("19:30");
      await start.press("Enter");
      const quiet = page.getByLabel("Quiet time before bedtime");
      await quiet.fill("90");
      await quiet.press("Enter");
      await page.getByRole("button", { name: "Reset Quiet time before bedtime to default" }).waitFor();
      await page.mouse.move(0, 0);
    },
  },
  {
    // Settings of a plugin with a collection: the levels by title, one of them open for editing (entry picker not needed here), the ref setting above.
    name: "settings-collection",
    viewport: { width: 1440, height: 1100 },
    run: async (page) => {
      await page.getByRole("button", { name: "Settings" }).click();
      await page.getByRole("navigation", { name: "Settings sections" }).waitFor();
      await page.getByRole("button", { name: /^Geometry Dash/ }).click();
      const levels = page.getByRole("region", { name: "Levels collection" });
      await levels.getByRole("button", { name: "Deadlocked", exact: true }).click();
      await levels.getByRole("group", { name: "Edit entry" }).waitFor();
      await levels.scrollIntoViewIfNeeded();
      await page.mouse.move(0, 0);
    },
  },
  {
    // The `ref` setting of that plugin (the current level) with its picker open: a searchable list of the levels by title.
    name: "settings-ref-picker",
    viewport: { width: 1440, height: 1100 },
    run: async (page) => {
      await page.getByRole("button", { name: "Settings" }).click();
      await page.getByRole("navigation", { name: "Settings sections" }).waitFor();
      await page.getByRole("button", { name: /^Geometry Dash/ }).click();
      const picker = page.getByRole("button", { name: "Current level" });
      await picker.click();
      await page.getByRole("combobox", { name: "Search Current level" }).fill("o");
      await page.getByRole("option", { name: "Bloodbath" }).waitFor();
      await picker.scrollIntoViewIfNeeded();
      await page.mouse.move(0, 0);
    },
  },
  {
    // The detail panel of a GD practice: its planned level is a `ref`, shown by the level's title with the picker open.
    name: "detail-ref",
    viewport: DESKTOP,
    run: async (page) => {
      await page.getByRole("button", { name: /^GD practice, Fri/ }).click();
      await page.getByRole("region", { name: "Runs" }).waitFor();
      const picker = page.getByRole("button", { name: "Level, plan" });
      await picker.click();
      await page.getByRole("option", { name: "Deadlocked" }).waitFor();
      await page.mouse.move(0, 0);
    },
  },
  {
    // The same picker with a title that is not in the list typed in: "Add “Acu”" opens the entry form with the name filled in (M4-04c).
    name: "detail-ref-add",
    viewport: { width: 1440, height: 1000 },
    run: async (page) => {
      await page.getByRole("button", { name: /^GD practice, Fri/ }).click();
      await page.getByRole("region", { name: "Runs" }).waitFor();
      await page.getByRole("button", { name: "Level, plan" }).click();
      await page.getByRole("combobox", { name: "Search Level, plan" }).fill("Acu");
      await page.getByRole("option", { name: "Add “Acu”" }).click();
      await page.getByRole("group", { name: "New entry" }).waitFor();
      await page.mouse.move(0, 0);
    },
  },
  {
    // Settings → Overhead: the presets as a table of rows, with a step list in the Before and After cells.
    name: "settings-presets",
    viewport: { width: 1440, height: 1100 },
    run: async (page) => {
      await page.getByRole("button", { name: "Settings" }).click();
      await page.getByRole("navigation", { name: "Settings sections" }).waitFor();
      await page.getByRole("button", { name: /^Overhead/ }).click();
      await page.getByLabel("Presets row 1 Name").waitFor();
      await page.mouse.move(0, 0);
    },
  },
  {
    // Settings → General (theme), Keyboard and Data and backup.
    name: "settings-general",
    viewport: DESKTOP,
    run: async (page) => {
      await openSettingsSection(page, "General");
      await page.getByRole("radiogroup", { name: "Theme" }).waitFor();
      await page.mouse.move(0, 0);
    },
  },
  {
    name: "settings-keyboard",
    viewport: DESKTOP,
    run: async (page) => {
      await openSettingsSection(page, "Keyboard");
      await page.getByRole("heading", { name: "Proposals" }).waitFor();
      await page.mouse.move(0, 0);
    },
  },
  {
    // Data and backup after a backup to the offered path.
    name: "settings-backup",
    viewport: DESKTOP,
    run: async (page) => {
      await openSettingsSection(page, "Data and backup");
      await page.getByRole("button", { name: "Back up now" }).click();
      await page.getByRole("status").waitFor();
      await page.mouse.move(0, 0);
    },
  },
  {
    // The daily backup switched off: the keep-count field is disabled and says why (D119).
    name: "settings-backup-daily-off",
    viewport: DESKTOP,
    run: async (page) => {
      await openSettingsSection(page, "Data and backup");
      await page.getByRole("switch", { name: "Daily backup" }).locator("xpath=ancestor::label").click();
      await page.getByText("The daily backup is off").waitFor();
      await page.mouse.move(0, 0);
    },
  },
  {
    // The app log block (D120), scrolled into view.
    name: "settings-backup-log",
    viewport: DESKTOP,
    run: async (page) => {
      await openSettingsSection(page, "Data and backup");
      await page.getByRole("log", { name: "App log" }).scrollIntoViewIfNeeded();
      await page.mouse.move(0, 0);
    },
  },
  {
    name: "settings-backup-daily-off-narrow",
    viewport: NARROW,
    run: async (page) => {
      await openSettingsSection(page, "Data and backup");
      await page.getByRole("switch", { name: "Daily backup" }).locator("xpath=ancestor::label").click();
      await page.getByText("The daily backup is off").scrollIntoViewIfNeeded();
      await page.mouse.move(0, 0);
    },
  },
  {
    name: "settings-backup-log-narrow",
    viewport: NARROW,
    run: async (page) => {
      await openSettingsSection(page, "Data and backup");
      await page.getByRole("log", { name: "App log" }).scrollIntoViewIfNeeded();
      await page.mouse.move(0, 0);
    },
  },
  {
    // Settings opened over the detail sheet of a narrow-but-not-phone window (<= 1180px): the sheet must not paint over it.
    name: "settings-sheet",
    viewport: { width: 1100, height: 800 },
    run: async (page) => {
      await page.getByRole("button", { name: /^Deep work, Tue.*actual/ }).click();
      await page.getByText("Todos for this block").waitFor();
      await page.keyboard.press(",");
      await page.getByRole("navigation", { name: "Settings sections" }).waitFor();
      await page.mouse.move(0, 0);
    },
  },
  {
    // Settings opened over the todo drawer of a ~700px window: neither the drawer nor its scrim may paint over it; the layout stacks.
    name: "settings-drawer",
    viewport: { width: 700, height: 800 },
    run: async (page) => {
      await page.locator(".toolbar-todos").click();
      await page.locator(".sidebar.open").waitFor();
      await page.keyboard.press(",");
      await page.getByRole("navigation", { name: "Settings sections" }).waitFor();
      await page.mouse.move(0, 0);
    },
  },
  {
    // Search ("deep") over item titles, notes and todos: the blocks with an actual have a solid glyph, the open ones an outline.
    name: "palette",
    viewport: DESKTOP,
    run: async (page) => {
      await page.keyboard.press("Meta+k");
      const input = page.getByRole("combobox", { name: "Search" });
      await input.fill("deep");
      await page.getByRole("option").first().waitFor();
      await page.locator(".palette-glyph-actual").first().waitFor();
      await page.locator(".palette-glyph:not(.palette-glyph-actual):not(.palette-glyph-todo)").first().waitFor();
    },
  },
  {
    // A capped answer (D128): 230 todos match "bill", the palette shows the first 200 and, muted after them, "30 more — keep typing".
    name: "palette-capped",
    viewport: DESKTOP,
    run: async (page) => {
      await page.evaluate(async () => {
        // @ts-ignore the demo boot puts its api on the window
        for (let i = 0; i < 230; i++) await window.__diurnaDemoApi.addTodo(`Pay bill ${i}`);
      });
      await page.keyboard.press("Meta+k");
      await page.getByRole("combobox", { name: "Search" }).fill("bill");
      await page.getByText("30 more — keep typing").waitFor();
      // The line is the end of the list, which the body scrolls: bring it into view.
      await page.getByText("30 more — keep typing").scrollIntoViewIfNeeded();
    },
  },
  {
    // A date typed into the palette ("dec 3"): the "Go to Thu, Dec 3, 2026" row first and active, with ↵.
    name: "palette-jump",
    viewport: DESKTOP,
    run: openPaletteWithDate,
  },
  {
    // The same row in a phone-sized window.
    name: "palette-jump-narrow",
    viewport: NARROW,
    run: openPaletteWithDate,
  },
  {
    // Proposals match too (D114): "tempo" finds the stored Tempo run and, after it, the Running plugin's ghost, with the dashed glyph and "Proposal · Fri 7:30am"; the arrows are on the ghost.
    name: "palette-proposals",
    viewport: DESKTOP,
    run: async (page) => {
      await page.keyboard.press("Meta+k");
      await page.getByRole("combobox", { name: "Search" }).fill("tempo");
      await page.getByRole("option", { name: /^Tempo run · 7 km/ }).waitFor();
      await page.keyboard.press("ArrowDown");
      await page.getByRole("option", { name: /Proposal/ }).waitFor();
    },
  },
  {
    // Places to go to (D115): "week" finds the item and todo, then a "Go to" row with its key cap; the row is active.
    name: "palette-places",
    viewport: DESKTOP,
    run: async (page) => {
      await page.keyboard.press("Meta+k");
      await page.getByRole("combobox", { name: "Search" }).fill("week");
      await page.getByRole("option", { name: /^Weekly review/ }).waitFor();
      await page.keyboard.press("ArrowDown");
      await page.keyboard.press("ArrowDown");
      await page.getByRole("option", { name: "Week view" }).waitFor();
    },
  },
  {
    // The palette with plugin commands (2d): Geometry Dash is retried (the demo starts it paused), Friday's practice is selected, "level" finds two
    // of its commands (the migration, then "Make this the current level") and the second one shows the plugin's summary on its row.
    name: "palette-commands",
    viewport: DESKTOP,
    run: async (page) => {
      await openSettingsSection(page, "Plugins");
      await page.getByRole("button", { name: /^Geometry Dash/ }).click();
      await page.getByRole("button", { name: "Retry now" }).click();
      await page.keyboard.press("Escape");
      await page.getByRole("button", { name: /^GD practice, Fri/ }).click();
      await page.getByRole("complementary", { name: "Item details" }).waitFor();
      await page.keyboard.press("Meta+k");
      await page.getByRole("combobox", { name: "Search" }).fill("level");
      await page.getByRole("option", { name: "Geometry Dash: Make this the current level" }).waitFor();
      await page.keyboard.press("ArrowDown");
      await page.locator(".palette-summary", { hasText: "Make Sonic Wave the current level" }).waitFor();
    },
  },
  {
    // The sample's three-level todo tree in the inbox: due date, priority and estimate chips, the guess against the parts, and the subtasks done.
    name: "todo-tree",
    viewport: DESKTOP,
    run: async (page) => {
      await todoRow(page, "Intro and summary").waitFor();
      await todoRow(page, "Write the quarterly report").scrollIntoViewIfNeeded();
    },
  },
  {
    // A row's tools in the 248px sidebar: Edit, outdent ⇤, indent ⇥, × and + subtask (wrapped to a second line) over the right of a short nested row, shown while it is hovered; the start of the text stays readable.
    name: "todo-tools",
    viewport: DESKTOP,
    run: async (page) => {
      const row = todoRow(page, "Results");
      await row.scrollIntoViewIfNeeded();
      await row.locator(".todo-main").first().hover();
      await row.getByRole("button", { name: "Indent Results" }).waitFor();
    },
  },
  {
    // The task editor, opened in place on a subtask.
    name: "todo-editor",
    viewport: DESKTOP,
    run: async (page) => {
      const row = todoRow(page, "Draft the sections");
      await row.scrollIntoViewIfNeeded();
      // The row's tools show on hover (or focus).
      await row.locator(".todo-main").first().hover();
      await row.getByRole("button", { name: "Edit Draft the sections" }).click();
      await page.getByRole("group", { name: "Edit Draft the sections" }).waitFor();
    },
  },
  {
    // The fill (D59) in the sidebar: tentative blocks with ✓ and ×, "Plan all (n)" beside Inbox, the chips that say why a leaf is not planned, and the "Doesn't fit" notice.
    name: "todo-fill",
    viewport: { width: 1440, height: 1500 },
    run: async (page) => {
      await page.getByRole("button", { name: "Plan all (5)" }).waitFor();
      // The quarterly report's tree is shown by "todo-tree"; collapsed, the whole fill fits one screen.
      await page.getByRole("button", { name: "Collapse Write the quarterly report" }).click();
      await page.getByRole("region", { name: "Doesn't fit" }).scrollIntoViewIfNeeded();
      await page.mouse.move(0, 0);
    },
  },
  {
    // Thursday's Deep work, open for todos: "2 of 5 done"-style header, the switch, and the dashed Proposed rows.
    name: "detail-fill",
    viewport: { width: 1440, height: 1100 },
    run: async (page) => {
      await page.getByRole("button", { name: /^Deep work, Thu/ }).click();
      await page.getByRole("switch", { name: "Fill this block with todos" }).waitFor();
      await page.getByRole("list", { name: "Proposed todos" }).scrollIntoViewIfNeeded();
      await page.mouse.move(0, 0);
    },
  },
  {
    // The command list (D65): a slash in the command line lists the commands with their colour, description and plugin.
    name: "command-list",
    viewport: DESKTOP,
    run: async (page) => {
      const line = page.getByRole("combobox", { name: "Quick add" });
      await line.click();
      await line.pressSequentially("/");
      await page.getByRole("listbox", { name: "Commands" }).waitFor();
      await page.mouse.move(0, 0);
    },
  },
  {
    // The type chip at the start of the summary, with the dashed preview of the night on the grid.
    name: "type-chip",
    viewport: DESKTOP,
    run: async (page) => {
      const line = page.getByRole("combobox", { name: "Quick add" });
      await line.click();
      await line.pressSequentially("/sleep 11:30pm 7am");
      await page.getByRole("button", { name: "Type: Sleep" }).waitFor();
      await page.mouse.move(0, 0);
    },
  },
  {
    // The type picker opened from the chip with Alt+Down.
    name: "type-picker",
    viewport: DESKTOP,
    run: async (page) => {
      const line = page.getByRole("combobox", { name: "Quick add" });
      await line.click();
      await line.pressSequentially("/block essay 9-11am");
      await page.getByRole("button", { name: "Type: Task block" }).waitFor();
      await line.press("Alt+ArrowDown");
      await page.getByRole("listbox", { name: "Item type" }).waitFor();
      await page.mouse.move(0, 0);
    },
  },
  {
    // The detail panel's Type chip (D65) on Tuesday's easy run, a plugin type, with the picker open under it.
    name: "detail-type-picker",
    viewport: DESKTOP,
    run: async (page) => {
      await page.getByRole("button", { name: /^Easy run · 6 km, Tue/ }).click();
      await page.getByLabel("Distance, actual").waitFor();
      await page.getByRole("button", { name: "Type: Run" }).click();
      await page.getByRole("listbox", { name: "Item type" }).waitFor();
      await page.mouse.move(0, 0);
    },
  },
  {
    // The running-timer pill past its planned end (2:10pm; it is 2:20pm): danger tone and "+10m over".
    name: "timer-over",
    viewport: DESKTOP,
    run: overrunEssay,
  },
  {
    // The pill in a phone-sized window: dot, time and Stop (the title is in its accessible name).
    name: "timer-narrow",
    viewport: NARROW,
    run: async () => {},
  },
  {
    // The overrun pill in a phone-sized window: "+10m" after the time.
    name: "timer-over-narrow",
    viewport: NARROW,
    run: overrunEssay,
  },
  {
    // The todo sidebar, opened as a drawer on a narrow screen.
    name: "drawer",
    viewport: NARROW,
    run: async (page) => {
      await page.locator(".toolbar-todos").click();
      await page.locator(".sidebar.open").waitFor();
    },
  },
];

/** Themes each scenario is taken in. */
export const THEMES = /** @type {const} */ (["light", "dark"]);
