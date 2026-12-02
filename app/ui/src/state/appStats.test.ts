import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";
import { ApiError, type BlockLoad, type Occurrence } from "../lib/api";
import { statRows } from "../lib/weekStats";
import { BLOCK_TYPE_ID } from "../lib/todos";
import { deferred, tick } from "../test/async";
import { createFakeApi } from "../test/fakeApi";
import { makeOccurrence, wednesdayClock } from "../test/fixtures";
import { makeBlockLoad } from "../test/todoFixtures";
import { createAppState } from "./app";

const THIS_WEEK = makeBlockLoad("a", "2026-10-13", { linked_done: 1, linked_open: 1 });
const THIS_OCC = makeOccurrence("a", "2026-10-13", [540, 600], { type_id: BLOCK_TYPE_ID });
const NEXT_WEEK = makeBlockLoad("b", "2026-10-20", { linked_done: 3, linked_open: 3 });
const NEXT_OCC = [
  makeOccurrence("b", "2026-10-20", [540, 600], { type_id: BLOCK_TYPE_ID }),
  makeOccurrence("c", "2026-10-21", [540, 600], { type_id: BLOCK_TYPE_ID }),
];

/** The api answers the first week at once and holds the answers for the next week until the test lets them go. */
function setup() {
  const pendingLoads = deferred<BlockLoad[]>();
  const pendingOccurrences = deferred<Occurrence[]>();
  const api = createFakeApi({
    overrides: {
      blockLoads: (from) => (from >= "2026-10-19" ? pendingLoads.promise : Promise.resolve([THIS_WEEK])),
      occurrences: (from) => (from >= "2026-10-18" ? pendingOccurrences.promise : Promise.resolve([THIS_OCC])),
    },
  });
  return { api, pendingLoads, pendingOccurrences };
}

/** The counts the stats show: task blocks, then the todos done and linked. */
const counts = (app: ReturnType<typeof createAppState>) => {
  const { blockCount, todosDone, todosLinked } = app.stats();
  return [blockCount, todosDone, todosLinked];
};

describe("the week stats' todos in blocks", () => {
  for (const order of ["loads first", "occurrences first"] as const) {
    it(`never mixes two weeks while stepping on (${order})`, async () => {
      const { api, pendingLoads, pendingOccurrences } = setup();
      await createRoot(async (dispose) => {
        const app = createAppState(api, wednesdayClock);
        await tick();
        const firstWeek = app.stats();
        expect(counts(app)).toEqual([1, 1, 2]);

        app.view.next();
        await tick();
        expect(app.stats()).toBe(firstWeek);

        if (order === "loads first") {
          pendingLoads.resolve([NEXT_WEEK]);
          await tick();
          expect(app.stats()).toBe(firstWeek); // the new week's loads wait for the new week's occurrences
          pendingOccurrences.resolve(NEXT_OCC);
        } else {
          pendingOccurrences.resolve(NEXT_OCC);
          await tick();
          expect(app.stats()).toBe(firstWeek); // the new week's occurrences wait for the new week's loads
          pendingLoads.resolve([NEXT_WEEK]);
        }
        await tick();
        expect(app.weekData().week).toBe("2026-10-19");
        expect(counts(app)).toEqual([2, 3, 6]);
        dispose();
      });
    });
  }

  it("shows the new week without a todo row once the read for it has failed", async () => {
    const { api, pendingLoads, pendingOccurrences } = setup();
    await createRoot(async (dispose) => {
      const app = createAppState(api, wednesdayClock);
      await tick();
      expect(counts(app)).toEqual([1, 1, 2]);

      app.view.next();
      pendingOccurrences.resolve(NEXT_OCC);
      await tick();
      expect(counts(app)).toEqual([1, 1, 2]); // still waiting for the loads
      pendingLoads.reject(new ApiError("internal", "boom"));
      await tick();
      expect(counts(app)).toEqual([2, 0, 0]);
      expect(statRows(app.stats()).map((r) => r.label)).toEqual(["Task blocks"]);
      dispose();
    });
  });
});
