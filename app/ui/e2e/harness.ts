/**
 * The browser flow tests' harness: one headless browser per test file
 * ({@link useBrowser}), a fresh demo page per flow ({@link flow}), review
 * screenshots ({@link snap}) and the viewports the design is checked at.
 *
 * Every flow starts from the freshly loaded demo (Wednesday 14 October 2026,
 * 2:20pm, week view) and fails if the page logs an error or throws. A failed
 * flow leaves a screenshot in `e2e-output/failed/`.
 *
 * @module
 */
import type { Browser, Page } from "playwright";
import { afterAll, beforeAll, expect, inject, test } from "vitest";
import { collectProblems, newDemoContext, openDemo } from "../scripts/shots/demoPage.mjs";
import { launchBrowser } from "../scripts/shots/launch.mjs";
import { OUTPUT_DIR } from "./output.mjs";

/** A browser window size in CSS pixels. */
export interface Viewport {
  width: number;
  height: number;
}

/** The design's desktop window. */
export const DESKTOP: Viewport = { width: 1440, height: 900 };

/** A small laptop window: the sidebar still shows, the grid is tighter. */
export const LAPTOP: Viewport = { width: 1100, height: 800 };

/** A tablet-sized window, where the sidebar becomes a drawer. */
export const TABLET: Viewport = { width: 700, height: 800 };

/** A phone-sized window. */
export const PHONE: Viewport = { width: 375, height: 812 };

/** The colour themes every view is checked in. */
export const THEMES = ["light", "dark"] as const;

/** One of {@link THEMES}. */
export type Theme = (typeof THEMES)[number];

/** How a flow's page is set up. */
export interface FlowOptions {
  /** The window size; {@link DESKTOP} when left out. */
  viewport?: Viewport;
  /** The colour theme; light when left out. */
  theme?: Theme;
}

let browser: Browser | undefined;

/** Launch the browser before this file's flows and close it after them. Call once per file. */
export function useBrowser(): void {
  beforeAll(async () => {
    browser = await launchBrowser();
  });
  afterAll(async () => {
    await browser?.close();
    browser = undefined;
  });
}

/** A file-system-safe name for a flow's failure shot. */
function slug(name: string): string {
  return name
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "");
}

/**
 * Declare a flow: a test that opens the demo in a new browser context, runs
 * `steps` on the page, and then requires that the page reported no errors.
 *
 * @param name What the user does and sees, as a test name.
 * @param steps The interaction and its assertions.
 * @param options The window size and theme.
 */
export function flow(name: string, steps: (page: Page) => Promise<void>, options: FlowOptions = {}): void {
  test(name, async () => {
    if (browser === undefined) throw new Error("call useBrowser() in this file first");
    const theme = options.theme ?? "light";
    const context = await newDemoContext(browser, options.viewport ?? DESKTOP, theme);
    const page = await context.newPage();
    const problems = collectProblems(page);
    try {
      await openDemo(page, inject("baseUrl"), theme);
      await steps(page);
      expect(problems, "the page reported errors").toEqual([]);
    } catch (error) {
      await page.screenshot({ path: `${OUTPUT_DIR}failed/${slug(name)}.png` }).catch(() => undefined);
      throw error;
    } finally {
      await context.close();
    }
  });
}

/**
 * Save a screenshot of the page as `e2e-output/<name>.png`, for review against
 * the design (`/ui-check`). Waits for the fonts so the text is final.
 *
 * @param page The page to capture.
 * @param name The file name stem.
 */
export async function snap(page: Page, name: string): Promise<void> {
  await page.evaluate(() => document.fonts.ready);
  await page.screenshot({ path: `${OUTPUT_DIR}${name}.png`, animations: "disabled" });
}

/** The quick-add line at the bottom of the window. */
export function quickAdd(page: Page) {
  return page.getByRole("combobox", { name: "Quick add" });
}

/**
 * Type `text` into the quick-add line and submit it. Focus stays in the line;
 * press Escape once the result shows to leave it, so the app's single-key
 * shortcuts and Ctrl+Z work again.
 *
 * @param page The demo page.
 * @param text What the user types, e.g. `Haircut thu 4pm 1h`.
 */
export async function addWithQuickAdd(page: Page, text: string): Promise<void> {
  const line = quickAdd(page);
  await line.click();
  await line.pressSequentially(text);
  await line.press("Enter");
}

/** The view title in the toolbar, e.g. `Oct 12 – 18, 2026`. */
export function viewTitle(page: Page) {
  return page.getByRole("heading", { level: 1 });
}
