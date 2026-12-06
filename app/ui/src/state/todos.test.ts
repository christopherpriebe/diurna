import { createRoot, createSignal } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import { ApiError, type Assignment, type TodoGroups } from "../lib/api";
import { deferred, tick } from "../test/async";
import { createTodoApi } from "../test/todoApi";
import { emptyFillPlan, emptyGroups, makeBlockLoad, makeTodo } from "../test/todoFixtures";
import { createTodos } from "./todos";

const EMPTY: TodoGroups = emptyGroups();

describe("createTodos", () => {
  it("loads the lists at start and counts the open todos", async () => {
    const { api } = createTodoApi({ todos: [makeTodo("a"), makeTodo("b"), makeTodo("c", { done: true })] });
    await createRoot(async (dispose) => {
      const todos = createTodos(api, () => "2026-10-14");
      expect(todos.groups()).toBeNull();
      await tick();
      expect(todos.groups()?.inbox.map((n) => n.id)).toEqual(["a", "b"]);
      expect(todos.openCount()).toBe(2);
      expect(todos.loads()).toBe(1);
      dispose();
    });
  });

  it("reads the lists again after every action, also a refused one", async () => {
    const { api, calls } = createTodoApi({
      todos: [makeTodo("a")],
      overrides: {
        setTodoDone: async () => {
          throw new ApiError("not_found", "gone");
        },
      },
    });
    await createRoot(async (dispose) => {
      const todos = createTodos(api, () => "2026-10-14");
      await tick();
      expect(calls("todoGroups")).toHaveLength(1);

      expect(await todos.add("  new  ")).toBe(true);
      await tick();
      expect(calls("addTaskLine")).toEqual([["new", null, null]]);
      expect(calls("todoGroups")).toHaveLength(2);
      expect(todos.openCount()).toBe(2);

      expect(await todos.setDone("a", true)).toBe(false);
      expect(todos.error()).toBe("gone");
      await tick();
      expect(calls("todoGroups")).toHaveLength(3);
      expect(todos.error()).toBe("gone"); // a successful reload does not hide the refused action

      expect(await todos.unlink("a")).toBe(true);
      expect(todos.error()).toBeNull();
      expect(await todos.clearDone()).toBe(true);
      await tick();
      expect(calls("unlinkTodo")).toEqual([["a"]]);
      expect(calls("clearDoneTodos")).toHaveLength(1);
      dispose();
    });
  });

  it("sends the typed line whole and toasts what the backend could not use", async () => {
    const show = vi.fn();
    const { api, calls, todos: stored } = createTodoApi({ todos: [] });
    await createRoot(async (dispose) => {
      const todos = createTodos(api, () => "2026-10-14", { show });
      expect(await todos.add("Write report due fri !high 1h30")).toBe(true);
      expect(calls("addTaskLine")).toEqual([["Write report due fri !high 1h30", null, null]]);
      // 2026-10-14 is a Wednesday, so Friday is the 16th.
      expect(stored()[0]).toMatchObject({ text: "Write report", due: "2026-10-16", priority: "high", estimate_min: 90 });
      expect(show).not.toHaveBeenCalled();

      expect(await todos.add("Plan 0m")).toBe(true);
      expect(show).toHaveBeenCalledTimes(1);
      expect(stored()[1]?.text).toBe("Plan 0m");
      dispose();
    });
  });

  it("does not call the api for a blank todo", async () => {
    const { api, calls } = createTodoApi();
    await createRoot(async (dispose) => {
      const todos = createTodos(api, () => "2026-10-14");
      expect(await todos.add("   ")).toBe(false);
      expect(calls("addTaskLine")).toEqual([]);
      dispose();
    });
  });

  it("updates and deletes a todo, reading the lists again, and ignores a blank new text", async () => {
    const { api, calls, todos: stored } = createTodoApi({ todos: [makeTodo("a"), makeTodo("b")] });
    await createRoot(async (dispose) => {
      const todos = createTodos(api, () => "2026-10-14");
      await tick();
      const fields = { text: "  Renamed ", due: "2026-10-20", priority: "high" as const, estimate_min: 45 };
      expect(await todos.update("a", fields)).toBe(true);
      await tick();
      expect(calls("updateTask")).toEqual([["a", { ...fields, text: "Renamed" }]]);
      expect(todos.groups()?.inbox.map((n) => n.todo.text)).toContain("Renamed");

      expect(await todos.update("a", { ...fields, text: "   " })).toBe(false);
      expect(calls("updateTask")).toHaveLength(1);

      expect(await todos.remove("b")).toBe(true);
      await tick();
      expect(calls("deleteTodo")).toEqual([["b"]]);
      expect(stored().map((t) => t.id)).toEqual(["a"]);
      expect(todos.groups()?.inbox.map((n) => n.id)).toEqual(["a"]);
      dispose();
    });
  });

  it("adds a subtask under a todo, and moves a todo once the lists show the move", async () => {
    const { api, calls } = createTodoApi({ todos: [makeTodo("a"), makeTodo("b")] });
    await createRoot(async (dispose) => {
      const todos = createTodos(api, () => "2026-10-14");
      await tick();
      const fields = { text: " Part ", due: null, priority: null, estimate_min: 30 };
      expect(await todos.addChild("a", fields)).toBe(true);
      expect(await todos.addChild("a", { ...fields, text: " " })).toBe(false);
      expect(calls("addTask")).toEqual([[{ ...fields, text: "Part" }, "a", null]]);

      expect(await todos.move("b", "a")).toBe(true);
      expect(calls("setTodoParent")).toEqual([["b", "a"]]);
      // Resolved only after the read that shows it: "b" is a part of "a" by now (children keep creation order).
      const a = todos.groups()?.inbox.find((n) => n.id === "a");
      expect(a?.children.map((n) => n.todo.text)).toEqual(["b", "Part"]);
      expect(todos.groups()?.inbox.map((n) => n.id)).toEqual(["a"]);
      dispose();
    });
  });

  it("expands the ancestors of a todo on reveal and forgets collapsed ids of todos that are gone", async () => {
    localStorage.setItem("diurna.todos.collapsed.sidebar", JSON.stringify(["a", "mid", "gone"]));
    const { api } = createTodoApi({
      todos: [makeTodo("a"), makeTodo("mid", { parent_id: "a" }), makeTodo("leaf", { parent_id: "mid" })],
    });
    await createRoot(async (dispose) => {
      const todos = createTodos(api, () => "2026-10-14");
      await tick();
      expect(todos.collapse.isCollapsed("a")).toBe(true);
      expect(todos.collapse.isCollapsed("gone")).toBe(false); // pruned once the lists are known
      expect(JSON.parse(localStorage.getItem("diurna.todos.collapsed.sidebar") ?? "[]")).toEqual(["a", "mid"]);
      todos.reveal("leaf");
      expect(todos.collapse.isCollapsed("a")).toBe(false);
      expect(todos.collapse.isCollapsed("mid")).toBe(false);
      dispose();
    });
  });

  it("shows a refused delete and counts it in idle", async () => {
    const held = deferred<void>();
    const { api } = createTodoApi({
      todos: [makeTodo("a")],
      overrides: { deleteTodo: () => held.promise },
    });
    await createRoot(async (dispose) => {
      const todos = createTodos(api, () => "2026-10-14");
      await tick();
      const removing = todos.remove("a");
      let idle = false;
      void todos.idle().then(() => (idle = true));
      await tick();
      expect(idle).toBe(false);
      held.reject(new ApiError("not_found", "gone"));
      expect(await removing).toBe(false);
      expect(todos.error()).toBe("gone");
      await tick();
      expect(idle).toBe(true);
      dispose();
    });
  });

  it("shows the answer of the latest reload only", async () => {
    const slow = deferred<TodoGroups>();
    let call = 0;
    const { api } = createTodoApi({
      overrides: {
        todoGroups: () => (++call === 1 ? slow.promise : Promise.resolve({ ...EMPTY, open_count: 7 })),
      },
    });
    await createRoot(async (dispose) => {
      const todos = createTodos(api, () => "2026-10-14");
      todos.reload();
      await tick();
      expect(todos.openCount()).toBe(7);
      const loadsBefore = todos.loads();
      slow.resolve({ ...EMPTY, open_count: 1 });
      await tick();
      expect(todos.openCount()).toBe(7);
      expect(todos.loads()).toBe(loadsBefore);
      dispose();
    });
  });

  it("keeps the lists and reports the error when a reload fails, then recovers", async () => {
    let fail = false;
    const { api } = createTodoApi({
      todos: [makeTodo("a")],
      overrides: {
        todoGroups: async () => {
          if (fail) throw new ApiError("internal", "locked");
          return { ...EMPTY, open_count: 1 };
        },
      },
    });
    await createRoot(async (dispose) => {
      const todos = createTodos(api, () => "2026-10-14");
      await tick();
      fail = true;
      todos.reload();
      await tick();
      expect(todos.error()).toBe("locked");
      expect(todos.openCount()).toBe(1);
      expect(todos.loads()).toBe(2); // a failed reload counts as finished
      fail = false;
      todos.reload();
      await tick();
      expect(todos.error()).toBeNull();
      dispose();
    });
  });

  it("reads the lists again when the day changes", async () => {
    const todoGroups = vi.fn(async () => EMPTY);
    const { api } = createTodoApi({ overrides: { todoGroups } });
    await createRoot(async (dispose) => {
      const [day, setDay] = createSignal("2026-10-14");
      createTodos(api, day);
      await tick();
      expect(todoGroups).toHaveBeenCalledTimes(1);
      setDay("2026-10-15");
      await tick();
      expect(todoGroups).toHaveBeenCalledTimes(2);
      dispose();
    });
  });

  it("is idle at once with nothing in flight, and otherwise once the writes have finished", async () => {
    const writing = deferred<void>();
    const { api } = createTodoApi({
      todos: [makeTodo("a")],
      overrides: { setTodoDone: () => writing.promise },
    });
    await createRoot(async (dispose) => {
      const todos = createTodos(api, () => "2026-10-14");
      await todos.idle();
      const done = todos.setDone("a", true);
      let idle = false;
      void todos.idle().then(() => (idle = true));
      await tick();
      expect(idle).toBe(false);
      writing.resolve();
      expect(await done).toBe(true);
      await tick();
      expect(idle).toBe(true);
      dispose();
    });
  });
});

