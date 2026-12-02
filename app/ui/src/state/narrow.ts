/**
 * Whether the window is narrow. `view` swaps the week for the day view on it
 * and `drawer` only exists while it holds.
 *
 * @module
 */
import { type Accessor, createSignal, onCleanup } from "solid-js";

/**
 * Width in pixels up to which the window is "narrow": the week view gives way
 * to the day view and the month view turns compact. Keep in step with the
 * `max-width` media query in `styles/app.css`, which cannot import it.
 */
export const NARROW_MAX_PX = 760;

/**
 * Whether the window is narrow (at most {@link NARROW_MAX_PX} px wide), kept
 * current through `matchMedia`. Without `matchMedia` the window counts as wide.
 */
export function createNarrow(): Accessor<boolean> {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") return () => false;
  const query = window.matchMedia(`(max-width: ${NARROW_MAX_PX}px)`);
  const [narrow, setNarrow] = createSignal(query.matches);
  const onChange = (e: MediaQueryListEvent) => setNarrow(e.matches);
  query.addEventListener("change", onChange);
  onCleanup(() => query.removeEventListener("change", onChange));
  return narrow;
}
