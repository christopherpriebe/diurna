import { describe, expect, it, vi } from "vitest";
import { ApiError } from "../lib/api";
import { deferred } from "../test/async";
import { createFakeApi } from "../test/fakeApi";
import type { ToastAction } from "./toasts";
import { LATER_CHANGE_MESSAGE, type UndoTargets, createUndo } from "./undo";

function setup(undo: () => Promise<{ id: number; label: string } | null>) {
  const targets = {
    reloadCalendar: vi.fn(),
    todosIdle: vi.fn(async (): Promise<void> => {}),
    exclusive: vi.fn((task: () => Promise<unknown>) => task()),
    refreshPanel: vi.fn(async (): Promise<void> => {}),
    toasts: { show: vi.fn(), clearActions: vi.fn() },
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

type Step = { id: number; label: string };

/** An undo over an api that has `undoStep` scripted. */
function setupStep(undoStep: (step: number) => Promise<Step> = async (step) => ({ id: step, label: "Edit item" })) {
  const targets = {
    reloadCalendar: vi.fn(),
    todosIdle: vi.fn(async (): Promise<void> => {}),
    exclusive: vi.fn((task: () => Promise<unknown>) => task()),
    refreshPanel: vi.fn(async (): Promise<void> => {}),
    toasts: { show: vi.fn(), clearActions: vi.fn() },
  };
  const undoStepMock = vi.fn(undoStep);
  const plainUndo = vi.fn(async () => null);
  const api = createFakeApi({ overrides: { undoStep: undoStepMock, undo: plainUndo } });
  return { ...targets, undoStep: undoStepMock, plainUndo, undo: createUndo(api, targets as unknown as UndoTargets) };
}

/** The action the announced toast carries. */
function actionOf(t: { toasts: { show: ReturnType<typeof vi.fn> } }): ToastAction {
  const action = t.toasts.show.mock.calls.at(-1)?.[2] as ToastAction | undefined;
  if (!action) throw new Error("the toast has no action");
  return action;
}

describe("announce", () => {
  it("shows the message with an Undo action, and reverts nothing until it is pressed", () => {
    const t = setupStep();
    t.undo.announce("Accepted: Run", 12);
    expect(t.toasts.show).toHaveBeenCalledExactlyOnceWith("Accepted: Run", "neutral", { label: "Undo", run: expect.any(Function) });
    expect(t.undoStep).not.toHaveBeenCalled();
  });

  it("reverts the step it was given, reloads, refreshes the panel, takes the Undo off every toast and says what was undone", async () => {
    const t = setupStep(async (step) => ({ id: step, label: "Add item" }));
    t.undo.announce("Accepted: Run", 12);
    actionOf(t).run();
    await vi.waitFor(() => expect(t.toasts.show).toHaveBeenLastCalledWith("Undid: Add item"));
    expect(t.undoStep).toHaveBeenCalledExactlyOnceWith(12);
    expect(t.plainUndo).not.toHaveBeenCalled();
    expect(t.reloadCalendar).toHaveBeenCalledOnce();
    expect(t.refreshPanel).toHaveBeenCalledOnce();
    expect(t.toasts.clearActions).toHaveBeenCalledOnce();
  });

  it("takes the Undo off every toast after a plain undo too", async () => {
    const t = setup(async () => ({ id: 7, label: "Add item" }));
    await t.undo.run();
    expect(t.toasts.clearActions).toHaveBeenCalledOnce();
  });

  it("leaves the toasts alone when there was nothing to undo or the undo failed", async () => {
    const none = setup(async () => null);
    await none.undo.run();
    const failed = setup(async () => {
      throw new ApiError("internal", "database is locked");
    });
    await failed.undo.run();
    expect(none.toasts.clearActions).not.toHaveBeenCalled();
    expect(failed.toasts.clearActions).not.toHaveBeenCalled();
  });

  it("goes through the same order as undo: the todo writes first, then one exclusive step", async () => {
    const order: string[] = [];
    const busy = deferred<void>();
    const t = setupStep(async (step) => {
      order.push("undo step");
      return { id: step, label: "Edit item" };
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
    t.undo.announce("Accepted: Run", 5);
    actionOf(t).run();
    await Promise.resolve();
    expect(order).toEqual([]);
    busy.resolve();
    await vi.waitFor(() => expect(order).toContain("exclusive end"));
    expect(order).toEqual(["todos idle", "exclusive start", "undo step", "reload", "refresh", "exclusive end"]);
  });

  it("says a later change came first, and changes nothing, when the step is refused", async () => {
    const t = setupStep(async () => {
      throw new ApiError("undo_superseded", "step 12 is no longer the latest change");
    });
    t.undo.announce("Accepted: Run", 12);
    actionOf(t).run();
    await vi.waitFor(() => expect(t.toasts.show).toHaveBeenLastCalledWith(LATER_CHANGE_MESSAGE));
    expect(t.reloadCalendar).not.toHaveBeenCalled();
    expect(t.refreshPanel).not.toHaveBeenCalled();
    expect(t.toasts.clearActions).not.toHaveBeenCalled();
  });

  it("shows any other failure as an error", async () => {
    const t = setupStep(async () => {
      throw new ApiError("internal", "database is locked");
    });
    t.undo.announce("Accepted: Run", 12);
    actionOf(t).run();
    await vi.waitFor(() => expect(t.toasts.show).toHaveBeenLastCalledWith("Could not undo: database is locked", "danger"));
  });

  it("keeps the toast when pressed while an undo is running, and works once it is over", async () => {
    const pending = deferred<Step>();
    const t = setupStep(() => pending.promise);
    t.undo.announce("Accepted: Run", 12);
    const action = actionOf(t);
    expect(action.run()).not.toBe(false); // started: the toast may go
    await vi.waitFor(() => expect(t.undoStep).toHaveBeenCalledOnce());
    expect(action.run()).toBe(false); // busy: the toast stays for another press
    await t.undo.run(); // ⌘Z during it is ignored too
    expect(t.plainUndo).not.toHaveBeenCalled();
    pending.resolve({ id: 12, label: "Edit item" });
    await vi.waitFor(() => expect(t.toasts.show).toHaveBeenLastCalledWith("Undid: Edit item"));
    expect(t.undoStep).toHaveBeenCalledOnce();
  });
});

describe("a change from the command line (D106)", () => {
  /** An undo whose `outsideStep` says the command line's newest step is `outside`. */
  function withOutside(outside: number | null, undo: () => Promise<Step | null>, undoStep?: (step: number) => Promise<Step>) {
    const targets = {
      ownStep: vi.fn(),
      reloadCalendar: vi.fn(),
      todosIdle: vi.fn(async (): Promise<void> => {}),
      exclusive: vi.fn((task: () => Promise<unknown>) => task()),
      refreshPanel: vi.fn(async (): Promise<void> => {}),
      toasts: { show: vi.fn(), clearActions: vi.fn() },
      outsideStep: () => outside,
    };
    const api = createFakeApi({ overrides: { undo, ...(undoStep ? { undoStep } : {}) } });
    return { ...targets, undo: createUndo(api, targets as unknown as UndoTargets) };
  }

  it("says so when ⌘Z reverts the step the command line made", async () => {
    const t = withOutside(42, async () => ({ id: 42, label: "Add item" }));
    await t.undo.run();
    expect(t.toasts.show).toHaveBeenCalledExactlyOnceWith("Undid: Add item (from the command line)");
    expect(t.reloadCalendar).toHaveBeenCalledOnce();
  });

  it("says so when the Undo button of a toast reverts it", async () => {
    const t = withOutside(
      42,
      async () => null,
      async (step) => ({ id: step, label: "Add todo" }),
    );
    t.undo.announce("Added", 42);
    actionOf(t).run();
    await vi.waitFor(() => expect(t.toasts.show).toHaveBeenLastCalledWith("Undid: Add todo (from the command line)"));
  });

  it("does not say so for another step, or when no change came from outside", async () => {
    const other = withOutside(42, async () => ({ id: 43, label: "Edit item" }));
    await other.undo.run();
    expect(other.toasts.show).toHaveBeenCalledExactlyOnceWith("Undid: Edit item");
    const none = withOutside(null, async () => ({ id: 42, label: "Edit item" }));
    await none.undo.run();
    expect(none.toasts.show).toHaveBeenCalledExactlyOnceWith("Undid: Edit item");
  });

  it("tells the steps of the app's own changes, which the command line did not make", async () => {
    const t = withOutside(
      null,
      async () => ({ id: 42, label: "Edit item" }),
      async (step) => ({ id: step, label: "Add todo" }),
    );
    t.undo.announce("Added", 44);
    expect(t.ownStep).toHaveBeenCalledWith(44);
    await t.undo.run();
    expect(t.ownStep).toHaveBeenCalledWith(42);
  });
});
