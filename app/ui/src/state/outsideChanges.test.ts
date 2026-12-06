import { createRoot } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import type { DataChanged, Unlisten } from "../lib/api";
import { deferred, tick } from "../test/async";
import { type DataEvents, type OutsideTargets, createOutsideChanges } from "./outsideChanges";

/** An event source the test pushes `data:changed` into; it counts the unlistens. */
function pushed() {
  let handler: ((change: DataChanged) => void) | null = null;
  const unlisten = vi.fn();
  const events: DataEvents = async (h) => {
    handler = h;
    return unlisten as unknown as Unlisten;
  };
  return { events, unlisten, emit: (change: DataChanged) => handler?.(change) };
}

function targets() {
  const calls: string[] = [];
  const t: OutsideTargets & { calls: string[] } = {
    calls,
    reload: vi.fn(() => void calls.push("reload")),
    refreshPanel: vi.fn(async () => void calls.push("panel")),
    refreshPresets: vi.fn(async () => void calls.push("presets")),
    refreshSearch: vi.fn(() => void calls.push("search")),
    clearActions: vi.fn(() => void calls.push("clearActions")),
    todosIdle: vi.fn(async () => void calls.push("idle")),
    exclusive: vi.fn(async (task) => {
      calls.push("exclusive");
      return task();
    }),
  };
  return t;
}

describe("createOutsideChanges", () => {
  it("reloads everything the screen shows, takes the Undo buttons off and remembers the step", async () => {
    const source = pushed();
    const t = targets();
    const notify = vi.fn();
    await createRoot(async (dispose) => {
      const outside = createOutsideChanges(t, source.events, notify, () => true);
      await tick();
      expect(outside.newestStep()).toBeNull();
      source.emit({ newest_step: 42 });
      expect(outside.newestStep()).toBe(42);
      await tick();
      expect([...t.calls].sort()).toEqual(["clearActions", "exclusive", "idle", "panel", "presets", "reload", "search"]);
      source.emit({ newest_step: null });
      expect(outside.newestStep()).toBeNull();
      await tick();
      expect(t.reload).toHaveBeenCalledTimes(2);
      dispose();
    });
    expect(notify).not.toHaveBeenCalled();
  });

  it("waits for the todo writes in flight and runs as an exclusive step, like an undo", async () => {
    const source = pushed();
    const t = targets();
    const writes = deferred<void>();
    t.todosIdle = vi.fn(async () => {
      t.calls.push("idle");
      await writes.promise;
    });
    await createRoot(async (dispose) => {
      createOutsideChanges(t, source.events, vi.fn(), () => true);
      await tick();
      source.emit({ newest_step: 5 });
      await tick();
      expect(t.calls).toEqual(["idle"]);
      expect(t.reload).not.toHaveBeenCalled();
      expect(t.refreshPanel).not.toHaveBeenCalled();
      writes.resolve();
      await tick();
      // Inside the panel queue: the reload, then the panel's read; the Undo buttons come off after the reload.
      expect(t.calls.slice(0, 3)).toEqual(["idle", "exclusive", "reload"]);
      expect(t.calls.indexOf("panel")).toBeGreaterThan(t.calls.indexOf("reload"));
      expect(t.calls).toContain("clearActions");
      dispose();
    });
  });

  it("annotates only a step newer than any the app knew", async () => {
    const source = pushed();
    await createRoot(async (dispose) => {
      const outside = createOutsideChanges(targets(), source.events, vi.fn(), () => true);
      await tick();
      // The app's own newest step is 42; the command line undoes it, so the newest is 41, the app's own.
      outside.learn(42);
      source.emit({ newest_step: 41 });
      expect(outside.newestStep()).toBeNull();
      // A command line commit that recorded no step leaves the newest where it was.
      source.emit({ newest_step: 41 });
      expect(outside.newestStep()).toBeNull();
      // A step the command line added.
      source.emit({ newest_step: 43 });
      expect(outside.newestStep()).toBe(43);
      // Another event that leaves it the newest keeps the annotation.
      source.emit({ newest_step: 43 });
      expect(outside.newestStep()).toBe(43);
      // The command line undid it: the newest is an older step.
      source.emit({ newest_step: 42 });
      expect(outside.newestStep()).toBeNull();
      await tick();
      dispose();
    });
  });

  it("stops listening on cleanup, and ignores an event that comes after it", async () => {
    const source = pushed();
    const t = targets();
    await createRoot(async (dispose) => {
      createOutsideChanges(t, source.events, vi.fn(), () => true);
      await tick();
      dispose();
    });
    expect(source.unlisten).toHaveBeenCalledOnce();
    source.emit({ newest_step: 1 });
    expect(t.reload).not.toHaveBeenCalled();
  });

  it("unlistens at once when the view was cleaned up before the subscription was granted", async () => {
    const source = pushed();
    let grant!: () => void;
    const slow: DataEvents = (h) =>
      new Promise((resolve) => {
        grant = () => void source.events(h).then(resolve);
      });
    createRoot((dispose) => {
      createOutsideChanges(targets(), slow, vi.fn(), () => true);
      dispose();
    });
    grant();
    await tick();
    expect(source.unlisten).toHaveBeenCalledOnce();
  });

  it("reports a failed subscription inside the app only", async () => {
    const failing: DataEvents = async () => {
      throw new Error("not allowed");
    };
    for (const [inApp, told] of [
      [true, 1],
      [false, 0],
    ] as const) {
      const notify = vi.fn();
      const error = vi.spyOn(console, "error").mockImplementation(() => {});
      await createRoot(async (dispose) => {
        createOutsideChanges(targets(), failing, notify, () => inApp);
        await tick();
        dispose();
      });
      expect(notify).toHaveBeenCalledTimes(told);
      error.mockRestore();
    }
  });
});
