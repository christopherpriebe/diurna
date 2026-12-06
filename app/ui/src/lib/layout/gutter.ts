/**
 * Which hour labels of the gutter are not drawn: one the now chip covers and one
 * the scrolling area's edge would cut in half.
 */
import type { Viewport } from "./scroll";

/** The height of an hour label (its line height). */
export const HOUR_LABEL_HEIGHT_PX = 14;
/** The height of the now chip in the gutter. */
export const NOW_LABEL_HEIGHT_PX = 16;

/**
 * Whether the label of the hour line at `y` (a box of {@link HOUR_LABEL_HEIGHT_PX} centred on it) is left out:
 * the now chip, centred on `nowY`, would cover part of it, or the top or bottom edge of the viewport would cut it
 * (a label wholly in or wholly out of view is fine). A viewport with no height (nothing is laid out) cuts nothing.
 */
export function hourLabelHidden(y: number, view: Viewport, nowY: number | null): boolean {
  const top = y - HOUR_LABEL_HEIGHT_PX / 2;
  const bottom = y + HOUR_LABEL_HEIGHT_PX / 2;
  if (nowY !== null && Math.abs(y - nowY) < (HOUR_LABEL_HEIGHT_PX + NOW_LABEL_HEIGHT_PX) / 2) return true;
  if (view.height <= 0) return false;
  const edges = [view.scrollTop, view.scrollTop + view.height];
  return edges.some((edge) => top < edge && edge < bottom);
}
