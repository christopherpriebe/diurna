/**
 * The theme choice in Settings → General. The choice is applied to `<html>`
 * and remembered in `localStorage` at once (the browser and demo path), and
 * saved in the backend, which applies it before first paint on the next start
 * (an initialization script of the window). The backend's value is the one
 * that counts, so opening General reads it.
 *
 * @module
 */
import { type Accessor, createSignal } from "solid-js";
import { type Api, normalizeError } from "../lib/api";
import { type ThemeMode, isThemeMode, setTheme } from "../lib/theme";

/** The theme choice and what it can do. */
export interface ThemeSetting {
  /** The mode in effect. */
  mode: Accessor<ThemeMode>;
  /** Why the last choice could not be saved, else `null`. The choice still applies until the app is closed. */
  error: Accessor<string | null>;
  /** Choose a mode: apply it now and save it. */
  choose: (mode: ThemeMode) => Promise<void>;
  /** Read the saved mode from the backend and apply it (a failure keeps the current one). */
  load: () => Promise<void>;
}

/** The mode `<html data-theme>` shows right now. */
function currentMode(): ThemeMode {
  const attribute = document.documentElement.getAttribute("data-theme");
  return isThemeMode(attribute) ? attribute : "system";
}

/** Create the theme setting. Call it inside a reactive owner. */
export function createThemeSetting(api: Pick<Api, "getTheme" | "setTheme">): ThemeSetting {
  const [mode, setMode] = createSignal<ThemeMode>(currentMode());
  const [error, setError] = createSignal<string | null>(null);
  let choices = 0;

  const apply = (next: ThemeMode) => {
    setTheme(next);
    setMode(next);
  };
  return {
    mode,
    error,
    choose: async (next) => {
      choices += 1;
      apply(next);
      setError(null);
      try {
        await api.setTheme(next);
      } catch (e) {
        setError(`Could not save the theme: ${normalizeError(e).message}`);
      }
    },
    load: async () => {
      const seen = choices;
      try {
        const saved = await api.getTheme();
        // A choice made while the read was in flight is newer than what it returned.
        if (isThemeMode(saved) && seen === choices) apply(saved);
      } catch {
        // Offline from the backend (a browser): the mode in effect stands.
      }
    },
  };
}
