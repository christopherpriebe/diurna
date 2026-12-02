/// <reference types="vitest/config" />
import { configDefaults } from "vitest/config";
import { defineConfig } from "vite";
import solid from "vite-plugin-solid";
import pkg from "./package.json";

/**
 * Test files that run without a DOM: plain `.ts` tests of `lib/` and the demo api (a `.tsx` test always has one).
 * A test here that needs a DOM says so with `// @vitest-environment jsdom` on its first line.
 */
const NODE_TESTS = ["src/lib/**/*.test.ts", "src/demo/**/*.test.ts"];

// Tauri loads `devUrl` http://localhost:5173 in development and embeds
// `dist` (see app/src-tauri/tauri.conf.json) in release builds.
export default defineConfig({
  plugins: [solid()],
  // The app version shown in Settings: the package version, so it is not typed twice (see `src/lib/appVersion.ts`).
  define: { __APP_VERSION__: JSON.stringify(pkg.version) },
  clearScreen: false,
  server: { port: 5173, strictPort: true },
  build: { outDir: "dist", emptyOutDir: true, target: "es2022" },
  test: {
    globals: true,
    setupFiles: ["./src/test/setup.ts"],
    css: false,
    // A zone with daylight saving, so date arithmetic bugs show up in tests.
    env: { TZ: "Europe/Berlin" },
    projects: [
      {
        // Pure code (`lib/`, the demo api): no DOM, so no jsdom to start per file.
        extends: true,
        test: { name: "node", environment: "node", include: NODE_TESTS },
      },
      {
        // Everything else draws, or uses Solid's browser build, and needs a DOM.
        extends: true,
        test: { name: "dom", environment: "jsdom", include: ["src/**/*.test.{ts,tsx}"], exclude: [...configDefaults.exclude, ...NODE_TESTS] },
      },
    ],
  },
});
