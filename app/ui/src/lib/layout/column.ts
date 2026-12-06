/**
 * Day columns and weeks: shifts each occurrence into a column's coordinates,
 * clips it, places its text and packs overlapping items into lanes.
 */
import type { ItemOccupancy, Occurrence } from "../api";
import { occurrenceKey } from "../detailLabel";
import { type DateString, daysBetween } from "../dates";
import { type PlacedBand, placeBand } from "./bands";
import { type Box, clipSpan, shiftSpan } from "./clip";
import { type Extent, type Lane, assignLanes } from "./lanes";
import { type HiddenItem, compareHidden, nightHiddenEarlier, nightHiddenLater, windowEdge } from "./offWindow";
import {
  type Covered,
  type PlacedAttachment,
  type PlacedConflicts,
  followPlan,
  occupiedSpan,
  placeAttachments,
  placeConflicts,
} from "./overhead";
import { type TextLayout, textLayout } from "./text";
import { DEFAULT_WINDOW, type GridWindow, MIN_BOX_PX } from "./window";

/** One occurrence as drawn in one day column. */
export interface PlacedItem extends Lane {
  /** Unique within the column: `itemId@date`. */
  key: string;
  occurrence: Occurrence;
  /** The planned part inside this column, if any. */
  plan: Box | null;
  /** The logged part inside this column, if any. */
  actual: Box | null;
  /** The overhead attached before and after the item that lands in this column. */
  overhead: PlacedAttachment[];
  /** The minutes of the item's occupied time (plan plus overhead) that cut into sleep. */
  conflicts: PlacedConflicts;
  /** The occurrence starts on an earlier date than the column. */
  carried: boolean;
  /**
   * This is the copy of an item of the next day's first hour at the bottom of
   * the column (D13), and the next day's own column, which is shown and draws
   * the item again at the top, is the one to reach it by: the copy is not a tab
   * stop and is hidden from assistive technology, and focus returns to the
   * other copy. Set by {@link layoutWeek}, which knows the shown dates; always
   * `false` in a single {@link layoutColumn}.
   */
  ahead: boolean;
  text: TextLayout;
}

/** All items of one day column. */
export interface ColumnLayout {
  date: DateString;
  /** Items ordered by start, then longest first. */
  items: PlacedItem[];
  /** The nights of sleep (background-layer items) running through this column. */
  bands: PlacedBand[];
  /** Occurrences of this date wholly before the window start (no box; the UI offers "↑ N earlier"), in time order. */
  earlier: HiddenItem[];
  /** Occurrences of this date wholly at or after the window end ("↓ N later"), in time order. */
  later: HiddenItem[];
}

/** Options for {@link layoutColumn}. */
export interface LayoutOptions {
  /** The visible window; defaults to {@link DEFAULT_WINDOW}. */
  window?: GridWindow;
  /** The occupancy the plugins computed, by `occurrenceKey`; items without an entry have no overhead and occupy just their plan. */
  occupancy?: ReadonlyMap<string, ItemOccupancy>;
  /** Whether an item type is drawn on the background layer (a night of sleep): such items become bands and take no lane. Defaults to none. */
  isBackground?: (typeId: string) => boolean;
}

/** An item that is clipped and measured but has no lane yet. */
interface UnlanedItem {
  item: Omit<PlacedItem, keyof Lane>;
  /** What the item reserves in lane packing. */
  extent: Extent;
}

/**
 * The extent an item reserves in lane packing (the prototype packs by the
 * occupied span): its plan, actual and the clipped hull of its plan and
 * overhead together, at least as tall as the smallest box that is drawn
 * ({@link MIN_BOX_PX}).
 */
function laneExtent(plan: Box | null, actual: Box | null, occupied: Box | null, win: GridWindow): Extent | null {
  if (!plan && !actual) return null;
  const parts = [plan, actual, occupied].filter((box): box is Box => box !== null);
  const start = Math.min(...parts.map((p) => p.start));
  const end = Math.max(...parts.map((p) => p.end));
  return { start, end: Math.max(end, start + (MIN_BOX_PX * 60) / win.hourPx) };
}

/** What the item's own boxes (plan and actual) cover, in pixels. */
function coverOf(plan: Box | null, actual: Box | null): Covered | null {
  const boxes = [plan, actual].filter((b): b is Box => b !== null && b.height > 0);
  if (boxes.length === 0) return null;
  return {
    top: Math.min(...boxes.map((b) => b.top)),
    bottom: Math.max(...boxes.map((b) => b.top + b.height)),
  };
}

/** Clip one occurrence into the column of `date`, or `null` if nothing of it is visible there. */
function placeOccurrence(
  date: DateString,
  occ: Occurrence,
  nights: readonly Occurrence[],
  options: LayoutOptions,
  win: GridWindow,
): UnlanedItem | null {
  const shift = daysBetween(date, occ.date);
  const plan = clipSpan(shiftSpan(occ.planned, shift), win, MIN_BOX_PX);
  const actual = occ.actual ? clipSpan(shiftSpan(occ.actual, shift), win) : null;
  const key = occurrenceKey(occ.item_id, occ.date);
  const stored = options.occupancy?.get(key);
  // An item moved since the plugins computed its overhead: the overhead follows until the next update.
  const entry = stored && followPlan(stored, occ.planned);
  const occupied = clipSpan(shiftSpan(occupiedSpan(occ, entry), shift), win);
  const extent = laneExtent(plan, actual, occupied, win);
  if (!extent) return null;
  return {
    item: {
      key,
      occurrence: occ,
      plan,
      actual,
      overhead: placeAttachments(entry, shift, win, coverOf(plan, actual)),
      conflicts: placeConflicts(occ, entry, nights, shift, win),
      carried: shift < 0,
      ahead: false,
      text: textLayout(plan, actual, win),
    },
    extent,
  };
}

