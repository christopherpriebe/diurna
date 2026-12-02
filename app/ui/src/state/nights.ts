/**
 * Which night an early-morning start belongs to (D52): the wiring of the rules
 * in `lib/nights` to the app's data. At 02:00 on the 13th, a start typed on
 * (or a timer started on) the night dated the 13th is meant for the night
 * that is going on, the one dated the 12th, if that night has no actual yet.
 * The night before can be a stored item or a standing proposal; the answer
 * names which, so the caller logs on it the way that kind is logged.
 *
 * @module
 */
import type { Accessor } from "solid-js";
import type { Occurrence, Proposal } from "../lib/api";
import { type DateString, MINUTES_PER_DAY, type Minutes, addDays, minutesOf } from "../lib/dates";
import { snapActualStart } from "../lib/actual";
import {
  type ClosedBecause,
  EARLY_MORNING_END,
  type NightRef,
  afterNowLabel,
  isEarlyMorning,
  laterNightLabel,
  logsToLabel,
  logsToPreviousNight,
} from "../lib/nights";
import type { RunningTimer } from "../lib/running";
import { standingNights } from "../lib/standing";

/** The night an actual or a timer goes to instead of the one asked for. */
export type NightTarget =
  | { kind: "stored"; itemId: string; date: DateString; plannedStart: Minutes }
  | { kind: "proposal"; proposal: Proposal; date: DateString; plannedStart: Minutes };

/** The night that was asked for: its type, date and planned start, and whether it has an actual already. */
export interface NightQuery extends NightRef {
  /** Item type id; only a background-layer type is a night. */
  typeId: string;
  /** The shown night already has an actual: editing it is about this night, so nothing is redirected. */
  hasActual: boolean;
}

/** What the rule needs of the app. */
export interface NightsDeps {
  /** The current date (moves on at midnight). */
  today: Accessor<DateString>;
  /** The current time, moving once a minute. */
  now: Accessor<Date>;
  /** The stored occurrences of the data range (the whole week in the day view, D81), with their actuals. */
  occurrences: Accessor<readonly Occurrence[]>;
  /** The running timer, if any: a night that is being timed counts as logged. */
  running: Accessor<RunningTimer | null>;
  /** The proposals of the plugins. */
  proposals: Accessor<readonly Proposal[]>;
  /** Whether an item type is drawn on the background layer (a night). */
  isBackground: (typeId: string) => boolean;
}

/** The night rule over the app's data. */
export interface Nights {
  /**
   * The night before `night` that a start at the clock time `typed` belongs
   * to, or `null` when it belongs to `night` itself. `typed` is a clock time
   * (minutes from midnight), or `null` for "now" (a timer starting). The
   * answer is the previous date's night of the same type, a stored one or a
   * standing proposal, only when `night` is tonight's and has no actual,
   * `typed` is before noon, and that previous night has no actual and no
   * running timer.
   */
  previous: (night: NightQuery, typed: Minutes | null) => NightTarget | null;
  /**
   * What to tell the user about a start typed for `night`: that it logs the
   * night before ("Logs to the night of Mon 12"), or that last night is
   * already logged or being timed and this start would be after now; `null`
   * when there is nothing to say.
   */
  note: (night: NightQuery, typed: Minutes) => string | null;
  /**
   * Last night's running timer, when `night` is tonight's (with no actual, in
   * the small hours) and last night, of the same type, is being timed: Start now
   * on tonight's night must not run then, as it would stop that timer and split
   * one night over two dates.
   */
  timing: (night: NightQuery) => RunningTimer | null;
  /**
   * The note for the actual `night` already has, starting at `actualStart` (in
   * the night's own minutes): when that is an early-morning start after now and
   * last night is still open, it is probably last night's and the note says how
   * to move it. `null` otherwise.
   */
  afterNow: (night: NightQuery, actualStart: Minutes) => string | null;
}

/** What the night before allows (see `lastNight` in {@link createNights}). */
type LastNight =
  | { state: "open"; target: NightTarget }
  | { state: "closed"; because: ClosedBecause }
  | { state: "absent" };

