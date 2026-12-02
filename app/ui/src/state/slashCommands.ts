/**
 * The slash commands of the quick-add line (D65), as the backend's table
 * lists them: read at start and read again whenever the plugins that make the
 * table change. A plugin switched on or off, paused or healed, installed or
 * removed changes the commands, but a pause does not bump the plugin epoch,
 * so the trigger is the plugin list in `plugins:update` itself: its ids and
 * versions, who is on and who is paused, and what each provides to the table
 * (its item type ids and labels, and whether it has a `parse` hook), so an
 * upgrade in place that renames a type or adds a parser refetches too.
 *
 * The list only helps typing (autocomplete, the type chip and picker, the
 * habit hint and labels); the backend resolves a typed line exactly. So a
 * failed read keeps the list that is held and says nothing.
 *
 * @module
 */
import { type Accessor, createEffect, createMemo, createSignal, on, onCleanup } from "solid-js";
import type { Api, Plugin, SlashCommand } from "../lib/api";

/** The slash commands held by the UI. */
export interface SlashCommands {
  /** The commands, built-ins first, then the plugins' in registration order; empty until the first read. */
  list: Accessor<SlashCommand[]>;
  /** Read the commands again. */
  refresh: () => Promise<void>;
}

/** What decides the command table in a plugin list: each plugin's id and version, whether it is on and paused, its item types (id and label) and whether it has `parse`. */
export function pluginSignature(plugins: readonly Plugin[]): string {
  return JSON.stringify(
    plugins.map((p) => [
      p.id,
      p.version,
      p.enabled,
      p.health.state === "paused",
      p.hooks.includes("parse"),
      p.provides.item_types.map((t) => [t.id, t.label]),
    ]),
  );
}

/**
 * Hold the slash commands of `api`. `plugins` is the plugin list of the
 * plugin view; the commands are read once now and again each time the list's
 * signature changes ({@link pluginSignature}). An answer that a newer read has
 * overtaken is dropped. Call it inside a reactive owner.
 */
export function createSlashCommands(api: Api, plugins: Accessor<readonly Plugin[]>): SlashCommands {
  const [list, setList] = createSignal<SlashCommand[]>([]);
  let generation = 0;
  let alive = true;
  onCleanup(() => {
    alive = false;
  });

  const refresh = async () => {
    const mine = ++generation;
    try {
      const commands = await api.slashCommands();
      if (alive && mine === generation) setList(commands);
    } catch {
      // Autocomplete is a help: the backend still resolves what is typed. Keep the list that is held.
    }
  };

  const signature = createMemo(() => pluginSignature(plugins()));
  // Runs now for the first read, and again for each change of the plugin list.
  createEffect(on(signature, () => void refresh()));

  return { list, refresh };
}
