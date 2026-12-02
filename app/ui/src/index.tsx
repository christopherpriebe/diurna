import { render } from "solid-js/web";
import { App, type AppProps } from "./App";
import { createTauriApi } from "./lib/api";
import { initTheme, syncTheme } from "./lib/theme";
import "./styles/tokens.css";
import "./styles/base.css";
import "./styles/components.css";
import "./styles/app.css";
import "./styles/week.css";
import "./styles/month.css";
import "./styles/detail.css";
import "./styles/todos.css";
import "./styles/search.css";
import "./styles/proposals.css";
import "./styles/settings.css";

// In the app, a Tauri initialization script has already set `data-theme` from the saved
// theme before first paint (and left it in `window.__DIURNA_THEME__`); in a browser this
// applies the theme from localStorage.
initTheme();

/**
 * The props of the preview when the URL asks for it (`?demo`), else none. Only
 * development builds can: `import.meta.env.DEV` is a constant `false` in a
 * production build, which drops this branch and with it the dynamic import,
 * so the demo never reaches `dist`.
 */
async function demoProps(): Promise<AppProps | undefined> {
  if (!import.meta.env.DEV) return undefined;
  // Check the URL first, so a normal development start never loads the demo.
  if (!new URLSearchParams(window.location.search).has("demo")) return undefined;
  const { bootDemo } = await import("./demo/boot");
  return bootDemo(window.location.search);
}

const root = document.getElementById("root");
if (!root) {
  throw new Error("#root element missing from index.html");
}
const props = await demoProps();
// The injected theme only seeds the first paint; the backend's saved one is the truth (not in the demo).
if (!props) void syncTheme(() => createTauriApi().getTheme());
render(() => <App {...props} />, root);
