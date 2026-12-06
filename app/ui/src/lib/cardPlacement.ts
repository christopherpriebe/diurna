/**
 * Where the proposal card sits on the screen (pure): beside the box it belongs
 * to, inside the window. The card is `position: fixed`, so these are window
 * coordinates in pixels.
 *
 * @module
 */

/** Width of the proposal card in pixels (the design's 304). */
export const CARD_WIDTH_PX = 304;

/** Gap between a box and the card beside it, and between the card and the window edge. */
const CARD_GAP_PX = 12;
const CARD_MARGIN_PX = 8;
/** How far above the box's top the card starts (the design's 34). */
const CARD_LIFT_PX = 34;

/** A rectangle in window coordinates (`DOMRect` fits). */
export interface Rect {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

/**
 * Where the card goes beside the box it belongs to, as `position: fixed`
 * coordinates: to its left, or to its right when there is no room on the left,
 * a little above the box's top, and never outside the window. `vertical` narrows
 * the room the card may take top to bottom (the calendar area: under the toolbar
 * and above the command line, which it would otherwise cover); the whole window
 * when left out.
 */
export function cardPosition(
  anchor: Rect,
  card: { width: number; height: number },
  viewport: { width: number; height: number },
  vertical: { top: number; bottom: number } = { top: 0, bottom: viewport.height },
): { left: number; top: number } {
  const wantLeft = anchor.left - CARD_GAP_PX - card.width;
  const left = wantLeft >= CARD_MARGIN_PX ? wantLeft : anchor.right + CARD_GAP_PX;
  const clamp = (n: number, min: number, max: number) => Math.max(min + CARD_MARGIN_PX, Math.min(n, max));
  return {
    left: clamp(left, 0, viewport.width - card.width - CARD_MARGIN_PX),
    top: clamp(anchor.top - CARD_LIFT_PX, vertical.top, vertical.bottom - card.height - CARD_MARGIN_PX),
  };
}
