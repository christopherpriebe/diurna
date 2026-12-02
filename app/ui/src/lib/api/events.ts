/**
 * The backend's push events. After each recompute the backend sends the
 * changes of the plugin system as one {@link PluginsUpdate}; see its docs for
 * how to merge it into what the UI holds.
 */
import { listen } from "@tauri-apps/api/event";
import type { PluginsUpdate } from "./types";

/** The name of the event the backend emits after each recompute. */
export const PLUGINS_EVENT = "plugins:update";

/** Stops listening. */
export type Unlisten = () => void;

/**
 * Calls `handler` with every `plugins:update` payload until the returned
 * function is called. The promise resolves once the subscription is active;
 * `pluginState()` after that returns the state up to now without a gap.
 */
export async function listenPluginsUpdate(
  handler: (update: PluginsUpdate) => void,
  subscribe: typeof listen = listen,
): Promise<Unlisten> {
  return subscribe<PluginsUpdate>(PLUGINS_EVENT, (event) => handler(event.payload));
}
