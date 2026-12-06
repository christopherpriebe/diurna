import type { DataChanged, Unlisten } from "../lib/api";
import type { DataEvents } from "../state/outsideChanges";

/** An event source the test pushes `data:changed` into; `emit` does nothing until the app has subscribed. */
export function pushedDataEvents() {
  let handler: ((change: DataChanged) => void) | null = null;
  const events: DataEvents = async (h) => {
    handler = h;
    return (() => {}) as Unlisten;
  };
  return { events, emit: (change: DataChanged) => handler?.(change) };
}
