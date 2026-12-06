/**
 * Real-browser checks of the visual details a design-fidelity audit found: what
 * is measurable (a border style, a row count, an overlap, a padding, a contrast
 * ratio) is asserted here, so that it does not come back unnoticed. Each case
 * leaves a screenshot in `e2e-output/` for review.
 */
import type { Locator, Page } from "playwright";
import { expect } from "vitest";
import { logMidnightNight, overrunEssay, scrollGridToHour } from "../scripts/shots/scenarios.mjs";
import { DESKTOP, LAPTOP, PHONE, THEMES, backdropOf, contrastRatio, flow, overlaps, snap, useBrowser } from "./harness";

useBrowser();

/** Open Settings and the section called `name`. */
async function openSettingsSection(page: Page, name: string): Promise<void> {
  await page.keyboard.press(",");
  await page.getByRole("navigation", { name: "Settings sections" }).getByRole("button", { name }).click();
}

/** The scrolling width of a text that is cut off (it has an ellipsis), so it is not whole. */
function isTruncated(element: Locator): Promise<boolean> {
  return element.evaluate((node) => node.scrollWidth > node.clientWidth + 0.5);
}

for (const theme of THEMES) {
  // Dashed means a proposal; an empty actual cell is a plain outline.
  flow(
    `draws an empty actual cell with a solid border, not a dashed one, in ${theme}`,
    async (page) => {
      await page.getByRole("button", { name: /^Dentist, Thu/ }).click();
      await page.getByRole("complementary", { name: "Item details" }).waitFor();
      const empty = page.locator(".pa-none").first();
      await empty.waitFor();
      expect(await empty.evaluate((cell) => getComputedStyle(cell).borderTopStyle), "dashed means a proposal").toBe("solid");
      await snap(page, `detail-empty-actual-${theme}`);
    },
    { theme },
  );

  // The plugin's settings in two columns: the inputs of a row line up even when a label wraps, and the hints hang close under them.
  flow(
    `lines up the inputs of the plugin settings in a row and keeps their hints close in ${theme}`,
    async (page) => {
      await openSettingsSection(page, "Plugins");
      await page.getByRole("button", { name: /^Running/ }).click();
      const warmup = page.getByLabel("Warm-up on proposed runs");
      const cooldown = page.getByLabel("Cool-down on proposed runs");
      await cooldown.waitFor();
      const [first, second] = await Promise.all([warmup.boundingBox(), cooldown.boundingBox()]);
      expect(first, "the warm-up input is shown").not.toBeNull();
      expect(second, "the cool-down input is shown").not.toBeNull();
      expect(Math.abs((first?.y ?? 0) - (second?.y ?? 0)), "the inputs of one row sit at different heights").toBeLessThanOrEqual(0.5);

      // The label stays over its input, close to it (a one-line label beside a two-line one leaves at most a line between them).
      const label = page.locator("label.st-label", { hasText: "Cool-down on proposed runs" });
      const labelBox = await label.boundingBox();
      expect(Math.abs((labelBox?.x ?? 0) - (second?.x ?? 0)), "the label is not over its input").toBeLessThanOrEqual(1);
      expect((second?.y ?? 0) - ((labelBox?.y ?? 0) + (labelBox?.height ?? 0)), "the label is far from its input").toBeLessThanOrEqual(8);

      // Every setting: the lines under its input follow each other closely.
      const gaps = await page.locator(".st-form .st-setting-body").evaluateAll((bodies) =>
        bodies.flatMap((body) => {
          const lines = [...body.children].filter((child) => child.getBoundingClientRect().height > 0);
          return lines.slice(1).map((line, at) => {
            const above = lines[at]?.getBoundingClientRect();
            return line.getBoundingClientRect().top - (above?.bottom ?? 0);
          });
        }),
      );
      expect(gaps.length, "the form has settings with hints").toBeGreaterThan(0);
      for (const gap of gaps) expect(gap, "the hints are loosely spaced").toBeLessThanOrEqual(4.5);
      await snap(page, `settings-plugin-form-${theme}`);
    },
    { theme },
  );
}

