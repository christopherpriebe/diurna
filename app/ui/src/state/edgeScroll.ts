/**
 * Auto-scroll for a drag on the time grid (D53): while the pointer is held in
 * the strip near the top or bottom edge of the scroll container, the grid
 * scrolls a little each frame, so a block can be dragged or created across
 * hours that are not on screen. The speed comes from `edgeScrollDelta`.
 *
 * @module
 */
import { edgeScrollDelta } from "../lib/layout";

/** Handle of a running edge scroll. */
export interface EdgeAutoScroll {
  /** The pointer is at `clientY` (call it on every pointer move of the drag); scrolling starts or stops as the position says. */
  update: (clientY: number) => void;
  /** The drag ended: stop scrolling. */
  stop: () => void;
}

/**
 * Scroll `scroller` while a drag's pointer is near its top or bottom edge.
 * `onScrolled` is called after each step with the pixels moved (nonzero), so
 * the drag can recompute what is under the pointer, which moved with the grid.
 * The loop runs on animation frames and ends by itself when the pointer leaves
 * the zone or the grid cannot scroll further; {@link EdgeAutoScroll.stop} ends
 * it at once.
 */
export function createEdgeAutoScroll(
  scroller: HTMLElement,
  onScrolled: (moved: number) => void = () => {},
): EdgeAutoScroll {
  let pointerY: number | null = null;
  let frame: number | null = null;

  const step = () => {
    frame = null;
    if (pointerY === null) return;
    const rect = scroller.getBoundingClientRect();
    const delta = edgeScrollDelta(pointerY, rect.top, rect.bottom);
    if (delta === 0) return;
    const before = scroller.scrollTop;
    scroller.scrollTop = before + delta;
    const moved = scroller.scrollTop - before;
    if (moved === 0) return; // at the end of the grid
    onScrolled(moved);
    frame = requestAnimationFrame(step);
  };

  return {
    update: (clientY) => {
      pointerY = clientY;
      if (frame === null) frame = requestAnimationFrame(step);
    },
    stop: () => {
      pointerY = null;
      if (frame !== null) cancelAnimationFrame(frame);
      frame = null;
    },
  };
}
