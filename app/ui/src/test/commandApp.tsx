/**
 * Shared setup of the tests of the palette's plugin commands: three plugins
 * with commands on an item, on a day and on nothing, a stored run to select,
 * a scripted `previewCommand` / `runCommand` and finders for the palette.
 */
import { screen, waitFor } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { vi } from "vitest";
import { PREVIEW_DEBOUNCE_MS } from "../state/paletteCommands";
import type { Api, CommandPreview, CommandRun, Plugin } from "../lib/api";
import { openItem } from "./detailPanel";
import { createFakeApi, emptyPluginsUpdate } from "./fakeApi";
import { commandDef, pluginWithCommands } from "./paletteFixtures";
import { box, pressSearch } from "./searchApp";
import { page } from "./searchHits";
import { run, runOccurrence } from "./pluginPanel";
import { renderApp } from "./renderApp";

/** A plugin with a command on an item, one on nothing and the reserved `upgrade`. */
export const geometry = () =>
  pluginWithCommands("gd", "Geometry Dash", [
    commandDef("upgrade", "Migrate level runs", "none", ["upgrade", "data"]),
    commandDef("current", "Make this the current level", "item", ["level", "practice"]),
  ]);
/** A plugin with a command on a day and one on nothing. */
export const running = () =>
  pluginWithCommands("running", "Running", [
    commandDef("week", "Plan next week's runs", "day", ["plan", "week"]),
    commandDef("tag", "Add tag", "none", ["label", "uneasy"]),
  ]);

/** The preview a command gets unless a test scripts another. */
export const previewOf = (summary: string, token = "t1", details: string[] = []): CommandPreview => ({ summary, details, edits: 1, token });
/** The result of a run unless a test scripts another. */
export const resultOf = (summary: string, rerun = false): CommandRun => ({ summary, details: [], edits: 1, rerun, undo_step: null });

/** Options of {@link setupCommands}. */
export interface CommandOptions {
  plugins?: Plugin[];
  preview?: Api["previewCommand"];
  run?: Api["runCommand"];
  undo?: Api["undo"];
}

/** Render the app with `plugins` (default: Geometry Dash and Running) and the scripted command calls; returns their mocks. */
export function setupCommands(options: CommandOptions = {}) {
  const plugins = options.plugins ?? [geometry(), running()];
  const previewCommand = vi.fn<Api["previewCommand"]>(options.preview ?? (async (_p, command) => previewOf(`Summary of ${command}`)));
  const runCommand = vi.fn<Api["runCommand"]>(options.run ?? (async (_p, command) => resultOf(`Summary of ${command}`)));
  const search = vi.fn<Api["search"]>(async () => page([]));
  const undo = vi.fn<Api["undo"]>(options.undo ?? (async () => null));
  const pluginState = vi.fn<Api["pluginState"]>(async () => emptyPluginsUpdate({ revision: 1, plugins: structuredClone(plugins) }));
  const api = createFakeApi({
    items: [run],
    occurrences: [runOccurrence],
    overrides: {
      search,
      previewCommand,
      runCommand,
      undo,
      pluginState,
    },
  });
  return { ...renderApp({ api }), previewCommand, runCommand, search, undo, pluginState };
}

/** A wait that outlasts the preview debounce several times over, in a real clock (for asserting that nothing was called). */
export const PREVIEW_WAIT = PREVIEW_DEBOUNCE_MS * 3;

/** The details pane of the open palette (detail lines, or the plugin's refusal). */
export const previewPane = () => screen.getByRole("group", { name: "Preview details" });

/** The live region the field is described by: what a screen reader hears of the active command's summary. */
export const liveSummary = () => {
  const el = document.getElementById(box().getAttribute("aria-describedby") ?? "");
  if (!el) throw new Error("the field describes nothing");
  return el;
};

/** Wait until the active command's summary reads `text`. */
export const summaryReads = (text: string) => waitFor(() => expect(liveSummary()).toHaveTextContent(text));

/** The summary the active row shows (the plugin's line, right-aligned). */
export const rowSummary = (row: HTMLElement) => row.querySelector(".palette-summary");

/** Open the palette and wait for the commands of the plugins to be listed. */
export async function openPalette() {
  await pressSearch();
  await screen.findAllByRole("option");
}

/** Open the palette and type `text`. */
export async function typeInPalette(text: string) {
  await pressSearch();
  await userEvent.clear(box()); // the palette keeps the last query
  await userEvent.type(box(), text);
}

/** Select the stored run on the grid (opening the detail panel). */
export const selectRun = () => openItem(/^Easy run/);
