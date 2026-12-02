import type { PluginsUpdate, Unlisten } from "../lib/api";
import type { PluginEvents } from "../state/plugins";

/** A subscription that is granted at once and never delivers anything. */
export const quietEvents: PluginEvents = async () => (() => {}) as Unlisten;

/** An event source the test pushes `plugins:update`s into; `emit` does nothing until the view has subscribed. */
export function pushedEvents() {
  let handler: ((update: PluginsUpdate) => void) | null = null;
  const events: PluginEvents = async (h) => {
    handler = h;
    return (() => {}) as Unlisten;
  };
  return { events, emit: (update: PluginsUpdate) => handler?.(update) };
}
