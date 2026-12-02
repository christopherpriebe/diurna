/**
 * Fixtures for the app-level tests of the Settings screen: plugins in every
 * health, a fake api that serves them and records the settings written, and a
 * helper that opens the screen.
 */
import { screen } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { vi } from "vitest";
import type { Api, Field, FieldDef, FieldValue, Plugin, PluginWarning, PluginsUpdate, Proposal, Unlisten } from "../lib/api";
import type { PluginEvents } from "../state/plugins";
import { createFakeApi, emptyPluginsUpdate } from "./fakeApi";
import { makePlugin } from "./fixtures";
import { renderApp } from "./renderApp";

/** A setting definition. */
export const setting = (key: string, label: string, kind: FieldDef["kind"]): FieldDef => ({ key, label, kind, phase: "both" });

/** A paused plugin (the design's "Degraded" row). */
export const pausedPlugin = makePlugin("geometry-dash", "Geometry Dash", {
  version: "0.1.4",
  health: { state: "paused", error: "plan() out of fuel after 50 ms", consecutive_failures: 3 },
});

/** A ghost proposal of `plugin`, in the shown week. */
export function staleGhost(plugin: string, key: string): Proposal {
  return {
    plugin,
    key,
    context_id: `proposal:${plugin}:${key}`,
    type_id: `${plugin}/practice`,
    title: `Practice ${key}`,
    date: "2026-10-17",
    planned: { start: 540, end: 600 },
    plan: [],
    reason: "Why not",
    mode: "ghost",
    stale: true,
  };
}

/** Options for {@link renderSettings}. */
export interface SettingsOptions {
  /** What `plugin_state` lists; a function is called on every read, to change it between reads. */
  plugins: Plugin[] | (() => Plugin[]);
  /** Proposals `plugin_state` lists. */
  proposals?: Proposal[];
  /** The warnings about plugins `plugin_state` lists. */
  pluginWarnings?: PluginWarning[];
  /** The stored settings, by plugin id. */
  stored?: Record<string, Field[]>;
  /** Api methods to override. */
  overrides?: Partial<Api>;
}

/** Render the app on plugins like `options` and open Settings with the toolbar button. */
export async function renderSettings(options: SettingsOptions) {
  const write = vi.fn(async (_plugin: string, _key: string, _value: FieldValue) => {});
  const reEnable = vi.fn(async (_plugin: string) => {});
  const pluginState = vi.fn(async () =>
    emptyPluginsUpdate({
      revision: 1,
      plugins: typeof options.plugins === "function" ? options.plugins() : options.plugins,
      proposals: { added: options.proposals ?? [], updated: [], removed: [] },
      plugin_warnings: options.pluginWarnings ?? [],
      checked: [...new Set((options.pluginWarnings ?? []).map((w) => w.plugin))],
    }),
  );
  const api = createFakeApi({
    overrides: {
      pluginState,
      reEnablePlugin: reEnable,
      pluginSettings: async (plugin) => options.stored?.[plugin] ?? [],
      setPluginSetting: write,
      ...options.overrides,
    },
  });
  const user = userEvent.setup();
  let handler: ((update: PluginsUpdate) => void) | null = null;
  const pluginEvents: PluginEvents = async (h) => {
    handler = h;
    return (() => {}) as Unlisten;
  };
  let revision = 1;
  /** Push a `plugins:update` with fresh plugin objects, as every real update brings. */
  const emit = () =>
    handler?.(
      emptyPluginsUpdate({
        revision: ++revision,
        plugins: structuredClone(typeof options.plugins === "function" ? options.plugins() : options.plugins),
      }),
    );
  const app = renderApp({ api, pluginEvents });
  await screen.findByRole("button", { name: "Settings" });
  await user.click(screen.getByRole("button", { name: "Settings" }));
  await screen.findByRole("navigation", { name: "Settings sections" });
  return { ...app, user, write, reEnable, pluginState, emit };
}
