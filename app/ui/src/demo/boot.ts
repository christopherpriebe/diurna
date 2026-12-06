/**
 * Entry of the design preview. `index.tsx` loads this module, by dynamic
 * import, only in development and only when the URL has `?demo`. It turns the
 * query string into the props of `App`: the in-memory api, the fixed clock
 * and, with `&theme=light|dark`, a forced theme. Because the module is only
 * loaded in the preview, `window.__diurnaDemoApi` (the same in-memory api, for
 * the screenshot scenarios) exists nowhere else: not in the app, not in a
 * production build.
 *
 * @module
 */
import type { AppProps } from "../App";
import { applyTheme } from "../lib/theme";
import { demoClock } from "./clock";
import { createDemo } from "./demoApi";

/** The theme a query string forces, or `null` to leave the stored one. */
export function demoTheme(search: string): "light" | "dark" | null {
  const theme = new URLSearchParams(search).get("theme");
  return theme === "light" || theme === "dark" ? theme : null;
}

/**
 * Prepare the preview for `search` (applies a forced theme) and return the
 * props for `App`. Side effect: publishes the api as `window.__diurnaDemoApi`.
 */
export function bootDemo(search: string): Required<AppProps> {
  const theme = demoTheme(search);
  if (theme) applyTheme(theme);
  const { api, pluginEvents } = createDemo(demoClock);
  // The screenshot scenarios (`scripts/shots/scenarios.mjs`) add a booking the sample week lacks through the api.
  Object.assign(window, { __diurnaDemoApi: api });
  // Nothing writes to the demo's data from outside.
  return { api, clock: demoClock, pluginEvents, dataEvents: async () => () => {} };
}