describe("createTodos: the fill plan", () => {
  const A1: Assignment = { todo_id: "a", item_id: "dw", date: "2026-10-15", minutes: 30, late: false };
  const A2: Assignment = { todo_id: "b", item_id: "dw", date: "2026-10-15", minutes: 45, late: true };
  const PLAN = emptyFillPlan({
    assignments: [A1, A2],
    unplaced: [{ todo_id: "c", reason: "too_big" }],
    blocks: [makeBlockLoad("dw", "2026-10-15", { title: "Deep work" })],
  });
  const TODOS = [makeTodo("a"), makeTodo("b"), makeTodo("c")];

  it("loads the plan with the lists and answers per todo", async () => {
    const { api, calls } = createTodoApi({ todos: TODOS, plan: PLAN });
    await createRoot(async (dispose) => {
      const todos = createTodos(api, () => "2026-10-14");
      expect(todos.assignmentFor("a")).toBeUndefined();
      await tick();
      expect(calls("fillPlan")).toHaveLength(1);
      expect(todos.assignmentFor("a")).toEqual(A1);
      expect(todos.assignmentFor("c")).toBeUndefined();
      expect(todos.unplacedFor("c")).toBe("too_big");
      expect(todos.unplacedFor("a")).toBeUndefined();
      expect(todos.assignments().map((a) => a.todo_id)).toEqual(["a", "b"]);
      expect(todos.blockFor("dw", "2026-10-15")?.title).toBe("Deep work");
      expect(todos.proposedFor("dw", "2026-10-15")).toEqual([A1, A2]);
      expect(todos.proposedFor("dw", "2026-10-16")).toEqual([]);
      expect(todos.proposedCount("dw", "2026-10-15")).toBe(2);
      expect(todos.proposedCount("dw", "2026-10-16")).toBe(0);
      dispose();
    });
  });

  it("reads the plan again whenever the lists reload and drops proposals that are gone", async () => {
    const fake = createTodoApi({ todos: TODOS, plan: PLAN });
    await createRoot(async (dispose) => {
      const todos = createTodos(fake.api, () => "2026-10-14");
      await tick();
      fake.setPlan(emptyFillPlan({ assignments: [A2] }));
      todos.reload();
      await tick();
      expect(fake.calls("fillPlan")).toHaveLength(2);
      expect(todos.assignmentFor("a")).toBeUndefined();
      expect(todos.assignmentFor("b")).toEqual(A2);
      expect(todos.unplacedFor("c")).toBeUndefined();
      dispose();
    });
  });

  it("keeps the plan and reports the error when reading it fails, while the lists still update", async () => {
    let fail = false;
    const fake = createTodoApi({
      todos: TODOS,
      plan: PLAN,
      overrides: {
        fillPlan: async () => {
          if (fail) throw new ApiError("internal", "no plan");
          return PLAN;
        },
      },
    });
    await createRoot(async (dispose) => {
      const todos = createTodos(fake.api, () => "2026-10-14");
      await tick();
      fail = true;
      fake.todos().push(makeTodo("d"));
      todos.reload();
      await tick();
      expect(todos.error()).toBe("no plan");
      expect(todos.assignmentFor("a")).toEqual(A1); // the old plan stays
      expect(todos.groups()?.inbox.map((n) => n.id)).toEqual(["a", "b", "c", "d"]); // the new lists are not thrown away
      expect(todos.openCount()).toBe(4);
      fail = false;
      todos.reload();
      await tick();
      expect(todos.error()).toBeNull();
      dispose();
    });
  });

  it("accepts a proposal through applyFill, reads both again and counts in idle", async () => {
    const writing = deferred<{ linked: Assignment[]; skipped: Assignment[]; undo_step: number | null }>();
    const fake = createTodoApi({ todos: TODOS, plan: PLAN, overrides: { applyFill: () => writing.promise } });
    await createRoot(async (dispose) => {
      const todos = createTodos(fake.api, () => "2026-10-14");
      await tick();
      const accepted = todos.accept(A1);
      let idle = false;
      void todos.idle().then(() => (idle = true));
      await tick();
      expect(idle).toBe(false);
      writing.resolve({ linked: [A1], skipped: [], undo_step: null });
      expect(await accepted).toBe(true);
      await tick();
      expect(idle).toBe(true);
      expect(fake.calls("applyFill")).toEqual([[[A1]]]);
      expect(fake.calls("linkTodo")).toEqual([]);
      expect(fake.calls("todoGroups")).toHaveLength(2);
      expect(fake.calls("fillPlan")).toHaveLength(2);
      dispose();
    });
  });

  it("tells the user that a stale proposal was not linked, and reads again", async () => {
    const show = vi.fn();
    const fake = createTodoApi({
      todos: TODOS,
      plan: PLAN,
      overrides: { applyFill: async (assignments) => ({ linked: [], skipped: assignments, undo_step: null }) },
    });
    await createRoot(async (dispose) => {
      const todos = createTodos(fake.api, () => "2026-10-14", { show });
      await tick();
      expect(await todos.accept(A1)).toBe(true);
      await tick();
      expect(show).toHaveBeenCalledExactlyOnceWith("That block no longer has room");
      expect(fake.calls("fillPlan")).toHaveLength(2);
      dispose();
    });
  });

  it("skips with skipFill and reads again, also when the call is refused", async () => {
    const { api, calls } = createTodoApi({
      todos: TODOS,
      plan: PLAN,
      overrides: {
        skipFill: async () => {
          throw new ApiError("not_found", "gone");
        },
      },
    });
    await createRoot(async (dispose) => {
      const todos = createTodos(api, () => "2026-10-14");
      await tick();
      expect(await todos.skip("a", "dw", "2026-10-15")).toBe(false);
      expect(calls("skipFill")).toEqual([["a", "dw", "2026-10-15"]]);
      expect(todos.error()).toBe("gone");
      await tick();
      expect(calls("fillPlan")).toHaveLength(2);
      dispose();
    });
  });

  it("applies the given proposals in one call and shows one toast", async () => {
    const show = vi.fn();
    const fake = createTodoApi({ todos: TODOS, plan: PLAN });
    await createRoot(async (dispose) => {
      const todos = createTodos(fake.api, () => "2026-10-14", { show });
      await tick();
      expect(await todos.applyFill([A1, A2])).toBe(true);
      await tick();
      expect(fake.calls("applyFill")).toEqual([[[A1, A2]]]);
      expect(show).toHaveBeenCalledExactlyOnceWith("Planned 2 todos into blocks");
      expect(fake.calls("fillPlan")).toHaveLength(2);
      dispose();
    });
  });

  it("offers Undo for the step the link recorded, and not when every proposal was left alone", async () => {
    const announce = vi.fn();
    const show = vi.fn();
    const linking = createTodoApi({
      todos: TODOS,
      plan: PLAN,
      overrides: { applyFill: async (assignments) => ({ linked: [...assignments], skipped: [], undo_step: 3 }) },
    });
    const refusing = createTodoApi({
      todos: TODOS,
      plan: PLAN,
      overrides: { applyFill: async (assignments) => ({ linked: [], skipped: assignments, undo_step: null }) },
    });
    await createRoot(async (dispose) => {
      const todos = createTodos(linking.api, () => "2026-10-14", { show, announce });
      await tick();
      await todos.applyFill([A1, A2]);
      expect(announce).toHaveBeenCalledExactlyOnceWith("Planned 2 todos into blocks", 3);
      expect(show).not.toHaveBeenCalled();
      const stale = createTodos(refusing.api, () => "2026-10-14", { show, announce });
      await tick();
      await stale.applyFill([A1]);
      expect(show).toHaveBeenCalledExactlyOnceWith("That block no longer has room");
      expect(announce).toHaveBeenCalledOnce();
      dispose();
    });
  });

  it("adds how many proposals no longer fit to the toast of Plan all", async () => {
    const show = vi.fn();
    const fake = createTodoApi({
      todos: TODOS,
      plan: PLAN,
      overrides: { applyFill: async (assignments) => ({ linked: assignments.slice(0, 1), skipped: assignments.slice(1), undo_step: null }) },
    });
    await createRoot(async (dispose) => {
      const todos = createTodos(fake.api, () => "2026-10-14", { show });
      await tick();
      await todos.applyFill([A1, A2]);
      expect(show).toHaveBeenCalledExactlyOnceWith("Planned 1 todo into blocks · 1 no longer fit");
      dispose();
    });
  });

  it("says nothing and calls nothing for an empty list, and counts the stale ones when nothing was linked", async () => {
    const show = vi.fn();
    const fake = createTodoApi({
      todos: TODOS,
      plan: PLAN,
      overrides: { applyFill: async (assignments) => ({ linked: [], skipped: assignments, undo_step: null }) },
    });
    await createRoot(async (dispose) => {
      const todos = createTodos(fake.api, () => "2026-10-14", { show });
      expect(await todos.applyFill([])).toBe(false);
      expect(fake.calls("applyFill")).toEqual([]);
      expect(show).not.toHaveBeenCalled();
      expect(await todos.applyFill([A1, A2])).toBe(true);
      expect(show).toHaveBeenCalledExactlyOnceWith("2 no longer fit");
      dispose();
    });
  });
});

