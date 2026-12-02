/**
 * The sidebar's todo lists for the demo state, grouped like the real store:
 * one tree per root todo, placed by `todoTree`.
 *
 * @module
 */
import type { TodoGroups } from "../lib/api";
import type { DateString, Minutes } from "../lib/dates";
import type { DemoState } from "./store";
import { todoForest } from "./todoTree";

/** The todo lists as of `today` and `now` (minutes after its midnight). */
export function todoGroups(state: DemoState, today: DateString, now: Minutes): TodoGroups {
  const forest = todoForest(state, today, now);
  return structuredClone({
    open_count: state.todos.filter((t) => !t.done).length,
    done_count: forest.doneCount,
    carried_trees: forest.carried,
    inbox_trees: forest.inbox,
    scheduled_trees: forest.scheduled,
    done_recent_trees: forest.doneRecent,
  });
}
