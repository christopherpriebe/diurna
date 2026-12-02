/**
 * Takes the design-review screenshots of the demo app into `app/ui/shots/`
 * (git-ignored): every scenario of `shots/scenarios.mjs` in light and dark.
 *
 * Run with `npm run shots`. It starts the Vite dev server (the demo exists only
 * in development) and a headless browser, and shuts both down when done or on
 * failure.
 *
 * @module
 */
import { mkdir, rm } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { startDevServer } from "./shots/devServer.mjs";
import { launchBrowser } from "./shots/launch.mjs";
import { SCENARIOS, START_HOUR, THEMES, scrollGridToHour } from "./shots/scenarios.mjs";

const OUT_DIR = fileURLToPath(new URL("../shots/", import.meta.url));

/** Text that is on screen once the demo's todo lists have loaded; the shot waits for it. */
const LOADED_MARKER = "Renew passport";

/**
 * Collect what the page reports as wrong (uncaught exceptions and console
 * errors), so a shot of a broken page fails instead of being written.
 *
 * @param {import("playwright").Page} page
 * @returns {string[]} The messages so far; it grows while the page runs.
 */
function collectProblems(page) {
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
async function openDemo(page, baseUrl, theme) {
  // The app has no favicon; answer the browser's request so it is not logged as a 404.
  await page.route("**/favicon.ico", (route) => route.fulfill({ status: 204 }));
  await page.goto(`${baseUrl}/?demo&theme=${theme}`);
  // The first load of a cold dev server may reload once after optimising dependencies.
  await page.getByText(LOADED_MARKER).first().waitFor({ state: "attached", timeout: 60_000 });
}

/**
 * Open the demo in `theme`, bring it to the state of `scenario` and write the PNG.
 *
 * @param {import("playwright").Browser} browser
 * @param {string} baseUrl
 * @param {import("./shots/scenarios.mjs").Scenario} scenario
 * @param {"light" | "dark"} theme
 * @returns {Promise<string>} The path of the written PNG.
 * @throws If the page reported errors while it ran.
 */
async function capture(browser, baseUrl, scenario, theme) {
  const context = await browser.newContext({
    viewport: scenario.viewport,
    colorScheme: theme,
    locale: "en-US",
    timezoneId: "Europe/Berlin",
  });
  try {
    const page = await context.newPage();
    const problems = collectProblems(page);
    await openDemo(page, baseUrl, theme);
    await scrollGridToHour(page, START_HOUR);
    await scenario.run(page);
    await page.evaluate(() => document.fonts.ready);
    const path = `${OUT_DIR}${scenario.name}-${theme}.png`;
    await page.screenshot({ path, animations: "disabled" });
    if (problems.length > 0) {
      throw new Error(`${scenario.name}-${theme}: the page reported errors:\n${problems.join("\n")}`);
    }
    return path;
  } finally {
    await context.close();
  }
}

/** Take every scenario in every theme; always shuts the browser and the server down. */
async function main() {
  await rm(OUT_DIR, { recursive: true, force: true });
  await mkdir(OUT_DIR, { recursive: true });
  /** @type {{ close: () => Promise<void> } | undefined} */
  let server;
  /** @type {import("playwright").Browser | undefined} */
  let browser;
  try {
    server = await startDevServer();
    const { url } = server;
    browser = await launchBrowser();
    for (const scenario of SCENARIOS) {
      for (const theme of THEMES) {
        console.log(await capture(browser, url, scenario, theme));
      }
    }
  } finally {
    await browser?.close();
    await server?.close();
  }
}

main().then(
  () => process.exit(0),
  (error) => {
    console.error(error);
    process.exit(1);
  },
);
