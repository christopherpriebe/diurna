/**
 * The fill: which todo goes into which open block. A TypeScript twin of the
 * pure `diurna_core::tasks::fill`; both run the cases in
 * `crates/diurna-core/tests/fill_cases.json` (see `fill.test.ts`), so the demo
 * proposes what the real app would.
 *
 * Nothing here knows about the demo state: the caller turns todos into
 * {@link FillUnit}s (with their *effective* due date and priority) and open
 * blocks into {@link FillTarget}s (with their capacity worked out), and gets
 * back a {@link FillResult}. The field names are the case file's, which are the
 * Rust types' (`unit_id`, `estimate_min`), not the wire types' (`todo_id`).
 *
 * @module
 */
import type { Priority, UnplacedReason } from "../lib/api";
import { type DateString, daysBetween } from "../lib/dates";
import { PRIORITY_RANK } from "../lib/todos";
import { compareText } from "./compare";

/** How many days ahead of today blocks are considered; decides `no_space_before_due` over `no_space`. */
export const FILL_HORIZON_DAYS = 14;

/** One piece of work to place: an open leaf todo that has an estimate. */
export interface FillUnit {
  id: string;
  /** Placed whole; at least one minute. */
  estimate_min: number;
  /** Effective due date: the earliest of its own and its ancestors'. */
  due: DateString | null;
  /** Effective priority. */
  priority: Priority;
  /** Creation order, the last tie-breaker (lower first). */
  position: number;
}

/** One open block occurrence that can take work. */
export interface FillTarget {
  item_id: string;
  date: DateString;
  /** Minutes after midnight; orders blocks on the same day. */
  start_min: number;
  /** The full remaining length, used to tell whether a unit could ever fit. */
  remaining_min: number;
  /** Minutes still free after the work already linked. */
  capacity_min: number;
}

/** A block the user declined for a unit. */
export interface FillSkip {
  unit_id: string;
  item_id: string;
  date: DateString;
}

/** A proposal to put a unit into a target. */
export interface FillAssignment {
  unit_id: string;
  item_id: string;
  date: DateString;
  /** The unit's estimate. */
  minutes: number;
  /** Whether the date is after the unit's due date. */
  late: boolean;
}

/** A unit that got no placement, and why. */
export interface FillNotPlaced {
  unit_id: string;
  reason: UnplacedReason;
}

/** The result of {@link fill}, both lists in the order of rule 1. */
export interface FillResult {
  assignments: FillAssignment[];
  unplaced: FillNotPlaced[];
}

/** The sort key of rule 1: due date (overdue counts as today, none last), priority (high first), position, id. */
function compareUrgency(a: FillUnit, b: FillUnit, today: DateString): number {
  const dueOf = (u: FillUnit): DateString => (u.due !== null && u.due > today ? u.due : today);
  return (
    Number(a.due === null) - Number(b.due === null) ||
    compareText(dueOf(a), dueOf(b)) ||
    PRIORITY_RANK[b.priority] - PRIORITY_RANK[a.priority] ||
    a.position - b.position ||
    compareText(a.id, b.id)
  );
}

/** Why `unit` could not be placed (rule 6). */
function reasonFor(unit: FillUnit, targets: readonly FillTarget[], today: DateString): UnplacedReason {
  if (targets.length > 0 && targets.every((t) => unit.estimate_min > t.remaining_min)) return "too_big";
  return unit.due !== null && daysBetween(today, unit.due) <= FILL_HORIZON_DAYS ? "no_space_before_due" : "no_space";
}

/**
 * Proposes where to put `units` among `targets`, with the rules of
 * `diurna_core::tasks::fill`:
 *
 * 1. units are taken by due date, priority, position and id;
 * 2. pass 1 puts each into the first target (in date, start, id order) that is
 *    not skipped for it, falls on or before its due date (an overdue unit may
 *    use today, and a unit without one any day) and has room, and lowers that
 *    target's capacity;
 * 3. pass 2 puts a unit that is still unplaced and has a due date into the
 *    first non-skipped target *after* it with room, marked late;
 * 4. nothing is split; the rest is unplaced with a reason, `too_big` if it is
 *    larger than every target's full remaining length.
 *
 * The inputs are not changed.
 */
export function fill(
  units: readonly FillUnit[],
  targets: readonly FillTarget[],
  skips: readonly FillSkip[],
  today: DateString,
): FillResult {
  const skipped = new Set(skips.map((s) => `${s.unit_id}|${s.item_id}|${s.date}`));
  const order = [...units].sort((a, b) => compareUrgency(a, b, today));
  const free = targets
    .map((t) => ({ ...t }))
    .sort((a, b) => compareText(a.date, b.date) || a.start_min - b.start_min || compareText(a.item_id, b.item_id));

  const place = (unit: FillUnit, allowed: (date: DateString) => boolean): FillAssignment | null => {
    const target = free.find(
      (t) => allowed(t.date) && t.capacity_min >= unit.estimate_min && !skipped.has(`${unit.id}|${t.item_id}|${t.date}`),
    );
    if (!target) return null;
    target.capacity_min -= unit.estimate_min;
    return {
      unit_id: unit.id,
      item_id: target.item_id,
      date: target.date,
      minutes: unit.estimate_min,
      late: unit.due !== null && target.date > unit.due,
    };
  };

  // Pass 1: on time. An overdue unit may use today (and is then late).
  const placed: (FillAssignment | null)[] = order.map((unit) => {
    const limit = unit.due === null ? null : unit.due > today ? unit.due : today;
    return place(unit, (date) => limit === null || date <= limit);
  });
  // Pass 2: late, after the due date.
  order.forEach((unit, i) => {
    const due = unit.due;
    if (placed[i] === null && due !== null) placed[i] = place(unit, (date) => date > due);
  });

  const result: FillResult = { assignments: [], unplaced: [] };
  order.forEach((unit, i) => {
    const assignment = placed[i];
    if (assignment) result.assignments.push(assignment);
    else result.unplaced.push({ unit_id: unit.id, reason: reasonFor(unit, targets, today) });
  });
  return result;
}
