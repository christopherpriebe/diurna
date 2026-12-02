/**
 * Fixtures for the tests of the palette's plugin commands (D57): command
 * definitions as a manifest declares them, plugins that provide them and the
 * `PaletteCommand` the palette lists.
 */
import type { CommandDef, Plugin } from "../lib/api";
import type { PaletteCommand } from "../lib/paletteCommands";
import { makePlugin } from "./fixtures";

/** A manifest's command: `keywords` are the lower case words that find it besides its label. */
export const commandDef = (id: string, label: string, target: CommandDef["target"], keywords: string[] = []): CommandDef => ({
  id,
  label,
  keywords,
  target,
});

/** A healthy plugin `id` called `name` that provides `commands`; `extra` overrides any other field. */
export const pluginWithCommands = (id: string, name: string, commands: CommandDef[], extra: Partial<Plugin> = {}): Plugin =>
  makePlugin(id, name, { provides: { item_types: [], extensions: [], collections: [], settings: [], commands }, ...extra });

/** A command of plugin `p` (called "P"), labelled by its id, on nothing and found by no keyword. */
export const paletteCommand = (id: string): PaletteCommand => ({
  key: `p/${id}`,
  plugin: "p",
  pluginName: "P",
  id,
  label: id,
  keywords: [],
  target: null,
});
