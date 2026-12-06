/**
 * Real-browser layout checks that jsdom cannot make: in every view, window
 * size and theme, nothing is cut off by the window's edge (the grid and the
 * panels scroll inside it; the body itself never scrolls), the quick-add line
 * stays inside the window, and the app's background follows the theme. Each case also leaves
 * a screenshot in `e2e-output/` for review against the design.
 */
import type { Page } from "playwright";
import { expect } from "vitest";
import { DESKTOP, LAPTOP, PHONE, TABLET, THEMES, type Viewport, flow, quickAdd, snap, useBrowser } from "./harness";

useBrowser();

/** The views, by the key that switches to each. */
const VIEWS = [
  { name: "week", key: "w" },
  { name: "day", key: "d" },
  { name: "month", key: "m" },
] as const;

const VIEWPORTS: readonly Viewport[] = [DESKTOP, LAPTOP, TABLET, PHONE];

/**
 * Elements whose box crosses the window's right or bottom edge and that no
 * scrolling or clipping ancestor contains, as `tag.class` names. The body
 * clips (`overflow: hidden`), so these are cut off for the user.
 */
function cutOff(page: Page) {
  return page.evaluate(() => {
    const isContained = (element: Element) => {
      for (let parent = element.parentElement; parent !== null && parent !== document.body; parent = parent.parentElement) {
        const style = getComputedStyle(parent);
        if (style.overflowX !== "visible" || style.overflowY !== "visible") return true;
      }
      return false;
    };
    return [...document.querySelectorAll("body *")]
      .filter((element) => {
        const box = element.getBoundingClientRect();
        return box.width > 0 && (box.right > window.innerWidth + 0.5 || box.bottom > window.innerHeight + 0.5);
      })
      .filter((element) => getComputedStyle(element).position !== "fixed" && !isContained(element))
      .map((element) => `${element.tagName.toLowerCase()}.${[...element.classList].join(".")}`)
      .slice(0, 5);
  });
}

/** Whether a CSS colour is dark (relative luminance under one half). */
function isDark(color: string): boolean {
  const [r = 0, g = 0, b = 0] = (color.match(/\d+(\.\d+)?/g) ?? []).map(Number);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b < 128;
}

for (const viewport of VIEWPORTS) {
  // Below the laptop width the day view takes the week's place (the switch offers Day and Month).
  const views = viewport.width >= LAPTOP.width ? VIEWS : VIEWS.filter((view) => view.name !== "week");
  for (const theme of THEMES) {
    for (const view of views) {
      const label = `${view.name}-${viewport.width}x${viewport.height}-${theme}`;
      flow(
        `lays out the ${view.name} view at ${viewport.width}x${viewport.height} in ${theme}`,
        async (page) => {
          await page.keyboard.press(view.key);
          await page.getByRole("radio", { name: new RegExp(`^${view.name}`, "i"), checked: true }).waitFor();

          expect(await cutOff(page), "these cross the window's edge and are cut off").toEqual([]);

          const line = await quickAdd(page).boundingBox();
          expect(line, "the quick-add line is shown").not.toBeNull();
          if (line !== null) {
            expect(line.x + line.width).toBeLessThanOrEqual(viewport.width);
            expect(line.y + line.height).toBeLessThanOrEqual(viewport.height);
          }

          const background = await page.locator(".app").evaluate((app) => getComputedStyle(app).backgroundColor);
          expect(isDark(background), `background ${background} in ${theme}`).toBe(theme === "dark");

          await snap(page, `layout-${label}`);
        },
        { viewport, theme },
      );
    }
  }
}

/**
 * The title and second line of every item or ghost box that a danger hatch
 * (`.wk-conflict`) crosses, as `text @ background`: with no backing of their
 * own they are drawn straight over the stripes.
 */
function textOverHatch(page: Page) {
  return page.evaluate(() => {
    const hatches = [...document.querySelectorAll(".wk-conflict")].map((hatch) => hatch.getBoundingClientRect());
    const crosses = (box: DOMRect) =>
      hatches.some((hatch) => box.left < hatch.right && hatch.left < box.right && box.top < hatch.bottom && hatch.top < box.bottom);
    return [...document.querySelectorAll(".wk-item .wk-title, .wk-item .wk-sub, .wk-ghost .wk-title, .wk-ghost .wk-sub")]
      .filter((text) => text.getBoundingClientRect().width > 0 && crosses(text.getBoundingClientRect()))
      .filter((text) => /^rgba\(.*, 0\)$|^transparent$/.test(getComputedStyle(text).backgroundColor))
      .map((text) => `${text.textContent} @ ${getComputedStyle(text).backgroundColor}`);
  });
}

for (const theme of THEMES) {
  flow(
    `puts the text of an item that cuts into sleep on the paper, clear of the danger hatch, in ${theme}`,
    async (page) => {
      expect(await page.locator(".wk-conflict").count(), "the demo week has items that cut into sleep").toBeGreaterThan(0);
      expect(await textOverHatch(page), "these texts are drawn straight over the hatch").toEqual([]);
    },
    { theme },
  );
}

for (const viewport of [DESKTOP, PHONE]) {
  for (const theme of THEMES) {
    flow(
      `keeps the focus ring of the command line off the edges of its row at ${viewport.width}px in ${theme}`,
      async (page) => {
        await quickAdd(page).click();
        expect(await quickAdd(page).evaluate((input) => input === document.activeElement), "the line has focus").toBe(true);
        const [input, line] = await Promise.all([quickAdd(page).boundingBox(), page.locator(".cmdline").boundingBox()]);
        expect(input, "the input is shown").not.toBeNull();
        expect(line, "the command line is shown").not.toBeNull();
        if (input !== null && line !== null) {
          // The ring is drawn 2px outside the input's box.
          expect(input.y - line.y, "the ring would touch the line's top border").toBeGreaterThanOrEqual(4);
          expect(line.y + line.height - (input.y + input.height), "the ring would touch the window's bottom edge").toBeGreaterThanOrEqual(4);
        }
        const ring = await quickAdd(page).evaluate((input) => {
          const style = getComputedStyle(input);
          return { style: style.outlineStyle, width: parseFloat(style.outlineWidth) };
        });
        expect(ring.style, "a focus indicator stays").not.toBe("none");
        expect(ring.width).toBeGreaterThan(0);
        await snap(page, `cmdline-focus-${viewport.width}-${theme}`);
      },
      { viewport, theme },
    );
  }
}
