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
import { collectProblems, newDemoContext, openDemo } from "./shots/demoPage.mjs";
import { launchBrowser } from "./shots/launch.mjs";
import { SCENARIOS, START_HOUR, THEMES, scrollGridToHour } from "./shots/scenarios.mjs";

const OUT_DIR = fileURLToPath(new URL("../shots/", import.meta.url));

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
  const context = await newDemoContext(browser, scenario.viewport, theme);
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
