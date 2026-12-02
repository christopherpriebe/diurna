import { describe, expect, it, vi } from "vitest";
import { ApiError } from "../lib/api";
import { deferred } from "../test/async";
import { createFakeApi } from "../test/fakeApi";
import { type UndoTargets, createUndo } from "./undo";

function setup(undo: () => Promise<{ id: number; label: string } | null>) {
  const targets = {
    reloadCalendar: vi.fn(),
    todosIdle: vi.fn(async (): Promise<void> => {}),
    exclusive: vi.fn((task: () => Promise<unknown>) => task()),
    refreshPanel: vi.fn(async (): Promise<void> => {}),
    toasts: { show: vi.fn() },
  };
  const api = createFakeApi({ overrides: { undo } });
  // The mock is typed for any task; the real `exclusive` is generic in its result.
  return { ...targets, undo: createUndo(api, targets as unknown as UndoTargets) };
}

describe("createUndo", () => {
  it("reloads the calendar and the panel and names what was undone", async () => {
    const t = setup(async () => ({ id: 7, label: "Add item" }));
    await t.undo.run();
    expect(t.reloadCalendar).toHaveBeenCalledOnce();
    expect(t.refreshPanel).toHaveBeenCalledOnce();
    expect(t.toasts.show).toHaveBeenCalledExactlyOnceWith("Undid: Add item");
  });

  it("waits for the todo writes, then reverts and refreshes the panel inside one exclusive step", async () => {
    const order: string[] = [];
    const busy = deferred<void>();
    const t = setup(async () => {
      order.push("undo");
      return { id: 1, label: "Edit item" };
    });
    t.todosIdle.mockImplementation(() => busy.promise.then(() => void order.push("todos idle")));
    t.exclusive.mockImplementation(async (task) => {
      order.push("exclusive start");
      const result = await task();
      order.push("exclusive end");
      return result;
    });
    t.reloadCalendar.mockImplementation(() => void order.push("reload"));
    t.refreshPanel.mockImplementation(async () => void order.push("refresh"));
    const run = t.undo.run();
    await Promise.resolve();
    expect(order).toEqual([]);
    busy.resolve();
    await run;
    expect(order).toEqual(["todos idle", "exclusive start", "undo", "reload", "refresh", "exclusive end"]);
  });

  it("says so when there is nothing to undo, and reloads nothing", async () => {
    const t = setup(async () => null);
    await t.undo.run();
    expect(t.toasts.show).toHaveBeenCalledExactlyOnceWith("Nothing to undo");
    expect(t.reloadCalendar).not.toHaveBeenCalled();
    expect(t.refreshPanel).not.toHaveBeenCalled();
  });

  it("shows the message of a discarded step as an error", async () => {
    const t = setup(async () => {
      throw new ApiError("undo_failed", 'could not undo "Delete todo" (the step was discarded): no such row');
    });
    await t.undo.run();
    expect(t.toasts.show).toHaveBeenCalledExactlyOnceWith(
      'could not undo "Delete todo" (the step was discarded): no such row',
      "danger",
    );
    expect(t.reloadCalendar).not.toHaveBeenCalled();
  });

  it("prefixes any other failure", async () => {
    const t = setup(async () => {
      throw new ApiError("internal", "database is locked");
    });
    await t.undo.run();
    expect(t.toasts.show).toHaveBeenCalledExactlyOnceWith("Could not undo: database is locked", "danger");
  });

  it("ignores a second call while one is running, and works again afterwards", async () => {
    const pending = deferred<{ id: number; label: string } | null>();
    const undo = vi.fn().mockReturnValueOnce(pending.promise).mockResolvedValue(null);
    const t = setup(undo);
    const first = t.undo.run();
    await t.undo.run();
    expect(undo).toHaveBeenCalledOnce();
    pending.resolve({ id: 1, label: "Edit item" });
    await first;
    await t.undo.run();
    expect(undo).toHaveBeenCalledTimes(2);
    expect(t.toasts.show).toHaveBeenLastCalledWith("Nothing to undo");
  });
});