for (const theme of THEMES) {
  // An overrunning timer must not push the toolbar to another row: the "+10m" stays, the elapsed time gives way.
  flow(
    `keeps the toolbar's rows at a phone's width when the timer overruns in ${theme}`,
    async (page) => {
      const bar = page.locator(".toolbar-bar");
      const before = (await bar.boundingBox())?.height ?? 0;
      expect(before, "the toolbar is shown").toBeGreaterThan(0);
      await overrunEssay(page);
      const pill = page.getByRole("button", { name: "Running: Essay draft, 18 minutes, 10 minutes over plan" });
      await pill.waitFor();
      expect(await pill.innerText(), "the overrun is still written").toContain("+10m");
      await page.getByRole("button", { name: "Close details" }).click().catch(() => undefined);
      await page.getByRole("complementary", { name: "Item details" }).waitFor({ state: "detached" });
      await snap(page, `toolbar-rows-over-phone-${theme}`);
      expect((await bar.boundingBox())?.height, "the toolbar grew a row").toBeCloseTo(before, 0);
      expect(await page.getByRole("button", { name: "Stop timer" }).isVisible(), "Stop is shown").toBe(true);
      await snap(page, `toolbar-rows-over-phone-${theme}`);
    },
    { viewport: PHONE, theme },
  );

  // The dots of the compact month start where the day numbers' text starts.
  flow(
    `starts the month's dots at the same inset as the day numbers on a phone in ${theme}`,
    async (page) => {
      await page.keyboard.press("m");
      await page.getByRole("radio", { name: /^month/i, checked: true }).waitFor();
      const insets = await page.locator(".mo-cell").evaluateAll((cells) => {
        const cell = cells.find((candidate) => candidate.querySelector(".mo-item") !== null && candidate.querySelector(".mo-num") !== null);
        const dot = cell?.querySelector(".mo-dot")?.getBoundingClientRect();
        const number = cell?.querySelector(".mo-num");
        if (!cell || !dot || !number) return null;
        const numberBox = number.getBoundingClientRect();
        const textLeft = numberBox.left + parseFloat(getComputedStyle(number).paddingLeft);
        return { dot: dot.left - cell.getBoundingClientRect().left, text: textLeft - cell.getBoundingClientRect().left };
      });
      expect(insets, "a day with items is shown").not.toBeNull();
      expect(Math.abs((insets?.dot ?? 0) - (insets?.text ?? 0)), "the dots and the numbers start at different insets").toBeLessThanOrEqual(1);
    },
    { viewport: PHONE, theme },
  );
}

for (const theme of THEMES) {
  for (const viewport of [DESKTOP, PHONE]) {
    flow(
      `shows the whole label of every Type choice of the Run panel, and the unselected effort steps at a readable contrast at ${viewport.width}px in ${theme}`,
      async (page) => {
        // The phone shows one day: step from Wednesday back to Tuesday.
        if (viewport.width === PHONE.width) await page.keyboard.press("ArrowLeft");
        await page.getByRole("button", { name: /^Easy run · 6 km, Tue/ }).click();
        await page.getByLabel("Distance, actual").waitFor();
        const types = page.getByRole("radiogroup", { name: /type/i }).first();
        await types.waitFor();
        const cut = await types.locator("button").evaluateAll((buttons) =>
          buttons.map((button) => [button.textContent ?? "", (button.querySelector("span") ?? button).scrollWidth > (button.querySelector("span") ?? button).clientWidth + 0.5] as const).filter(([, clipped]) => clipped).map(([label]) => label),
        );
        expect(cut, "these choices are cut short").toEqual([]);

        const step = page.getByRole("radiogroup", { name: /effort/i }).first().locator("button[aria-checked='false']:not([data-reached='true'])").last();
        await step.waitFor();
        const color = await step.evaluate((node) => getComputedStyle(node).color);
        const backdrop = await backdropOf(step);
        expect(contrastRatio(color, backdrop), `an unselected effort step is ${color} on ${backdrop}`).toBeGreaterThanOrEqual(4.5);
        await snap(page, `detail-type-effort-${viewport.width}-${theme}`);
      },
      { viewport, theme },
    );
  }
}

