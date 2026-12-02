import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { MinuteClockContext, createMinuteClock, useNow } from "./minuteClock";

beforeEach(() => vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval"] }));
afterEach(() => vi.useRealTimers());

/** A clock the test moves by hand, so the minute clock reads exactly the time the test says. */
function movingClock(start: Date) {
  let current = start;
  return { clock: () => current, set: (to: Date) => (current = to) };
}

const hhmm = (d: Date) => `${d.getHours()}:${String(d.getMinutes()).padStart(2, "0")}`;

describe("createMinuteClock", () => {
  it("starts at the clock's time and moves on each minute boundary of that clock", () => {
    const time = movingClock(new Date(2026, 9, 14, 12, 0, 45, 500));
    createRoot((dispose) => {
      const now = createMinuteClock(time.clock);
      expect(hhmm(now())).toBe("12:00");

      // The clock is at 12:01:00.000 once 14.5 s have passed; one millisecond earlier it is not.
      time.set(new Date(2026, 9, 14, 12, 0, 59, 999));
      vi.advanceTimersByTime(14_499);
      expect(hhmm(now())).toBe("12:00");
      time.set(new Date(2026, 9, 14, 12, 1, 0, 0));
      vi.advanceTimersByTime(1);
      expect(hhmm(now())).toBe("12:01");

      time.set(new Date(2026, 9, 14, 12, 2, 0, 0));
      vi.advanceTimersByTime(60_000);
      expect(hhmm(now())).toBe("12:02");
      dispose();
    });
  });

  it("keeps ticking every minute after the first one", () => {
    const time = movingClock(new Date(2026, 9, 14, 12, 0, 45, 500));
    createRoot((dispose) => {
      const now = createMinuteClock(time.clock);
      vi.advanceTimersByTime(14_500);
      for (const minute of [2, 3, 4]) {
        time.set(new Date(2026, 9, 14, 12, minute, 0, 0));
        vi.advanceTimersByTime(60_000);
        expect(hhmm(now())).toBe(`12:0${minute}`);
      }
      dispose();
    });
  });

  it("clears its timers when the owner is disposed, before and after the first tick", () => {
    const time = movingClock(new Date(2026, 9, 14, 12, 0, 45, 500));
    createRoot((dispose) => {
      createMinuteClock(time.clock);
      expect(vi.getTimerCount()).toBe(1);
      dispose();
    });
    expect(vi.getTimerCount()).toBe(0);

    createRoot((dispose) => {
      createMinuteClock(time.clock);
      vi.advanceTimersByTime(14_500);
      expect(vi.getTimerCount()).toBe(1); // the interval
      dispose();
    });
    expect(vi.getTimerCount()).toBe(0);
  });
});

/** Make the document report `state`, and fire the event that says it changed. */
function setVisibility(state: "visible" | "hidden") {
  Object.defineProperty(document, "visibilityState", { configurable: true, get: () => state });
  document.dispatchEvent(new Event("visibilitychange"));
}

afterEach(() => {
  Reflect.deleteProperty(document, "visibilityState");
  vi.restoreAllMocks();
});

/** Run `run` in a reactive root that is disposed afterwards, even when an assertion in it fails (so one failure does not leave a clock behind to confuse the tests after it). */
function inRoot(run: () => void) {
  createRoot((dispose) => {
    try {
      run();
    } finally {
      dispose();
    }
  });
}

describe("createMinuteClock after a sleep", () => {
  it("puts the tick that comes late, and the ones after it, back on the minute", () => {
    const time = movingClock(new Date(2026, 9, 14, 12, 0, 45, 500));
    inRoot(() => {
      const now = createMinuteClock(time.clock);
      // The machine slept; its timer fires at 12:07:13.2 instead of 12:01:00.
      time.set(new Date(2026, 9, 14, 12, 7, 13, 200));
      vi.advanceTimersToNextTimer();
      expect(hhmm(now())).toBe("12:07");

      // The next tick is the 12:08:00.000 of the clock (46.8 s away), not a minute after the late one.
      time.set(new Date(2026, 9, 14, 12, 7, 59, 999));
      vi.advanceTimersByTime(46_799);
      expect(hhmm(now())).toBe("12:07");
      time.set(new Date(2026, 9, 14, 12, 8, 0, 0));
      vi.advanceTimersByTime(1);
      expect(hhmm(now())).toBe("12:08");
      expect(vi.getTimerCount()).toBe(1);
    });
  });

  it("aims every tick at the next minute of the clock, whatever the one before it did", () => {
    const time = movingClock(new Date(2026, 9, 14, 12, 0, 0, 0));
    inRoot(() => {
      const now = createMinuteClock(time.clock);
      // Each timer fires 20 s late; the chain keeps to the minute, not to 60 s after the last tick.
      for (const minute of [1, 2, 3]) {
        time.set(new Date(2026, 9, 14, 12, minute, 20, 0));
        vi.advanceTimersToNextTimer();
        expect(hhmm(now())).toBe(`12:0${minute}`);
        time.set(new Date(2026, 9, 14, 12, minute + 1, 0, 0));
        vi.advanceTimersByTime(40_000);
        expect(hhmm(now())).toBe(`12:0${minute + 1}`);
        expect(vi.getTimerCount()).toBe(1);
        // That tick came on time, so the next one is a full minute away.
        time.set(new Date(2026, 9, 14, 12, minute + 1, 0, 0));
        vi.advanceTimersByTime(59_999);
      }
    });
  });
});

describe("createMinuteClock on focus and wake", () => {
  it("ticks at once when the window gets the focus, and counts the minute from there", () => {
    const time = movingClock(new Date(2026, 9, 14, 12, 0, 10, 0));
    inRoot(() => {
      const now = createMinuteClock(time.clock);
      time.set(new Date(2026, 9, 14, 12, 9, 40, 0));
      window.dispatchEvent(new Event("focus"));
      expect(hhmm(now())).toBe("12:09");

      // The pending timer was the old one: only one timer is left and it is aimed at 12:10:00.
      expect(vi.getTimerCount()).toBe(1);
      time.set(new Date(2026, 9, 14, 12, 9, 59, 999));
      vi.advanceTimersByTime(19_999);
      expect(hhmm(now())).toBe("12:09");
      time.set(new Date(2026, 9, 14, 12, 10, 0, 0));
      vi.advanceTimersByTime(1);
      expect(hhmm(now())).toBe("12:10");
    });
  });

  it("ticks at once when the document becomes visible, and re-aligns", () => {
    const time = movingClock(new Date(2026, 9, 14, 12, 0, 10, 0));
    inRoot(() => {
      const now = createMinuteClock(time.clock);
      time.set(new Date(2026, 9, 14, 12, 9, 40, 0));
      setVisibility("visible");
      expect(hhmm(now())).toBe("12:09");
      expect(vi.getTimerCount()).toBe(1);
      time.set(new Date(2026, 9, 14, 12, 10, 0, 0));
      vi.advanceTimersByTime(20_000);
      expect(hhmm(now())).toBe("12:10");
    });
  });

  it("does not tick when the document is hidden", () => {
    const time = movingClock(new Date(2026, 9, 14, 12, 0, 10, 0));
    inRoot(() => {
      const now = createMinuteClock(time.clock);
      const before = now();
      time.set(new Date(2026, 9, 14, 12, 9, 40, 0));
      setVisibility("hidden");
      expect(now()).toBe(before);
      expect(hhmm(now())).toBe("12:00");
    });
  });

  it("removes its listeners and its timer when the owner is disposed", () => {
    const time = movingClock(new Date(2026, 9, 14, 12, 0, 10, 0));
    let now: () => Date = () => time.clock();
    createRoot((dispose) => {
      now = createMinuteClock(time.clock);
      dispose();
    });
    const before = now();
    time.set(new Date(2026, 9, 14, 12, 9, 40, 0));
    window.dispatchEvent(new Event("focus"));
    setVisibility("visible");
    expect(now()).toBe(before);
    expect(vi.getTimerCount()).toBe(0);
  });
});

describe("useNow", () => {
  it("makes a clock of its own outside a provider", () => {
    const time = movingClock(new Date(2026, 9, 14, 12, 0, 10, 0));
    inRoot(() => {
      const now = useNow(time.clock);
      time.set(new Date(2026, 9, 14, 12, 9, 40, 0));
      window.dispatchEvent(new Event("focus"));
      expect(hhmm(now())).toBe("12:09");
    });
    expect(vi.getTimerCount()).toBe(0);
  });

  it("shares the provider's clock, and makes none (no timer, no listener) when it has one", () => {
    const time = movingClock(new Date(2026, 9, 14, 12, 0, 10, 0));
    const listen = vi.spyOn(window, "addEventListener");
    inRoot(() => {
      const shared = createMinuteClock(time.clock);
      expect(vi.getTimerCount()).toBe(1);
      const listeners = listen.mock.calls.length;
      let seen: (() => Date) | undefined;
      MinuteClockContext.Provider({
        value: shared,
        get children() {
          seen = useNow(() => new Date(1999, 0, 1));
          return undefined;
        },
      });
      expect(seen).toBe(shared);
      expect(vi.getTimerCount()).toBe(1);
      expect(listen.mock.calls.length).toBe(listeners);
    });
  });
});