/**
 * The occurrences of `date` itself that have no box in its column. Only the
 * own date reports them, so an item is offered once, in the column it belongs
 * to, not in every column it is shifted outside of. Nights are the exception:
 * a night is offered in any column where its hours before the window are
 * (last night's spill, D52), and as `later` in the column of its own date when
 * the window ends before it (D94).
 */
function hiddenItems(
  date: DateString,
  occurrences: readonly Occurrence[],
  nights: readonly Occurrence[],
  win: GridWindow,
): { earlier: HiddenItem[]; later: HiddenItem[] } {
  const out: { earlier: HiddenItem[]; later: HiddenItem[] } = { earlier: [], later: [] };
  for (const occurrence of occurrences) {
    if (occurrence.date !== date) continue;
    const edge = windowEdge(occurrence, win);
    if (edge) out[edge].push({ key: occurrenceKey(occurrence.item_id, occurrence.date), occurrence, carried: false });
  }
  // A night is a band, not a card, so it is offered only where its hours before the window are (D52).
  for (const night of nights) {
    const key = occurrenceKey(night.item_id, night.date);
    if (nightHiddenEarlier(date, night, win)) out.earlier.push({ key, occurrence: night, carried: night.date < date });
    else if (nightHiddenLater(date, night, win)) out.later.push({ key, occurrence: night, carried: false });
  }
  out.earlier.sort(compareHidden);
  out.later.sort(compareHidden);
  return out;
}

/**
 * Lay out the occurrences of one day column.
 *
 * `occurrences` may include any dates (the store's lookback day, other days of
 * the week); each is shifted into this column's coordinates and kept only if
 * its plan or actual lands inside the window. Occurrences of this date with
 * nothing inside the window are reported in `earlier` / `later` instead.
 * Background-layer items (nights of sleep) become `bands` instead of items;
 * their planned span is what the other items' occupied time is held against
 * for `conflicts`. A night is offered in `earlier` only for its hours before
 * the window that no band draws, in any column it runs into (last night's
 * spill, D52).
 */
export function layoutColumn(
  date: DateString,
  occurrences: readonly Occurrence[],
  options: LayoutOptions = {},
): ColumnLayout {
  const win = options.window ?? DEFAULT_WINDOW;
  const isBackground = options.isBackground ?? (() => false);
  const nights = occurrences.filter((o) => isBackground(o.type_id));
  const cards = occurrences.filter((o) => !isBackground(o.type_id));
  const bands = nights
    .map((n) => placeBand(n, daysBetween(date, n.date), win))
    .filter((b): b is PlacedBand => b !== null)
    .sort((a, b) => a.plan.start - b.plan.start || a.key.localeCompare(b.key));
  const placed = cards
    .map((occ) => placeOccurrence(date, occ, nights, options, win))
    .filter((p): p is UnlanedItem => p !== null)
    .sort(
      (a, b) =>
        a.extent.start - b.extent.start ||
        b.extent.end - a.extent.end ||
        a.item.key.localeCompare(b.item.key),
    );
  const lanes = assignLanes(placed.map((p) => p.extent));
  const hidden = hiddenItems(date, cards, nights, win);
  return {
    date,
    items: placed.map((p, i) => ({ ...p.item, ...(lanes[i] as Lane) })),
    bands,
    earlier: hidden.earlier,
    later: hidden.later,
  };
}

/**
 * Lay out every day column of a week.
 *
 * An item that {@link layoutColumn} reports as hidden in its own column may
 * still be drawn in another shown column (the first hour of a date sits at the
 * bottom of the previous column, D13). Such an item is dropped from the
 * `earlier` / `later` lists, so each occurrence of a shown date is either drawn
 * or listed, never both. The first column of a view has no previous column to
 * draw it, so it keeps listing them.
 */
export function layoutWeek(
  days: readonly DateString[],
  occurrences: readonly Occurrence[],
  options: LayoutOptions = {},
): ColumnLayout[] {
  const columns = days.map((d) => layoutColumn(d, occurrences, options));
  const drawn = new Set(columns.flatMap((c) => [...c.items.map((item) => item.key), ...c.bands.map((band) => band.key)]));
  // A night is one tab stop: the first shown column that draws it keeps it, the later columns' bands are skipped.
  const seenNights = new Set<string>();
  const withHalves = columns.map((c) => ({
    ...c,
    bands: c.bands.map((band) => {
      const secondHalf = seenNights.has(band.key);
      seenNights.add(band.key);
      return { ...band, secondHalf };
    }),
  }));
  const undrawn = (h: HiddenItem) => !drawn.has(h.key);
  // A copy at the bottom is `ahead` only where the column of its own date is shown and draws it; else it is the only way to reach the item.
  const drawnIn = new Map(columns.map((c) => [c.date, new Set(c.items.map((item) => item.key))] as const));
  const isAhead = (c: ColumnLayout, item: PlacedItem) =>
    item.occurrence.date > c.date && (drawnIn.get(item.occurrence.date)?.has(item.key) ?? false);
  return withHalves.map((c) => ({
    ...c,
    items: c.items.map((item) => (isAhead(c, item) ? { ...item, ahead: true } : item)),
    earlier: c.earlier.filter(undrawn),
    later: c.later.filter(undrawn),
  }));
}
