/**
 * Light / dark / system theme handling: applies the mode to `<html data-theme>`
 * and persists it in `localStorage` (the browser and demo path; in the app the
 * backend keeps it too, see `state/themeSetting`). Pure DOM and storage logic,
 * no UI.
 */

/** Theme selection: `light`, `dark`, or `system` (follow the OS). */
export type ThemeMode = "light" | "dark" | "system";

/** localStorage key under which the chosen mode is persisted. */
export const THEME_STORAGE_KEY = "diurna.theme";

const MODES: readonly ThemeMode[] = ["light", "dark", "system"];

/** Type guard for values read back from storage or the backend, which may be anything. */
export function isThemeMode(value: unknown): value is ThemeMode {
  return typeof value === "string" && (MODES as readonly string[]).includes(value);
}

/**
 * Reflect `mode` on `<html>`: `light` and `dark` set `data-theme`, `system`
 * removes it so the `prefers-color-scheme` rules in tokens.css apply.
 */
export function applyTheme(mode: ThemeMode): void {
  const root = document.documentElement;
  if (mode === "system") {
    root.removeAttribute("data-theme");
  } else {
    root.setAttribute("data-theme", mode);
  }
}

/** Read the persisted mode; `system` if absent, invalid or storage is unavailable. */
export function loadTheme(): ThemeMode {
  try {
    const stored = localStorage.getItem(THEME_STORAGE_KEY);
    return isThemeMode(stored) ? stored : "system";
  } catch {
    return "system";
  }
}

/** Persist `mode`; silently does nothing if storage is unavailable. */
export function saveTheme(mode: ThemeMode): void {
  try {
    localStorage.setItem(THEME_STORAGE_KEY, mode);
  } catch {
    // Storage can be blocked; the theme then lasts for this session only.
  }
}

/** Apply `mode` to the document and remember it. */
export function setTheme(mode: ThemeMode): void {
  applyTheme(mode);
  saveTheme(mode);
}

/**
 * The mode the Tauri shell saw in its database when it created the window
 * (`window.__DIURNA_THEME__`, set by an initialization script that has also
 * set `data-theme` before first paint), or `null` in a browser.
 */
function injectedTheme(): ThemeMode | null {
  const injected = (window as { __DIURNA_THEME__?: unknown }).__DIURNA_THEME__;
  return isThemeMode(injected) ? injected : null;
}

/**
 * Restore the mode at startup, apply it and return it: the one the shell
 * injected if there is one, else the one in `localStorage`. The injected mode
 * is only the first-paint seed: it is fixed when the window is built and goes
 * stale if the theme changes before a reload, so the app follows this with
 * {@link syncTheme}.
 */
export function initTheme(): ThemeMode {
  const mode = injectedTheme() ?? loadTheme();
  applyTheme(mode);
  return mode;
}

/**
 * Apply the mode the backend has saved, which is the source of truth: `read`
 * resolves to it (`api.getTheme`). Does nothing if the read fails, or returns
 * something that is not a mode (a browser without the backend). Call it once at
 * startup after {@link initTheme}, so a reload shows the latest choice and not
 * the one the window was built with.
 */
export async function syncTheme(read: () => Promise<string>): Promise<void> {
  try {
    const saved = await read();
    if (isThemeMode(saved)) setTheme(saved);
  } catch {
    // No backend to ask: the mode applied at startup stands.
  }
}