/** Create the night rule over `deps`. */
export function createNights(deps: NightsDeps): Nights {
  const nowMinute = () => minutesOf(deps.now());

  /** Whether the running timer is on `o`. */
  const isTimed = (o: Occurrence): boolean => {
    const timer = deps.running();
    return timer !== null && timer.itemId === o.item_id && timer.date === o.date;
  };

  /** The standing proposal of a night of `typeId` dated `date` that no stored item stands in for, as a target. */
  const standingTarget = (date: DateString, typeId: string): NightTarget | null => {
    const standing = standingNights(deps.proposals(), deps.isBackground, deps.occurrences()).find(
      (o) => o.date === date && o.type_id === typeId,
    );
    const proposal = standing && deps.proposals().find((p) => p.context_id === standing.item_id);
    return proposal ? { kind: "proposal", proposal, date, plannedStart: proposal.planned.start } : null;
  };

  /**
   * The night of type `typeId` dated `date`: closed (it has an actual, which
   * comes first, or a timer), else open to log on (its stored item, else its
   * standing proposal), else absent.
   */
  const nightOn = (date: DateString, typeId: string): LastNight => {
    const own = deps.occurrences().filter((o) => o.date === date && o.type_id === typeId);
    if (own.some((o) => o.actual !== null)) return { state: "closed", because: "logged" };
    if (own.some(isTimed)) return { state: "closed", because: "timed" };
    const first = own[0];
    if (first) return { state: "open", target: { kind: "stored", itemId: first.item_id, date, plannedStart: first.planned.start } };
    const target = standingTarget(date, typeId);
    return target ? { state: "open", target } : { state: "absent" };
  };

  /** The night before `night`, of its type. */
  const lastNight = (night: NightQuery): LastNight => nightOn(addDays(night.date, -1), night.typeId);

  /** Whether the rule looks at this start at all: tonight's night, no actual of its own, an early start. */
  const isEarlyStartOnTonight = (night: NightQuery, start: Minutes): boolean =>
    deps.isBackground(night.typeId) && !night.hasActual && logsToPreviousNight(night, start, deps.today());

  /**
   * Where the start typed for `night` would land on that night itself, if that
   * is after now. A start already in the past on tonight's night (an early
   * time typed in the afternoon) is today's and belongs to this night.
   */
  const laterStart = (night: NightQuery, typed: Minutes): Minutes | null => {
    const start = snapActualStart(typed, night.plannedStart);
    return start > nowMinute() ? start : null;
  };

  /** Whether a start (`null`: now, for a timer) is meant for the night before `night`, if that is open. */
  const meantForLastNight = (night: NightQuery, typed: Minutes | null): boolean =>
    typed === null
      ? isEarlyStartOnTonight(night, nowMinute())
      : isEarlyStartOnTonight(night, typed) && laterStart(night, typed) !== null;

  /** Whether the actual of `night` that starts at `actualStart` is an early start on tonight's night that is still to come. */
  const isEarlyActualAfterNow = (night: NightQuery, actualStart: Minutes): boolean =>
    deps.isBackground(night.typeId) &&
    night.date === deps.today() &&
    isEarlyMorning(actualStart - MINUTES_PER_DAY) &&
    night.plannedStart >= EARLY_MORNING_END &&
    actualStart > nowMinute();

  return {
    previous: (night, typed) => {
      if (!meantForLastNight(night, typed)) return null;
      const last = lastNight(night);
      return last.state === "open" ? last.target : null;
    },
    note: (night, typed) => {
      if (!isEarlyStartOnTonight(night, typed)) return null;
      const later = laterStart(night, typed);
      if (later === null) return null;
      const last = lastNight(night);
      switch (last.state) {
        case "open":
          return logsToLabel(last.target.date);
        case "closed":
          return laterNightLabel(night.date, later, last.because);
        case "absent":
          return null;
      }
    },
    timing: (night) => {
      const timer = deps.running();
      if (!timer || !isEarlyStartOnTonight(night, nowMinute())) return null;
      const timed = deps.occurrences().find((o) => o.item_id === timer.itemId && o.date === timer.date);
      return timed && timed.type_id === night.typeId && timer.date === addDays(night.date, -1) ? timer : null;
    },
    afterNow: (night, actualStart) =>
      isEarlyActualAfterNow(night, actualStart) && lastNight(night).state === "open" ? afterNowLabel(night.date, actualStart) : null,
  };
}