/**
 * The hour labels of the gutter that are shown but cut by the scrolling area's edge, or covered by the now chip, as text.
 * A label that is not drawn (`visibility: hidden`) is not a problem.
 */
function spoiledHourLabels(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const area = document.querySelector(".wk-scroll")?.getBoundingClientRect();
    const chip = document.querySelector(".wk-now-label")?.getBoundingClientRect();
    if (!area) return ["no scroll area"];
    return [...document.querySelectorAll<HTMLElement>(".wk-hour")]
      .filter((label) => getComputedStyle(label).visibility !== "hidden")
      .filter((label) => {
        const box = label.getBoundingClientRect();
        const cut = box.top < area.top - 0.5 && box.bottom > area.top + 0.5 || box.top < area.bottom - 0.5 && box.bottom > area.bottom + 0.5;
        const covered = chip !== undefined && box.left < chip.right && chip.left < box.right && box.top < chip.bottom && chip.top < box.bottom;
        return cut || covered;
      })
      .map((label) => label.textContent ?? "");
  });
}

for (const theme of THEMES) {
  for (const [viewport, key] of [
    [DESKTOP, "w"],
    [LAPTOP, "w"],
    [PHONE, "d"],
  ] as const) {
    flow(
      `draws no hour label under the now chip or half cut by the grid's edge at ${viewport.width}px in ${theme}`,
      async (page) => {
        await page.keyboard.press(key);
        await page.locator(".wk-now-label").waitFor();
        expect(await spoiledHourLabels(page), "these labels are covered or cut").toEqual([]);
        // The same when the grid is scrolled to other places, as the viewer does.
        for (const hour of [3.4, 9.5, 14, 20.25]) {
          await scrollGridToHour(page, hour);
          expect(await spoiledHourLabels(page), `these labels are covered or cut at hour ${hour}`).toEqual([]);
        }
        await scrollGridToHour(page, 12);
        await snap(page, `gutter-labels-${viewport.width}-${theme}`);
      },
      { viewport, theme },
    );
  }
}

