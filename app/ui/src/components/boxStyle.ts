/**
 * Class, attribute and position helpers shared by the elements of a day column
 * (item boxes, overhead hatches, the quick-add preview).
 */
import type { ClassValue } from "../lib/classNames";
import type { Box, PlacedItem } from "../lib/layout";

/** The classes that mark a box as continuing past the top or bottom of the window. */
export function cutClasses(box: Box | null | undefined): ClassValue[] {
  return [box?.cutTop && "wk-cut-top", box?.cutBottom && "wk-cut-bottom"];
}

/**
 * The attributes of the `ahead` copy of an item (D53, {@link PlacedItem.ahead}):
 * not a tab stop, hidden from assistive technology, and marked `data-ahead` so
 * that `findOccurrence` returns the other copy. Nothing for any other box.
 */
export function aheadAttributes(item: PlacedItem) {
  return item.ahead
    ? ({ tabIndex: -1, "aria-hidden": "true", "data-ahead": "true" } as const)
    : {};
}

/** Horizontal placement (`left` / `width` style) of an item inside its overlap cluster. */
export function lanePosition(item: PlacedItem) {
  const pct = (n: number) => Math.round(n * 1e4) / 1e4;
  return {
    left: `calc(${pct((item.lane * 100) / item.lanes)}% + 4px)`,
    width: `calc(${pct(100 / item.lanes)}% - 8px)`,
  };
}

/** Vertical placement (`top` / `height` style) of a laid-out box, in pixels. */
export function verticalPosition(box: { top: number; height: number }) {
  return { top: `${box.top}px`, height: `${box.height}px` };
}
