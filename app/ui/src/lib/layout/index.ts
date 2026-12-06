/**
 * Week-grid geometry: maps occurrences to positioned boxes per day column.
 * Pure and framework-free; the scale comes from the Ink direction of
 * `docs/design/DiurnaWeek.dc.html` (`H = 36`). The window is the whole day plus
 * the hour past midnight, `0..1500`, scrolled over in a container (D53); the
 * design's own `T0 = 360`, `T1 = 1500` is `DESIGN_WINDOW`, where the grid opens.
 *
 * # Coordinates
 *
 * A column for date `C` draws minutes `window.start..window.end` of `C`'s own
 * clock. The default window runs from midnight to 1:00 the next morning, so
 * minutes 1440..1500 of `C` are the first hour of the following day (drawn
 * again at the top of that day's own column). An occurrence on
 * date `D` has its spans in `D`'s minutes; for column `C` they are shifted by
 * `(D - C) * 1440` and clipped to the window. That one rule covers every case:
 *
 * - an item that crosses midnight appears in the column of its own date and,
 *   if its tail reaches into the next day, again in the next column;
 * - the previous day's item that the store returns as lookback is drawn only
 *   where it reaches into a column, never as a day of its own;
 * - an item at 00:30 of the following day sits at the bottom of this column;
 * - items entirely outside the window produce no box; the column lists the ones
 *   of its own date as `earlier` / `later` so the UI can still reach them (D17).
 *   With the whole-day window that is only what starts at 1:00 the next day or
 *   later, or before midnight of its own date.
 *
 * # Layout of this module
 *
 * 1. `window`: the window and sizing constants;
 * 2. `clip`: clipping and shifting spans into boxes ({@link clipSpan});
 * 3. `lanes`: overlap lanes ({@link assignLanes});
 * 4. `text`: where the text goes inside a box ({@link textLayout});
 * 5. `column`: columns and weeks ({@link layoutColumn}, {@link layoutWeek});
 * 6. `offWindow`: items with no box because they lie beyond the window ({@link windowEdge});
 * 7. `now`: the now line and muting of past plans ({@link nowPlacement}, {@link planEnded});
 * 8. `overhead`: the attachments of an item and its conflicts with sleep ({@link placeAttachments}, {@link placeConflicts});
 * 9. `bands`: nights of sleep as continuous bands ({@link placeBand});
 * 10. `scroll`: where the grid opens, what a selection reveals, how a drag
 *     scrolls ({@link initialScrollTop}, {@link revealScrollTop}, {@link edgeScrollDelta});
 * 11. `gutter`: which hour labels are left out ({@link hourLabelHidden}).
 *
 * Lane packing uses the occupied span (plan plus overhead) where the plugins
 * computed one, as the prototype does; conflicts are the minutes of that span
 * inside a night's plan (`lib/conflict`).
 */
export * from "./bands";
export * from "./clip";
export * from "./column";
export * from "./gutter";
export * from "./lanes";
export * from "./now";
export * from "./offWindow";
export * from "./overhead";
export * from "./scroll";
export * from "./text";
export * from "./window";
