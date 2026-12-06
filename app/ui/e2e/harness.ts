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
import type { Browser, Locator, Page } from "playwright";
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
  /** A touch screen (the page gets touch events, as on a tablet); a mouse only when left out. */
  touch?: boolean;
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
    const context = await newDemoContext(browser, options.viewport ?? DESKTOP, theme, options.touch ?? false);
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

/**
 * Whether the boxes of two elements share any area (touching edges do not
 * count). Both must be shown. For checks such as "the badge is not drawn under
 * the switch".
 *
 * @param first One element.
 * @param second The other.
 */
export async function overlaps(first: Locator, second: Locator): Promise<boolean> {
  const [a, b] = await Promise.all([first.boundingBox(), second.boundingBox()]);
  if (a === null || b === null) throw new Error("both elements must be shown to compare their boxes");
  return a.x < b.x + b.width - 0.5 && b.x < a.x + a.width - 0.5 && a.y < b.y + b.height - 0.5 && b.y < a.y + a.height - 0.5;
}

/**
 * Whether the element's text runs past its own box, so it is cut off with no
 * ellipsis (or overflows into its neighbour): its content is wider than the
 * box, and its style does not give it `text-overflow: ellipsis`.
 *
 * @param element The element to check.
 */
export function isClipped(element: Locator): Promise<boolean> {
  return element.evaluate((node) => {
    const style = getComputedStyle(node);
    const ellipsis = style.textOverflow === "ellipsis" && style.overflowX !== "visible";
    return node.scrollWidth > node.clientWidth + 0.5 && !ellipsis;
  });
}

/**
 * Require that a toast sits clear of the command line at the bottom of the
 * window (it hid the key hints on a desktop and the input on a phone). Waits
 * for the toast's slide-in to finish.
 *
 * @param page The demo page.
 * @param toast The toast to check.
 */
export async function expectAboveCommandLine(page: Page, toast: Locator): Promise<void> {
  await expect
    .poll(
      async () => {
        const [toastBox, line] = await Promise.all([toast.boundingBox(), page.locator(".cmdline").boundingBox()]);
        if (toastBox === null || line === null) return Number.POSITIVE_INFINITY;
        return toastBox.y + toastBox.height - line.y;
      },
      { message: "the toast covers the command line" },
    )
    .toBeLessThanOrEqual(0.5);
}

/** A colour as the browser reports it: channels 0 to 255, alpha 0 to 1. */
interface Rgba {
  r: number;
  g: number;
  b: number;
  a: number;
}

/**
 * Reads a computed CSS colour: `rgb()`, `rgba()` (commas or spaces, an optional
 * `/ alpha`), `color(srgb …)` or `transparent`. Any other colour space throws:
 * reading its numbers as sRGB would be a wrong answer that looks like a right
 * one.
 *
 * @param color The CSS colour text.
 */
export function parseColor(color: string): Rgba {
  const text = color.trim().toLowerCase();
  if (text === "transparent") return { r: 0, g: 0, b: 0, a: 0 };
  const rgb = /^rgba?\(([^)]*)\)$/.exec(text);
  const srgb = /^color\(\s*srgb\s+([^)]*)\)$/.exec(text);
  const body = rgb?.[1] ?? srgb?.[1];
  if (body === undefined) throw new Error(`cannot read the colour "${color}": only rgb(), rgba() and color(srgb …) are supported`);
  const [channelText = "", slashAlpha] = body.split("/").map((part) => part.trim());
  const parts = channelText.split(/[\s,]+/).filter((part) => part !== "");
  // `rgba(r, g, b, a)` carries the alpha as a fourth part; the modern syntax puts it after a slash.
  const alphaText = slashAlpha ?? (parts.length === 4 ? parts.pop() : undefined);
  if (parts.length !== 3) throw new Error(`cannot read the colour "${color}"`);
  /** A number, or a percentage of `full`. */
  const number = (part: string | undefined, full: number): number => {
    if (part === undefined || !/^[+-]?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?%?$/.test(part)) throw new Error(`cannot read the colour "${color}"`);
    return part.endsWith("%") ? (Number.parseFloat(part) / 100) * full : Number.parseFloat(part);
  };
  // rgb() channels run to 255, color(srgb) channels to 1.
  const unit = srgb === null ? 1 : 255;
  const channel = (part: string | undefined) => number(part, srgb === null ? 255 : 1) * unit;
  const alpha = alphaText === undefined ? 1 : number(alphaText, 1);
  return { r: channel(parts[0]), g: channel(parts[1]), b: channel(parts[2]), a: Math.min(1, Math.max(0, alpha)) };
}

/** `top` painted over the opaque `under`: the opaque colour the eye sees. */
function over(top: Rgba, under: Rgba): Rgba {
  const mix = (front: number, back: number) => front * top.a + back * (1 - top.a);
  return { r: mix(top.r, under.r), g: mix(top.g, under.g), b: mix(top.b, under.b), a: 1 };
}

const WHITE: Rgba = { r: 255, g: 255, b: 255, a: 1 };

/**
 * The WCAG contrast ratio of two CSS colours as the browser reports them
 * (`rgb()`, `rgba()` or `color(srgb …)`; anything else throws). A
 * semi-transparent colour is blended over the other one, which must then be
 * opaque (use {@link backdropOf} for it). For checks such as "the label reads
 * at 4.5:1".
 *
 * @param first One colour.
 * @param second The other.
 */
export function contrastRatio(first: string, second: string): number {
  let [one, two] = [parseColor(first), parseColor(second)];
  if (one.a < 1 && two.a < 1) throw new Error(`both colours are semi-transparent (${first}, ${second}): blend one over a backdrop first`);
  if (one.a < 1) one = over(one, two);
  else if (two.a < 1) two = over(two, one);
  const luminance = ({ r, g, b }: Rgba): number => {
    const linear = (channel: number) => {
      const value = channel / 255;
      return value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
    };
    return 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b);
  };
  const [light, dark] = [luminance(one), luminance(two)].sort((a, b) => b - a);
  return ((light ?? 0) + 0.05) / ((dark ?? 0) + 0.05);
}

/**
 * The opaque colour an element is painted on: its own and its ancestors'
 * backgrounds, each semi-transparent one blended over what is behind it, down
 * to the first opaque one (white if there is none). Background images are not
 * considered.
 *
 * @param element The element whose backdrop is wanted.
 * @returns The colour as `rgb(r, g, b)`.
 */
export async function backdropOf(element: Locator): Promise<string> {
  const layers = await element.evaluate((node) => {
    const found: string[] = [];
    for (let at: Element | null = node; at !== null; at = at.parentElement) found.push(getComputedStyle(at).backgroundColor);
    return found;
  });
  let backdrop = WHITE;
  // From the outermost layer in, so each is blended over what lies behind it.
  for (const layer of layers.reverse()) {
    const color = parseColor(layer);
    backdrop = color.a >= 1 ? color : over(color, backdrop);
  }
  return `rgb(${backdrop.r.toFixed(2)}, ${backdrop.g.toFixed(2)}, ${backdrop.b.toFixed(2)})`;
}
