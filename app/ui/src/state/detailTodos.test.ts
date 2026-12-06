import { createRoot } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import { ApiError } from "../lib/api";
import { deferred, tick } from "../test/async";
import { createFakeApi } from "../test/fakeApi";
import { edited, makeItem } from "../test/fixtures";
import { createDetail } from "./detail";

const BLOCK = makeItem("blk", { type_id: "core/block" });

describe("detail todo actions", () => {
  it("write to the selected occurrence and reload the range", async () => {
    const addTaskLine = vi.fn(async () => ({ id: "t1", warnings: [] as string[], undo_step: null }));
    const linkTodo = vi.fn(async () => undefined);
    const setTodoDone = vi.fn(async () => undefined);
    const unlinkTodo = vi.fn(async () => undefined);
    const api = createFakeApi({ items: [BLOCK], overrides: { addTaskLine, linkTodo, setTodoDone, unlinkTodo } });
    const reload = vi.fn();
    await createRoot(async (dispose) => {
      const detail = createDetail(api, { select: vi.fn() }, { reload });
      detail.open("blk", "2026-10-13");
      await tick();
      expect(await detail.addBlockTodo("  Outline  ")).toBe(true);
      expect(await detail.assignTodo("t2")).toBe(true);
      expect(await detail.setTodoDone("t2", true)).toBe(true);
      expect(await detail.unlinkTodo("t2")).toBe(true);
      expect(addTaskLine).toHaveBeenCalledWith("Outline", null, { item_id: "blk", date: "2026-10-13" });
      expect(linkTodo).toHaveBeenCalledWith("t2", "blk", "2026-10-13");
      expect(setTodoDone).toHaveBeenCalledWith("t2", true);
      expect(unlinkTodo).toHaveBeenCalledWith("t2");
      expect(reload).toHaveBeenCalledTimes(4);
      dispose();
    });
  });

  it("send the typed line whole, so the backend reads its fields, and toast what it could not use", async () => {
    const addTaskLine = vi.fn(async () => ({ id: "t1", warnings: ["Plan 0m stays"], undo_step: null }));
    const show = vi.fn();
    const api = createFakeApi({ items: [BLOCK], overrides: { addTaskLine } });
    await createRoot(async (dispose) => {
      const detail = createDetail(api, { select: vi.fn() }, { reload: vi.fn() }, undefined, { show });
      detail.open("blk", "2026-10-13");
      await tick();
      expect(await detail.addBlockTodo("Draft due fri !high 45m")).toBe(true);
      expect(addTaskLine).toHaveBeenCalledWith("Draft due fri !high 45m", null, { item_id: "blk", date: "2026-10-13" });
      expect(show).toHaveBeenCalledWith("Plan 0m stays");
      dispose();
    });
  });

  it("ignore a blank todo", async () => {
    const addTaskLine = vi.fn(async () => ({ id: "t1", warnings: [] as string[], undo_step: null }));
    const api = createFakeApi({ items: [BLOCK], overrides: { addTaskLine } });
    await createRoot(async (dispose) => {
      const detail = createDetail(api, { select: vi.fn() }, { reload: vi.fn() });
      detail.open("blk", "2026-10-13");
      await tick();
      expect(await detail.addBlockTodo("   ")).toBe(false);
      expect(addTaskLine).not.toHaveBeenCalled();
      dispose();
    });
  });

  it("show the error of a refused write", async () => {
    const api = createFakeApi({
      items: [BLOCK],
      overrides: {
        addTaskLine: async () => {
          throw new ApiError("invalid", "refused");
        },
      },
    });
    await createRoot(async (dispose) => {
      const detail = createDetail(api, { select: vi.fn() }, { reload: vi.fn() });
      detail.open("blk", "2026-10-13");
      await tick();
      expect(await detail.addBlockTodo("x")).toBe(false);
      expect(detail.error()).toBe("refused");
      dispose();
    });
  });

  it("wait behind an edit that re-selects the occurrence and follow it to the copy", async () => {
    const series = makeItem("gym", { type_id: "core/block", recur: "weekly", date: "2026-10-06" });
    const copy = makeItem("copy", { type_id: "core/block", detached_from: { series_id: "gym", date: "2026-10-13" } });
    const hold = deferred<void>();
    const addTaskLine = vi.fn(async () => ({ id: "t1", warnings: [] as string[], undo_step: null }));
    const api = createFakeApi({
      items: [series, copy, makeItem("other")],
      overrides: {
        editOccurrence: async () => {
          await hold.promise;
          return edited("copy");
        },
        addTaskLine,
      },
    });
    await createRoot(async (dispose) => {
      const detail = createDetail(api, { select: vi.fn() }, { reload: vi.fn() });
      detail.open("gym", "2026-10-13");
      await tick();
      const edit = detail.rename("Renamed");
      const add = detail.addBlockTodo("Stretch");
      await tick();
      detail.open("other", "2026-10-13"); // the user moves on while the edit is in flight
      hold.resolve();
      expect(await Promise.all([edit, add])).toEqual([true, true]);
      expect(addTaskLine).toHaveBeenCalledWith("Stretch", null, { item_id: "copy", date: "2026-10-13" });
      dispose();
    });
  });

  it("update, add a subtask and move through the queue, and ignore a blank text", async () => {
    const updateTask = vi.fn(async () => undefined);
    const addTask = vi.fn(async () => "t9");
    const setTodoParent = vi.fn(async () => undefined);
    const api = createFakeApi({ items: [BLOCK], overrides: { updateTask, addTask, setTodoParent } });
    const reload = vi.fn();
    await createRoot(async (dispose) => {
      const detail = createDetail(api, { select: vi.fn() }, { reload });
      detail.open("blk", "2026-10-13");
      await tick();
      const fields = { text: "  Draft ", due: "2026-10-20", priority: "high" as const, estimate_min: 30 };
      expect(await detail.updateTodo("t1", fields)).toBe(true);
      expect(await detail.addTodoChild("t1", fields)).toBe(true);
      expect(await detail.moveTodo("t2", "t1")).toBe(true);
      expect(await detail.moveTodo("t2", null)).toBe(true);
      expect(updateTask).toHaveBeenCalledWith("t1", { ...fields, text: "Draft" });
      expect(addTask).toHaveBeenCalledWith({ ...fields, text: "Draft" }, "t1", null);
      expect(setTodoParent.mock.calls).toEqual([["t2", "t1"], ["t2", null]]);
      expect(reload).toHaveBeenCalledTimes(4);
      expect(await detail.updateTodo("t1", { ...fields, text: " " })).toBe(false);
      expect(await detail.addTodoChild("t1", { ...fields, text: " " })).toBe(false);
      expect(updateTask).toHaveBeenCalledOnce();
      dispose();
    });
  });
});