describe("createTodos: the plan follows the time", () => {
  /** A block today (Wed 14 Oct) from 9:00 to 10:30 and one tomorrow that ends at the same time. */
  const PLAN = emptyFillPlan({
    blocks: [
      makeBlockLoad("dw", "2026-10-14", { start_min: 540, end_min: 630 }),
      makeBlockLoad("dw", "2026-10-15", { start_min: 540, end_min: 630 }),
    ],
  });
  const at = (h: number, m: number, day = 14) => new Date(2026, 9, day, h, m);

  it("reads the lists and the plan again when the clock passes the end of one of today's blocks", async () => {
    const fake = createTodoApi({ todos: [makeTodo("a")], plan: PLAN });
    await createRoot(async (dispose) => {
      const [now, setNow] = createSignal(at(10, 28));
      createTodos(fake.api, () => "2026-10-14", undefined, now);
      await tick();
      expect(fake.calls("fillPlan")).toHaveLength(1);
      setNow(at(10, 29));
      await tick();
      expect(fake.calls("fillPlan")).toHaveLength(1);
      setNow(at(10, 30)); // 10:30 is the end of the block
      await tick();
      expect(fake.calls("fillPlan")).toHaveLength(2);
      expect(fake.calls("todoGroups")).toHaveLength(2);
      setNow(at(10, 31));
      await tick();
      expect(fake.calls("fillPlan")).toHaveLength(2); // once per block
      dispose();
    });
  });

  it("reads the lists again when the block of a linked todo ends, even if the block is not in the plan", async () => {
    // The block is not open for todos, so the plan does not list it; the todo's covering link knows its end.
    const items = [{ id: "dw", type_id: "core/block", title: "Deep work", date: "2026-10-14", start_min: 540, dur_min: 90 }] as never;
    const fake = createTodoApi({ todos: [makeTodo("a", { link: { item_id: "dw", date: "2026-10-14" } })], items, now: 10 * 60 + 29 });
    await createRoot(async (dispose) => {
      const [now, setNow] = createSignal(at(10, 28));
      const todos = createTodos(fake.api, () => "2026-10-14", undefined, now);
      await tick();
      expect(fake.calls("todoGroups")).toHaveLength(1);
      expect(todos.asOf()).toEqual({ today: "2026-10-14", now: 10 * 60 + 28 });
      setNow(at(10, 30)); // the block ends at 10:30
      await tick();
      expect(fake.calls("todoGroups")).toHaveLength(2);
      expect(todos.asOf()).toEqual({ today: "2026-10-14", now: 10 * 60 + 30 });
      dispose();
    });
  });

  it("ignores the end of a block on another day", async () => {
    const tomorrowOnly = emptyFillPlan({ blocks: [makeBlockLoad("dw", "2026-10-15", { start_min: 540, end_min: 630 })] });
    const fake = createTodoApi({ todos: [makeTodo("a")], plan: tomorrowOnly });
    await createRoot(async (dispose) => {
      const [now, setNow] = createSignal(at(10, 29));
      createTodos(fake.api, () => "2026-10-14", undefined, now);
      await tick();
      setNow(at(10, 30));
      await tick();
      expect(fake.calls("fillPlan")).toHaveLength(1);
      dispose();
    });
  });

  it("leaves the turn of the day to the date: one reload, not two", async () => {
    const fake = createTodoApi({ todos: [makeTodo("a")], plan: PLAN });
    await createRoot(async (dispose) => {
      const [now, setNow] = createSignal(at(23, 59));
      const [today, setToday] = createSignal("2026-10-14");
      createTodos(fake.api, today, undefined, now);
      await tick();
      setNow(at(0, 0, 15));
      setToday("2026-10-15");
      await tick();
      expect(fake.calls("fillPlan")).toHaveLength(2);
      dispose();
    });
  });

  it("reads again when the window gets focus", async () => {
    const fake = createTodoApi({ todos: [makeTodo("a")], plan: PLAN });
    await createRoot(async (dispose) => {
      createTodos(fake.api, () => "2026-10-14");
      await tick();
      window.dispatchEvent(new Event("focus"));
      await tick();
      expect(fake.calls("fillPlan")).toHaveLength(2);
      dispose();
      window.dispatchEvent(new Event("focus"));
      await tick();
      expect(fake.calls("fillPlan")).toHaveLength(2); // the listener is gone with the state
    });
  });
});

