import { defineConfig } from "vitest/config";

/**
 * The browser flow tests (`npm run e2e`): the demo app (`?demo`) in headless
 * Chromium, driven by Playwright. Kept apart from the unit tests, which run in
 * jsdom with `vite.config.ts`. Paths are relative to `app/ui`, where npm runs
 * the script.
 */
export default defineConfig({
  test: {
    name: "e2e",
    environment: "node",
    include: ["e2e/**/*.e2e.ts"],
    globalSetup: ["e2e/globalSetup.ts"],
    // A cold dev server compiles the app on the first page load.
    testTimeout: 90_000,
    hookTimeout: 90_000,
  },
});
