/**
 * Launches a browser without downloading one: the installed Google Chrome, or
 * else the Chromium in Playwright's cache when its version is the one this
 * Playwright expects. `playwright install` is never run.
 *
 * @module
 */
import { existsSync } from "node:fs";
import { chromium } from "playwright";

/**
 * @returns {Promise<import("playwright").Browser>} A headless browser; the caller closes it.
 */
export async function launchBrowser() {
  try {
    return await chromium.launch({ channel: "chrome" });
  } catch (chromeError) {
    if (existsSync(chromium.executablePath())) return chromium.launch();
    throw new Error(
      "No browser to take screenshots with: Google Chrome is not installed and Playwright's " +
        `Chromium is not in its cache (looked for ${chromium.executablePath()}).\n` +
        `Chrome said: ${chromeError instanceof Error ? chromeError.message : chromeError}`,
    );
  }
}