describe("createTodos: the split threshold", () => {
  it("keeps the newest change when an older save fails after it", async () => {
    const first = deferred<void>();
    const second = deferred<void>();
    const pending = [first, second];
    // The first read (the start) answers; later ones never do, so only the guard in setThreshold decides the value.
    let reads = 0;
    const fake = createTodoApi({
      todos: [makeTodo("a")],
      overrides: {
        todoSettings: async () => (++reads === 1 ? { split_threshold_min: 90 } : new Promise<never>(() => {})),
        setTodoSplitThreshold: () => pending.shift()?.promise ?? Promise.resolve(),
      },
    });
    await createRoot(async (dispose) => {
      const todos = createTodos(fake.api, () => "2026-10-14");
      await tick();
      expect(todos.threshold()).toBe(90);

      const a = todos.setThreshold(120);
      const b = todos.setThreshold(180);
      expect(todos.threshold()).toBe(180);
      expect(fake.calls("setTodoSplitThreshold")).toEqual([[120], [180]]);

      second.resolve();
      expect(await b).toBe(true);
      first.reject(new ApiError("internal", "disk full"));
      expect(await a).toBe(false);

      // The failure of the older save does not put its old value back over the newer one.
      expect(todos.threshold()).toBe(180);
      expect(todos.thresholdError()).toBeNull();
      dispose();
    });
  });

  it("puts the old value back and says so when the latest save fails", async () => {
    let reads = 0;
    const fake = createTodoApi({
      todos: [makeTodo("a")],
      overrides: {
        todoSettings: async () => (++reads === 1 ? { split_threshold_min: 90 } : new Promise<never>(() => {})),
        setTodoSplitThreshold: async () => {
          throw new ApiError("internal", "disk full");
        },
      },
    });
    await createRoot(async (dispose) => {
      const todos = createTodos(fake.api, () => "2026-10-14");
      await tick();
      expect(await todos.setThreshold(120)).toBe(false);
      expect(todos.threshold()).toBe(90);
      expect(todos.thresholdError()).toBe("Could not save the split threshold: disk full");
      dispose();
    });
  });
});
