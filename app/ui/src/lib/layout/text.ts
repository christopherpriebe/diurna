/**
 * Where the title and time go inside a plan box, relative to the ink fill of
 * the actual drawn over it.
 */
import type { Box } from "./clip";
import type { GridWindow } from "./window";

/** Height of a title line plus a time line (15 + 1 + 14px) inside a plan box. */
export const TEXT_BLOCK_PX = 30;

/** Height of the title line inside a plan box. */
const TITLE_ROW_PX = 15;

/** Plan boxes shorter than this show their title and start time on one row. */
export const SHORT_BOX_PX = 34;

/** Padding above the text of a box with no ink fill to avoid. */
const DEFAULT_PAD_TOP_PX = 4;

/** Tolerance for pixel comparisons. */
const EPS = 0.001;

/** How the title and time inside a plan (or actual-only) box are set. */
export interface TextLayout {
  /** The box is too short for two lines: title and start time share a row, centred. */
  short: boolean;
  /**
   * Title and start time share a row at `padTop` although the box is tall
   * enough for two lines, because no position for two lines fits clear of the
   * edge of the ink fill.
   */
  compact: boolean;
  /** The text sits on solid ink and is drawn in the inverse colour. */
  inverted: boolean;
  /**
   * Top padding in pixels, which keeps the text on the part that is filled.
   * It is measured from the box's outer edge, so the text renders 1.5px lower
   * because of the box's border (inherited from the design's `box()`).
   */
  padTop: number;
}

/** The part of a plan box the ink fill covers, in pixels from the box's top. */
interface FillRange {
  top: number;
  bottom: number;
}

/** The fill of `actual` clamped to `plan`, using the same numbers the component draws. */
function fillWithin(plan: Box, actual: Box): FillRange {
  const edge = (y: number) => Math.max(0, Math.min(y - plan.top, plan.height));
  return { top: edge(actual.top), bottom: edge(actual.top + actual.height) };
}

/** Pixels of the stretch `pad..pad + height` that lie on the fill. */
function pixelsOnFill(pad: number, height: number, fill: FillRange): number {
  return Math.max(0, Math.min(pad + height, fill.bottom) - Math.max(pad, fill.top));
}

/**
 * Where the design puts the text: at the top when the fill covers a whole text
 * block (or below a late-starting fill), otherwise just under a short fill.
 */
function designPad(fill: FillRange): number {
  if (fill.bottom - fill.top >= TEXT_BLOCK_PX) {
    return fill.top > 0 ? fill.top + 3 : DEFAULT_PAD_TOP_PX;
  }
  return Math.max(DEFAULT_PAD_TOP_PX, fill.bottom + 3);
}

/**
 * Candidate top paddings for a stretch of `height` pixels, best first: the
 * design's position, that pulled up to fit, the top, and the two fill edges.
 * Only those that fit inside a box of `boxHeight` are kept.
 */
function candidatePads(height: number, boxHeight: number, fill: FillRange): number[] {
  const design = designPad(fill);
  const fit = (pad: number) => Math.max(DEFAULT_PAD_TOP_PX, Math.min(pad, boxHeight - height));
  return [
    design,
    fit(design),
    DEFAULT_PAD_TOP_PX,
    Math.max(DEFAULT_PAD_TOP_PX, fill.top),
    Math.max(DEFAULT_PAD_TOP_PX, fill.bottom),
  ].filter((pad) => pad + height <= boxHeight + EPS);
}

/** A box under {@link SHORT_BOX_PX}: one centred row, inverted when the fill spans the box. */
function shortBoxText(plan: Box, fill: FillRange, win: GridWindow): TextLayout {
  const slack = 6 * (win.hourPx / 60);
  const inverted = fill.top <= slack && fill.bottom >= plan.height - slack;
  return { short: true, compact: false, inverted, padTop: 0 };
}

/** The first candidate position that is entirely on or entirely off the fill, if any. */
function firstClearPosition(plan: Box, fill: FillRange): TextLayout | null {
  for (const compact of [false, true]) {
    const height = compact ? TITLE_ROW_PX : TEXT_BLOCK_PX;
    for (const padTop of candidatePads(height, plan.height, fill)) {
      const on = pixelsOnFill(padTop, height, fill);
      if (on >= height - EPS) return { short: false, compact, inverted: true, padTop };
      if (on <= EPS) return { short: false, compact, inverted: false, padTop };
    }
  }
  return null;
}

/** No clear position exists: the single row with the least of it on the wrong side of the fill's edge. */
function leastStraddlingRow(plan: Box, fill: FillRange): TextLayout {
  const straddle = (pad: number) => {
    const on = pixelsOnFill(pad, TITLE_ROW_PX, fill);
    return Math.min(on, TITLE_ROW_PX - on);
  };
  const best = candidatePads(TITLE_ROW_PX, plan.height, fill).reduce((a, b) =>
    straddle(b) < straddle(a) - EPS ? b : a,
  );
  return {
    short: false,
    compact: true,
    inverted: pixelsOnFill(best, TITLE_ROW_PX, fill) * 2 >= TITLE_ROW_PX,
    padTop: best,
  };
}

/**
 * Where the text goes in the plan box, given the boxes as they are drawn.
 *
 * With no actual the text sits at the top. Otherwise the ink fill covers
 * `fillTop..fillBottom` of the box (read from `actual.top` and `actual.height`,
 * the same numbers the component draws), and the text must never straddle the
 * fill's edge: it is either entirely on the fill (inverted) or entirely off it
 * (not inverted), and it must fit in the box.
 *
 * Positions are tried in this order and the first clear one wins:
 *
 * 1. Two lines ({@link TEXT_BLOCK_PX}) at, in turn: the design's position (at
 *    the top when the fill covers 30px or more, below a late start; otherwise
 *    just under the fill), that position pulled up to fit, 4px,
 *    `max(4, fillTop)` and `max(4, fillBottom)`. These five cover every clear
 *    position there is: above the fill, on it, or below it.
 * 2. The same five positions for a single row (`compact`, 15px: title and start
 *    time side by side), which needs far less room.
 * 3. Otherwise the single-row position with the least of the row on the wrong
 *    side of the fill's edge, inverted if most of the row is on the fill.
 *
 * Boxes under 34px always use one centred row, inverted when the fill spans
 * the box within 6 minutes at both ends. With no plan inside the window the
 * actual's own box carries the text, inverted on its solid ink.
 */
export function textLayout(plan: Box | null, actual: Box | null, win: GridWindow): TextLayout {
  if (!plan) {
    const short = actual ? actual.height < SHORT_BOX_PX : false;
    return { short, compact: false, inverted: true, padTop: DEFAULT_PAD_TOP_PX };
  }
  const plain: TextLayout = {
    short: plan.height < SHORT_BOX_PX,
    compact: false,
    inverted: false,
    padTop: DEFAULT_PAD_TOP_PX,
  };
  if (!actual) return plain;

  const fill = fillWithin(plan, actual);
  if (fill.bottom - fill.top <= EPS) return plain;
  if (plain.short) return shortBoxText(plan, fill, win);
  return firstClearPosition(plan, fill) ?? leastStraddlingRow(plan, fill);
}
