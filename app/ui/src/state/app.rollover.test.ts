import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createFakeApi } from "../test/fakeApi";
import { createAppState } from "./app";

beforeEach(() => vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval"] }));
afterEach(() => vi.useRealTimers());

/** A clock the test moves by hand; the app's minute clock reads it on its next tick. */
function movingClock(start: Date) {
  let current = start;
  return { clock: () => current, set: (to: Date) => (current = to) };
}

describe("day rollover", () => {
  it("moves a view that shows today to the new today at midnight", async () => {
    const time = movingClock(new Date(2026, 9, 18, 23, 59, 30)); // Sunday 18 October
    await createRoot(async (dispose) => {
      const api = createFakeApi();
      const app = createAppState(api, time.clock);
      await vi.advanceTimersByTimeAsync(0);
      expect(app.view.selected()).toBe("2026-10-18");
      expect(api.occurrenceCalls).toEqual([{ from: "2026-10-12", to: "2026-10-19" }]);
      time.set(new Date(2026, 9, 19, 0, 0, 0));
      await vi.advanceTimersByTimeAsync(30_000);
      expect(app.today()).toBe("2026-10-19");
      expect(app.view.selected()).toBe("2026-10-19");
      expect(app.view.range()).toEqual({ from: "2026-10-19", to: "2026-10-26" });
      // The data follows the view: the new week was read, once.
      expect(api.occurrenceCalls).toEqual([
        { from: "2026-10-12", to: "2026-10-19" },
        { from: "2026-10-19", to: "2026-10-26" },
      ]);
      dispose();
    });
  });

  it("leaves a view on another date where it is", async () => {
    const time = movingClock(new Date(2026, 9, 18, 23, 59, 30));
    await createRoot(async (dispose) => {
      const app = createAppState(createFakeApi(), time.clock);
      await vi.advanceTimersByTimeAsync(0);
      app.view.select("2026-10-14");
      time.set(new Date(2026, 9, 19, 0, 0, 0));
      await vi.advanceTimersByTimeAsync(30_000);
      expect(app.today()).toBe("2026-10-19");
      expect(app.view.selected()).toBe("2026-10-14");
      dispose();
    });
  });

  it("does nothing within the same day", async () => {
    const time = movingClock(new Date(2026, 9, 18, 12, 0, 0));
    await createRoot(async (dispose) => {
      const app = createAppState(createFakeApi(), time.clock);
      app.view.select("2026-10-14");
      time.set(new Date(2026, 9, 18, 12, 1, 0));
      await vi.advanceTimersByTimeAsync(60_000);
      expect(app.view.selected()).toBe("2026-10-14");
      dispose();
    });
  });
});