for (const theme of THEMES) {
  // Friday's night is logged from midnight: its "bed 12am" label sits in the column where Friday's late call is drawn.
  flow(
    `draws the bed label above an item that reaches it, on a backing, in ${theme}`,
    async (page) => {
      await logMidnightNight(page);
      await scrollGridToHour(page, 25);
      const result = await page.evaluate(() => {
        const items = [...document.querySelectorAll(".wk-item")].map((item) => ({ box: item.getBoundingClientRect(), z: Number(getComputedStyle(item).zIndex) || 0 }));
        return [...document.querySelectorAll<HTMLElement>(".wk-sleep-label")].flatMap((label) => {
          const box = label.getBoundingClientRect();
          const style = getComputedStyle(label);
          return items
            .filter((item) => box.left < item.box.right && item.box.left < box.right && box.top < item.box.bottom && item.box.top < box.bottom)
            .map((item) => ({ text: label.textContent ?? "", z: Number(style.zIndex) || 0, itemZ: item.z, backing: style.backgroundColor }));
        });
      });
      expect(result.length, "a label shares its place with an item here").toBeGreaterThan(0);
      for (const overlap of result) {
        expect(overlap.z, `${overlap.text} is under the item`).toBeGreaterThan(overlap.itemZ);
        expect(overlap.backing, `${overlap.text} has no backing`).not.toMatch(/^rgba\(.*, 0\)$|^transparent$/);
      }
      await snap(page, `week-midnight-bed-${theme}`);
    },
    { viewport: { width: 1440, height: 640 }, theme },
  );

  // A deep todo's note wraps inside the sidebar's padding instead of running into its border.
  flow(
    `keeps every line of the sidebar's todo rows inside its padding in ${theme}`,
    async (page) => {
      const sidebar = page.locator(".sb-body");
      await sidebar.waitFor();
      await page.getByRole("checkbox", { name: "Collect the figures", exact: true }).scrollIntoViewIfNeeded();
      const over = await sidebar.evaluate((body) => {
        const box = body.getBoundingClientRect();
        const right = box.right - parseFloat(getComputedStyle(body).paddingRight) + 0.5;
        const lines = [...body.querySelectorAll(".todo-chips, .todo-meta, .todo-chip")];
        return lines.filter((line) => line.getBoundingClientRect().width > 0 && line.getBoundingClientRect().right > right).map((line) => line.textContent ?? "");
      });
      expect(over, "these run past the sidebar's right padding").toEqual([]);
      expect(await sidebar.evaluate((body) => body.scrollWidth <= body.clientWidth + 0.5), "the sidebar scrolls sideways").toBe(true);
      await snap(page, `todo-tree-padding-${theme}`);
    },
    { theme },
  );

  // The meta of a search row gives way before the title does, on a phone.
  flow(
    `shortens the date of a search row before its title on a phone in ${theme}`,
    async (page) => {
      await page.keyboard.press("Control+k");
      await page.getByRole("combobox", { name: "Search" }).fill("week");
      const row = page.getByRole("option", { name: /^Weekly review/ });
      await row.waitFor();
      expect(await isTruncated(row.locator(".palette-title")), "the title is shortened").toBe(false);
      const box = await row.boundingBox();
      const sub = await row.locator(".palette-sub").boundingBox();
      expect((sub?.x ?? 0) + (sub?.width ?? 0), "the date runs past its row").toBeLessThanOrEqual((box?.x ?? 0) + (box?.width ?? 0) + 0.5);
      await snap(page, `search-row-title-phone-${theme}`);
    },
    { viewport: PHONE, theme },
  );

  // The off switch must be seen: an outline at 3:1 against the card, and the state word at 4.5:1.
  for (const viewport of [DESKTOP, PHONE]) {
    flow(
      `shows the switch of Settings → Keyboard when it is off, at ${viewport.width}px in ${theme}`,
      async (page) => {
        await openSettingsSection(page, "Keyboard");
        const toggle = page.getByRole("switch", { name: "Single-key shortcuts" });
        await toggle.waitFor();
        await page.locator(".switch-field").filter({ has: toggle }).click();
        await expect.poll(() => toggle.isChecked()).toBe(false);
        await page.mouse.move(0, 0);
        const track = page.locator(".switch-field").filter({ has: toggle }).locator(".switch > span");
        const word = page.locator(".switch-field").filter({ has: toggle }).locator(".switch-text");
        const backdrop = await backdropOf(page.locator(".switch-field").filter({ has: toggle }));
        const edge = await track.evaluate((node) => {
          const style = getComputedStyle(node);
          // The visible edge of the track: its border, or the colour of an inset ring.
          const ring = style.boxShadow.match(/(rgba?\([^)]*\)|color\([^)]*\))/)?.[1];
          return style.borderTopWidth !== "0px" && style.borderTopStyle !== "none" ? style.borderTopColor : (ring ?? style.backgroundColor);
        });
        expect(contrastRatio(edge, backdrop), `the off track's edge is ${edge} on ${backdrop}`).toBeGreaterThanOrEqual(3);
        const color = await word.evaluate((node) => getComputedStyle(node).color);
        expect(contrastRatio(color, backdrop), `the state word is ${color} on ${backdrop}`).toBeGreaterThanOrEqual(4.5);
        await snap(page, `settings-switch-off-${viewport.width}-${theme}`);

        // On: the track is the ink, and the word reads as well.
        await page.locator(".switch-field").filter({ has: toggle }).click();
        await expect.poll(() => toggle.isChecked()).toBe(true);
        await page.mouse.move(0, 0);
        await expect
          .poll(async () => contrastRatio(await track.evaluate((node) => getComputedStyle(node).backgroundColor), backdrop), { message: "the on track is not seen" })
          .toBeGreaterThanOrEqual(3);
        expect(contrastRatio(await word.evaluate((node) => getComputedStyle(node).color), backdrop)).toBeGreaterThanOrEqual(4.5);
        expect(await overlaps(track, word), "the word is over the track").toBe(false);
      },
      { viewport, theme },
    );
  }
}
