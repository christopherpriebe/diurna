/**
 * Opening the demo app (`?demo`) in a browser page, shared by the screenshots
 * (`npm run shots`) and the browser flow tests (`npm run e2e`).
 *
 * @module
 */

/** Text that is on screen once the demo's todo lists have loaded; opening the demo waits for it. */
export const LOADED_MARKER = "Renew passport";

/**
 * Collect what the page reports as wrong (uncaught exceptions and console
 * errors), so a shot or a flow test of a broken page fails instead of passing.
 *
 * @param {import("playwright").Page} page
 * @returns {string[]} The messages so far; it grows while the page runs.
 */
export function collectProblems(page) {
  const problems = [];
  page.on("pageerror", (error) => problems.push(error.message));
  page.on("console", (message) => {
    if (message.type() === "error") problems.push(message.text());
  });
  return problems;
}

/**
 * Load the demo in `theme` and wait until it has data.
 *
 * @param {import("playwright").Page} page
 * @param {string} baseUrl
 * @param {"light" | "dark"} theme
 */
export async function openDemo(page, baseUrl, theme) {
  // The app has no favicon; answer the browser's request so it is not logged as a 404.
  await page.route("**/favicon.ico", (route) => route.fulfill({ status: 204 }));
  await page.goto(`${baseUrl}/?demo&theme=${theme}`);
  // The first load of a cold dev server may reload once after optimising dependencies.
  await page.getByText(LOADED_MARKER).first().waitFor({ state: "attached", timeout: 60_000 });
}

/**
 * A browser context set up like the design review: the given viewport and
 * colour scheme, US English, and a time zone with daylight saving.
 *
 * @param {import("playwright").Browser} browser
 * @param {{ width: number, height: number }} viewport
 * @param {"light" | "dark"} theme
 * @param {boolean} [touch] A touch screen: the page gets touch events (`Input.dispatchTouchEvent`), as on a tablet.
 * @returns {Promise<import("playwright").BrowserContext>} The context; the caller closes it.
 */
export function newDemoContext(browser, viewport, theme, touch = false) {
  return browser.newContext({ viewport, colorScheme: theme, locale: "en-US", timezoneId: "Europe/Berlin", hasTouch: touch });
}
