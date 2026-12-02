/**
 * The fill's reads over the demo state, mirroring the real store
 * (`diurna-store/src/fill.rs`): the load of each block occurrence and the plan
 * the pure {@link fill} makes from the pool of todos and the open blocks.
 * Nothing here changes the state. The per-todo facts (effective due date and
 * priority, covering link, open leaf) come from `todoForest`, the same read
 * that places the sidebar's trees, so the pool and the sidebar cannot disagree.
 *
 * - **Pool:** open leaves (no open children) that no link to an occurrence
 *   that has not ended covers, which includes carried-over ones (among them
 *   those whose block ended earlier today); only those with an estimate are
 *   offered.
 * - **Targets:** open `core/block` occurrences from today to
 *   {@link FILL_HORIZON_DAYS} days ahead that have not ended.
 * - **Capacity:** the block's remaining length less the remaining estimate of
 *   the open todos linked to it (see {@link remainingEstimate}).
 * - **Skips:** only those dated today or later count.
 *
 * @module
 */
import type { Assignment, BlockLoad, FillPlan, Occurrence } from "../lib/api";
import { type DateString, type Minutes, MINUTES_PER_DAY, addDays, daysBetween } from "../lib/dates";
import { BLOCK_OPEN_KEY, BLOCK_TYPE_ID, CORE_PLUGIN_ID } from "../lib/todos";
import { mergedFields } from "./fieldValues";
import { FILL_HORIZON_DAYS, type FillSkip, type FillTarget, type FillUnit, fill } from "./fill";
import { expand } from "./occurrences";
import type { DemoState } from "./store";
import { type DerivedTodo, todoForest } from "./todoTree";

/** The key of a skip in {@link DemoState.fillSkips}. */
export const fillSkipKey = (todoId: string, itemId: string, date: DateString): string => `${todoId}|${itemId}|${date}`;

/** What the todos linked to one occurrence add up to. */
interface LinkedWork {
  /** Open leaves the occurrence covers. */
  open: number;
  /** Done leaves it covers. */
  done: number;
  /** The remaining estimate of the open todos linked to it. */
  remaining: number;
}

/** Whether the merged plan fields of an occurrence switch `open` on (a day's value over the series', like the store). */
function isOpen(state: DemoState, itemId: string, date: DateString): boolean {
  const core = mergedFields(state, itemId, date).find((d) => d.plugin === CORE_PLUGIN_ID);
  const value = core?.plan.find((f) => f.key === BLOCK_OPEN_KEY)?.value;
  return value !== undefined && "flag" in value && value.flag;
}

/**
 * The minutes of work still to do for the open linked todo `j`: the estimates
 * of the open leaves its link covers (a descendant with a link of its own
 * goes with that link). A parent that covers leaves but none with an estimate
 * counts its own estimate, the guess; one that covers no open leaf counts
 * nothing, so work linked elsewhere is never counted twice. A leaf counts its
 * own estimate, or zero without one.
 */
function remainingEstimate(j: DerivedTodo): number {
  const guess = j.todo.estimate_min ?? 0;
  if (j.openLeaf) return guess;
  let coversLeaves = false;
  let parts: number | null = null;
  const stack = j.children.filter((c) => !c.todo.done);
  for (let c = stack.pop(); c; c = stack.pop()) {
    if (c.todo.link) continue;
    if (c.openLeaf) {
      coversLeaves = true;
      if (c.todo.estimate_min !== null) parts = (parts ?? 0) + c.todo.estimate_min;
    } else stack.push(...c.children.filter((k) => !k.todo.done));
  }
  return parts ?? (coversLeaves ? guess : 0);
}

