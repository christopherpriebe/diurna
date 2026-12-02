import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createFakeApi } from "../test/fakeApi";
import { createAppState } from "./app";

beforeEach(() => vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval"] }));
afterEach(() => vi.useRealTimers());

describe("waking the app", () => {
  it("moves today, and a view that shows it, on the focus that follows a sleep over midnight, without waiting for a tick", async () => {
    let current = new Date(2026, 9, 18, 23, 0, 0); // Sunday evening
    await createRoot(async (dispose) => {
      const app = createAppState(createFakeApi(), () => current);
      await vi.advanceTimersByTimeAsync(0);
      expect(app.today()).toBe("2026-10-18");
      expect(app.now().getHours()).toBe(23);

      current = new Date(2026, 9, 19, 7, 30, 0); // the machine slept; no timer has fired yet
      window.dispatchEvent(new Event("focus"));
      expect(app.now().getHours()).toBe(7);
      expect(app.today()).toBe("2026-10-19");
      await vi.advanceTimersByTimeAsync(0);
      expect(app.view.selected()).toBe("2026-10-19");
      dispose();
    });
  });
});
