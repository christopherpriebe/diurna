/**
 * The fill commands of the demo api: the plan, applying it, declining a block
 * and the block loads. The reads are `fillPlan`'s; this module adds the clock
 * and the undo steps, with the real store's labels and rules:
 *
 * - `applyFill` links what the *current* plan still proposes (matched on todo,
 *   item and date, a todo once), as one undo step, "Plan todos into blocks",
 *   and leaves the rest as `skipped`; with nothing to link it records no step.
 * - `skipFill` ("Not in this block") is one undo step; asking again changes
 *   nothing and records none. It checks that the todo and the item exist.
 * - A malformed date is `invalid` before anything changes.
 *
 * @module
 */
import { type Api, ApiError, type Assignment } from "../lib/api";
import type { DemoContext } from "./context";
import { blockLoadsOf, fillPlanOf, fillSkipKey } from "./fillPlan";
import { checkDate } from "./todoCommands";

type FillApi = Pick<Api, "fillPlan" | "applyFill" | "skipFill" | "blockLoads">;

/** The fill commands over `ctx`. */
export function fillCommands(ctx: DemoContext): FillApi {
  const { state } = ctx;
  const plan = () => {
    const { today, now } = ctx.moment();
    return fillPlanOf(state, today, now);
  };
  return {
    fillPlan: async () => structuredClone(plan()),
    applyFill: async (assignments) => {
      assignments.forEach((a) => checkDate(a.date));
      const current = plan().assignments;
      const linked: Assignment[] = [];
      const skipped: Assignment[] = [];
      for (const wanted of assignments) {
        const proposed = current.find((a) => a.todo_id === wanted.todo_id && a.item_id === wanted.item_id && a.date === wanted.date);
        if (proposed && !linked.some((a) => a.todo_id === wanted.todo_id)) linked.push(proposed);
        else skipped.push(wanted);
      }
      if (linked.length > 0) {
        ctx.record("Plan todos into blocks");
        for (const a of linked) {
          const todo = state.todos.find((t) => t.id === a.todo_id);
          if (todo) todo.link = { item_id: a.item_id, date: a.date };
        }
      }
      return structuredClone({ linked, skipped, undo_step: null });
    },
    skipFill: async (todoId, itemId, date) => {
      checkDate(date);
      if (!state.todos.some((t) => t.id === todoId)) throw new ApiError("not_found", `no todo ${todoId}`);
      ctx.item(itemId);
      const key = fillSkipKey(todoId, itemId, date);
      if (state.fillSkips.includes(key)) return;
      ctx.record("Not in this block");
      state.fillSkips.push(key);
    },
    blockLoads: async (from, to) => {
      checkDate(from);
      checkDate(to);
      const { today, now } = ctx.moment();
      return structuredClone(blockLoadsOf(state, from, to, today, now));
    },
  };
}
