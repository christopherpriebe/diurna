import { describe, expect, it } from "vitest";
import { emptyFillPlan, makeBlockLoad, makeTodo } from "./todoFixtures";
import { createTodoApi } from "./todoApi";
import { createFakeApi } from "./fakeApi";

const assignment = { todo_id: "a", item_id: "b1", date: "2026-10-15", minutes: 30, late: false };

describe("the fill in the api doubles", () => {
  it("proposes nothing and has no block loads by default", async () => {
    for (const api of [createFakeApi(), createTodoApi().api]) {
      expect(await api.fillPlan()).toEqual(emptyFillPlan());
      expect(await api.blockLoads("2026-10-12", "2026-10-18")).toEqual([]);
    }
  });

  it("answers with the plan and loads a test sets, from the start or later", async () => {
    const plan = emptyFillPlan({ assignments: [assignment] });
    const loads = [makeBlockLoad("b1", "2026-10-15")];
    const double = createTodoApi({ plan, blockLoads: loads });
    expect(await double.api.fillPlan()).toEqual(plan);
    expect(await double.api.blockLoads("2026-10-12", "2026-10-18")).toEqual(loads);

    double.setPlan(emptyFillPlan({ unplaced: [{ todo_id: "a", reason: "too_big" }] }));
    double.setBlockLoads([]);
    expect((await double.api.fillPlan()).unplaced).toHaveLength(1);
    expect(await double.api.blockLoads("2026-10-12", "2026-10-18")).toEqual([]);
  });

  it("links what applyFill is given and records the calls", async () => {
    const double = createTodoApi({ todos: [makeTodo("a", { estimate_min: 30 })] });
    await expect(double.api.applyFill([assignment])).resolves.toEqual({ linked: [assignment], skipped: [], undo_step: null });
    expect(double.todos()[0]?.link).toEqual({ item_id: "b1", date: "2026-10-15" });
    await double.api.skipFill("a", "b1", "2026-10-15");
    expect(double.calls("applyFill")).toEqual([[[assignment]]]);
    expect(double.calls("skipFill")).toEqual([["a", "b1", "2026-10-15"]]);
  });
});