/** For each occurrence any todo is linked to (`item|date`), the leaves it covers and the remaining estimate linked to it. */
function linkedWork(derived: ReadonlyMap<string, DerivedTodo>): Map<string, LinkedWork> {
  const work = new Map<string, LinkedWork>();
  const entry = (link: { item_id: string; date: DateString }): LinkedWork => {
    const key = `${link.item_id}|${link.date}`;
    const found = work.get(key) ?? { open: 0, done: 0, remaining: 0 };
    work.set(key, found);
    return found;
  };
  for (const f of derived.values()) {
    const link = f.cover?.link;
    if (!link) continue;
    if (f.todo.done) {
      if (f.children.length === 0) entry(link).done++;
    } else if (f.openLeaf) entry(link).open++;
  }
  for (const f of derived.values()) {
    if (!f.todo.done && f.todo.link) entry(f.todo.link).remaining += remainingEstimate(f);
  }
  return work;
}

/** What is left of `occurrence` as of `now` minutes after midnight of `today`. */
function remainingMin(occurrence: Occurrence, today: DateString, now: Minutes): number {
  const offset = daysBetween(today, occurrence.date) * MINUTES_PER_DAY;
  const start = offset + occurrence.planned.start;
  const end = offset + occurrence.planned.end;
  return Math.max(0, end - Math.max(start, now));
}

/**
 * The load of every `core/block` occurrence dated `from..=to`, open or not, in
 * date and start order, as of `today` and `now` (minutes after local midnight
 * of `today`).
 */
export function blockLoadsOf(state: DemoState, from: DateString, to: DateString, today: DateString, now: Minutes): BlockLoad[] {
  return loadsFrom(state, todoForest(state, today, now).derived, from, to, today, now);
}

/** {@link blockLoadsOf} over todo facts the caller has already derived. */
function loadsFrom(
  state: DemoState,
  derived: ReadonlyMap<string, DerivedTodo>,
  from: DateString,
  to: DateString,
  today: DateString,
  now: Minutes,
): BlockLoad[] {
  const work = linkedWork(derived);
  return expand(state, from, to)
    .filter((o) => o.type_id === BLOCK_TYPE_ID && o.date >= from)
    .map((o) => {
      const linked = work.get(`${o.item_id}|${o.date}`) ?? { open: 0, done: 0, remaining: 0 };
      const remaining = remainingMin(o, today, now);
      return {
        item_id: o.item_id,
        title: o.title,
        date: o.date,
        start_min: o.planned.start,
        end_min: o.planned.end,
        open: isOpen(state, o.item_id, o.date),
        linked_open: linked.open,
        linked_done: linked.done,
        planned_min: Math.max(0, o.planned.end - o.planned.start),
        remaining_min: remaining,
        assigned_min: linked.remaining,
        free_min: Math.max(0, remaining - linked.remaining),
      };
    });
}

/** The plan as of `today` and `now`: where the pool's todos would go, who is left out and the open blocks looked at. */
export function fillPlanOf(state: DemoState, today: DateString, now: Minutes): FillPlan {
  const derived = todoForest(state, today, now).derived;
  const blocks = loadsFrom(state, derived, today, addDays(today, FILL_HORIZON_DAYS), today, now).filter((b) => b.open && b.remaining_min > 0);
  const targets: FillTarget[] = blocks.map((b) => ({
    item_id: b.item_id,
    date: b.date,
    start_min: Math.max(0, b.start_min),
    remaining_min: b.remaining_min,
    capacity_min: b.free_min,
  }));
  const units: FillUnit[] = [...derived.values()]
    .filter((f) => f.inPool && f.todo.estimate_min !== null)
    .map((f) => ({ id: f.todo.id, estimate_min: f.todo.estimate_min ?? 0, due: f.due, priority: f.priority, position: f.index }));
  const skips: FillSkip[] = state.fillSkips.flatMap((k) => {
    const [unit_id, item_id, date] = k.split("|");
    return unit_id !== undefined && item_id !== undefined && date !== undefined && date >= today ? [{ unit_id, item_id, date }] : [];
  });
  const result = fill(units, targets, skips, today);
  const assignments: Assignment[] = result.assignments.map((a) => ({
    todo_id: a.unit_id,
    item_id: a.item_id,
    date: a.date,
    minutes: a.minutes,
    late: a.late,
  }));
  return { assignments, unplaced: result.unplaced.map((n) => ({ todo_id: n.unit_id, reason: n.reason })), blocks };
}
