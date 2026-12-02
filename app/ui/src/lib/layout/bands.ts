/**
 * The sleep band: occurrences of a background-layer item type (a night of
 * sleep) are not cards but one continuous tinted band that runs through the
 * columns it spans, with a ruled line at bedtime and at wake-up. The logged
 * night is a darker fill over the plan.
 */
import type { Occurrence } from "../api";
import { occurrenceKey } from "../detailLabel";
import { isStandingNight } from "../standing";
import { MINUTES_PER_DAY, type Minutes } from "../dates";
import { type Box, clipSpan, shiftSpan } from "./clip";
import type { GridWindow } from "./window";

/**
 * The rules of a logged night in one column: the real bedtime and wake time,
 * where they fall (D29 draws them on the plan until a night is logged).
 */
export interface LoggedMarks {
  /** The real bedtime is in this column: draw the rule along the top of the logged fill. */
  bedRule: boolean;
  /** The real wake time is in this column: draw the rule along its bottom. */
  wakeRule: boolean;
  /** Minute of the day the label shows: the wake time when it is in this column, else the bedtime. */
  labelMinute: number;
}

/** One night as drawn in one day column. */
export interface PlacedBand {
  /** `itemId@date`, unique within the column. */
  key: string;
  occurrence: Occurrence;
  /** The planned night inside this column. */
  plan: Box;
  /** The logged night inside this column, if any. */
  actual: Box | null;
  /** The plan's own rules and label are drawn: false once the night has an actual, in every column (the logged fill carries them where it is, and a column it is not in has none). */
  planMarks: boolean;
  /** Rules and label of the logged night; `null` while it has no actual in this column, or none of its rules (a copy of its first hour). The plan's own rules and label are then not drawn. */
  logged: LoggedMarks | null;
  /** The bedtime is not in this column, or the night runs in from above the window: the accessible name says "continued". */
  continued: boolean;
  /** The bedtime is in this column (see {@link bedColumnShift}): draw the rule along the top edge. */
  bedRule: boolean;
  /** The wake time is in this column: draw the rule along the bottom edge. */
  wakeRule: boolean;
  /** Minute of the day the label shows: the bedtime when `bedRule`, else the wake time. */
  labelMinute: number;
  /** The column has a rule of the plan to name (`bedRule` or `wakeRule`): the label is drawn only then, so a copy of the night's first hour in the column before shows none. */
  labelled: boolean;
  /** The night is a standing proposal, not stored: drawn like a plan, but not (yet) something to open. */
  proposal: boolean;
  /** An earlier column of the view already shows this night (set by `layoutWeek`): the band is not a tab stop of its own, so a night is one tab stop. */
  secondHalf: boolean;
}

/**
 * The column shift (see {@link placeBand}) of the column that owns the
 * bedtime `start`, a minute in the night's own frame. A bedtime belongs to
 * exactly one column, so a night names it once:
 *
 * - the night's own column, for a bedtime inside it (up to the window's end,
 *   so 12:30am drawn in the last hour of the evening column is still the
 *   evening's) and for exactly midnight (1440), where the evening column's
 *   bottom edge meets the next column's top;
 * - the column before, for a night filed under the morning it starts on
 *   (`start` 0 or less): that midnight is the evening column's 1440;
 * - the column of the calendar day it falls in, for a bedtime past the window
 *   (2am as 1560 is Tuesday's, not Monday's); exactly midnight of a later day
 *   (2880) is still the earlier column's. The last-hour rule of the first
 *   bullet is for the night's own column only: past 2880 the column before
 *   draws the first hour of the bedtime as a copy, without a rule or label.
 */
export function bedColumnShift(start: Minutes, win: GridWindow): number {
  if (start > 0 && start < win.end) return 0;
  return -(Math.ceil(start / MINUTES_PER_DAY) - 1);
}

/**
 * Place a night in the column `shift` days away from its date, or `null` if
 * none of its plan is inside the window. A night filed under a date may start
 * at or after 1440 (a late bedtime) or end in the next days; the column shift
 * covers both. A logged night carries its own rules: the bedtime and wake
 * time follow what happened, not the plan.
 */
export function placeBand(occurrence: Occurrence, shift: number, win: GridWindow): PlacedBand | null {
  const planBox = clipSpan(shiftSpan(occurrence.planned, shift), win);
  const actual = occurrence.actual ? clipSpan(shiftSpan(occurrence.actual, shift), win) : null;
  const loggedBox = actual && actual.height > 0 ? actual : null;
  // The logged night can be where the plan is not (planned 2am to 10am, logged from 11pm): the band is then drawn at the logged box, which carries the rules.
  const plan = planBox ?? loggedBox;
  if (!plan) return null;
  // The column is not the one with the bedtime (an earlier night's wake, a copy of a later night's first hour, or a night filed at 0:00 here), or the night runs in from above the window. Where only the logged box is drawn, the bedtime is the logged one.
  const bedSpan = planBox === null && occurrence.actual ? occurrence.actual : occurrence.planned;
  const continued = shift !== bedColumnShift(bedSpan.start, win) || plan.cutTop;
  const bedRule = planBox !== null && !continued;
  const wakeRule = planBox !== null && !planBox.cutBottom;
  let logged: LoggedMarks | null = null;
  if (loggedBox) {
    // The real bedtime may fall after midnight, in a later column than the night's date.
    const bed = occurrence.actual !== null && shift === bedColumnShift(occurrence.actual.start, win) && !loggedBox.cutTop;
    const wake = !loggedBox.cutBottom;
    if (bed || wake) logged = { bedRule: bed, wakeRule: wake, labelMinute: wake ? loggedBox.end : loggedBox.start };
  }
  return {
    key: occurrenceKey(occurrence.item_id, occurrence.date),
    occurrence,
    plan,
    actual: loggedBox,
    logged,
    planMarks: occurrence.actual === null,
    continued,
    bedRule,
    wakeRule,
    labelMinute: bedRule ? plan.start : plan.end,
    labelled: bedRule || wakeRule,
    proposal: isStandingNight(occurrence),
    secondHalf: false,
  };
}
