import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TOAST_MS, createToasts } from "./toasts";

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

describe("createToasts", () => {
  it("shows a message and removes it after the timeout", () => {
    createRoot((dispose) => {
      const toasts = createToasts();
      toasts.show("Undid: Add item");
      expect(toasts.list()).toEqual([{ id: 1, tone: "neutral", message: "Undid: Add item" }]);
      vi.advanceTimersByTime(TOAST_MS - 1);
      expect(toasts.list()).toHaveLength(1);
      vi.advanceTimersByTime(1);
      expect(toasts.list()).toEqual([]);
      dispose();
    });
  });

  it("stacks toasts, each leaving on its own time", () => {
    createRoot((dispose) => {
      const toasts = createToasts();
      toasts.show("one");
      vi.advanceTimersByTime(1000);
      toasts.show("two", "danger");
      expect(toasts.list().map((t) => t.tone)).toEqual(["neutral", "danger"]);
      vi.advanceTimersByTime(TOAST_MS - 1000);
      expect(toasts.list().map((t) => t.message)).toEqual(["two"]);
      dispose();
    });
  });

  it("keeps at most three, dropping the oldest and its timer", () => {
    createRoot((dispose) => {
      const toasts = createToasts();
      for (const m of ["a", "b", "c", "d"]) toasts.show(m);
      expect(toasts.list().map((t) => t.message)).toEqual(["b", "c", "d"]);
      expect(vi.getTimerCount()).toBe(3);
      dispose();
    });
  });

  it("replaces a toast with the same message instead of stacking it, and restarts its timer", () => {
    createRoot((dispose) => {
      const toasts = createToasts();
      toasts.show("Nothing to undo");
      vi.advanceTimersByTime(3000);
      toasts.show("Nothing to undo");
      expect(toasts.list()).toHaveLength(1);
      vi.advanceTimersByTime(3000); // 6s after the first, 3s after the second
      expect(toasts.list()).toHaveLength(1);
      vi.advanceTimersByTime(1000);
      expect(toasts.list()).toEqual([]);
      dispose();
    });
  });

  it("takes the tone of the newest toast with the same message", () => {
    createRoot((dispose) => {
      const toasts = createToasts();
      toasts.show("x");
      toasts.show("x", "danger");
      expect(toasts.list().map((t) => t.tone)).toEqual(["danger"]);
      dispose();
    });
  });

  it("cancels the timers when disposed", () => {
    createRoot((dispose) => {
      createToasts().show("one");
      dispose();
    });
    expect(vi.getTimerCount()).toBe(0);
  });

  it("keeps a danger toast until it is dismissed", () => {
    createRoot((dispose) => {
      const toasts = createToasts();
      toasts.show("Could not save", "danger");
      expect(vi.getTimerCount()).toBe(0);
      vi.advanceTimersByTime(TOAST_MS * 10);
      expect(toasts.list().map((t) => t.message)).toEqual(["Could not save"]);
      toasts.dismiss(1);
      expect(toasts.list()).toEqual([]);
      dispose();
    });
  });

  it("dismisses a toast and its timer on request, and ignores an unknown id", () => {
    createRoot((dispose) => {
      const toasts = createToasts();
      toasts.show("one");
      toasts.show("two");
      toasts.dismiss(1);
      toasts.dismiss(99);
      expect(toasts.list().map((t) => t.message)).toEqual(["two"]);
      expect(vi.getTimerCount()).toBe(1);
      dispose();
    });
  });

  it("holds every timer while paused and resumes with the time each had left", () => {
    createRoot((dispose) => {
      const toasts = createToasts();
      toasts.show("one");
      vi.advanceTimersByTime(1000);
      toasts.show("two");
      vi.advanceTimersByTime(1000);
      toasts.setPaused(true);
      expect(vi.getTimerCount()).toBe(0);
      vi.advanceTimersByTime(TOAST_MS * 5);
      expect(toasts.list()).toHaveLength(2);
      toasts.setPaused(false);
      vi.advanceTimersByTime(TOAST_MS - 2000); // "one" had 2000 ms to go
      expect(toasts.list().map((t) => t.message)).toEqual(["two"]);
      vi.advanceTimersByTime(1000);
      expect(toasts.list()).toEqual([]);
      dispose();
    });
  });

  it("starts the timer of a toast shown while paused only on release", () => {
    createRoot((dispose) => {
      const toasts = createToasts();
      toasts.setPaused(true);
      toasts.show("late");
      vi.advanceTimersByTime(TOAST_MS * 2);
      expect(toasts.list()).toHaveLength(1);
      toasts.setPaused(false);
      vi.advanceTimersByTime(TOAST_MS);
      expect(toasts.list()).toEqual([]);
      dispose();
    });
  });

  it("carries an action on the toast it was given with", () => {
    createRoot((dispose) => {
      const toasts = createToasts();
      const run = vi.fn();
      toasts.show("Accepted: Run", "neutral", { label: "Undo", run });
      toasts.show("Plain");
      const [first, second] = toasts.list();
      expect(first?.action).toEqual({ label: "Undo", run });
      expect(second).not.toHaveProperty("action");
      dispose();
    });
  });

  it("keeps the action only on the newest toast that has one", () => {
    createRoot((dispose) => {
      const toasts = createToasts();
      toasts.show("one", "neutral", { label: "Undo", run: vi.fn() });
      toasts.show("plain");
      toasts.show("two", "neutral", { label: "Undo", run: vi.fn() });
      expect(toasts.list().map((t) => [t.message, t.action !== undefined])).toEqual([
        ["one", false],
        ["plain", false],
        ["two", true],
      ]);
      dispose();
    });
  });

  it("leaves the action of an older toast when the newer one has none", () => {
    createRoot((dispose) => {
      const toasts = createToasts();
      toasts.show("one", "neutral", { label: "Undo", run: vi.fn() });
      toasts.show("Nothing to undo");
      expect(toasts.list().map((t) => t.action !== undefined)).toEqual([true, false]);
      dispose();
    });
  });

  it("takes the action off every toast and leaves the toasts themselves", () => {
    createRoot((dispose) => {
      const toasts = createToasts();
      toasts.show("one", "neutral", { label: "Undo", run: vi.fn() });
      toasts.clearActions();
      expect(toasts.list().map((t) => [t.message, t.action !== undefined])).toEqual([["one", false]]);
      dispose();
    });
  });

  it("keeps the older toasts as they are (the same objects) when a newer one brings an action and when the actions are cleared", () => {
    createRoot((dispose) => {
      const toasts = createToasts();
      toasts.show("one", "neutral", { label: "Undo", run: vi.fn() });
      toasts.show("two", "danger");
      const [one, two] = toasts.list();
      toasts.show("three", "neutral", { label: "Undo", run: vi.fn() });
      // The older ones are not rebuilt: a screen reader would announce a rebuilt toast again.
      expect(toasts.list()[0]).toBe(one);
      expect(toasts.list()[1]).toBe(two);
      expect(one?.action).toBeUndefined();
      toasts.clearActions();
      expect(toasts.list()[0]).toBe(one);
      expect(toasts.list()[1]).toBe(two);
      expect(toasts.list()[2]?.action).toBeUndefined();
      dispose();
    });
  });
});
