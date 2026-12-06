import { createRoot, createSignal } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { type AddedTask, type Api, ApiError, type QuickReading } from "../lib/api";
import { createFakeApi } from "../test/fakeApi";
import { PARSE_DEBOUNCE_MS, createQuickAdd } from "./quickAdd";

const reading = (title: string, extra: Partial<QuickReading> = {}): QuickReading => ({
  type_id: "core/event",
  title,
  date: "2026-10-13",
  start_min: 540,
  dur_min: 60,
  ...extra,
});

/** A `parseReadings` stub whose answers the test settles by hand: `answer(key, readings)` settles the call made with `key`. */
function manualParse(key: (text: string, date: string) => string = (text) => text) {
  const resolvers: Record<string, (r: QuickReading[]) => void> = {};
  const parse = vi.fn(
    (text: string, date: string) => new Promise<QuickReading[]>((r) => (resolvers[key(text, date)] = r)),
  );
  return { parse, answer: (k: string, r: QuickReading[]) => resolvers[k]?.(r) };
}

/** Run `body` inside a reactive root with a quick-add on `overrides`, for the `selected` date. */
async function withQuickAdd(
  overrides: Partial<Api>,
  body: (qa: ReturnType<typeof createQuickAdd>, onAdded: ReturnType<typeof vi.fn>) => Promise<void>,
  selected: () => string = () => "2026-10-14",
) {
  const onAdded = vi.fn();
  await createRoot(async (dispose) => {
    try {
      await body(createQuickAdd(createFakeApi({ overrides }), selected, onAdded), onAdded);
    } finally {
      dispose();
    }
  });
}

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

describe("createQuickAdd", () => {
  it("parses once after the debounce, with the selected date", async () => {
    const parse = vi.fn(async () => [reading("Gym")]);
    await withQuickAdd({ parseReadings: parse }, async (qa) => {
      qa.setInput("g");
      qa.setInput("gy");
      qa.setInput("gym");
      await vi.advanceTimersByTimeAsync(PARSE_DEBOUNCE_MS - 1);
      expect(parse).not.toHaveBeenCalled();
      await vi.advanceTimersByTimeAsync(1);
      expect(parse).toHaveBeenCalledExactlyOnceWith("gym", "2026-10-14");
      expect(qa.current()?.title).toBe("Gym");
    });
  });

  it("ignores an answer that arrives after newer input", async () => {
    const { parse, answer } = manualParse();
    await withQuickAdd({ parseReadings: parse }, async (qa) => {
      qa.setInput("a");
      await vi.advanceTimersByTimeAsync(PARSE_DEBOUNCE_MS);
      qa.setInput("ab");
      await vi.advanceTimersByTimeAsync(PARSE_DEBOUNCE_MS);
      answer("ab", [reading("AB")]);
      await vi.advanceTimersByTimeAsync(0);
      answer("a", [reading("A")]);
      await vi.advanceTimersByTimeAsync(0);
      expect(qa.readings().map((r) => r.title)).toEqual(["AB"]);
    });
  });

  it("clears at once for empty text and drops a pending answer", async () => {
    const { parse, answer } = manualParse();
    await withQuickAdd({ parseReadings: parse }, async (qa) => {
      qa.setInput("a");
      await vi.advanceTimersByTimeAsync(PARSE_DEBOUNCE_MS);
      qa.setInput("  ");
      expect(qa.input()).toBe("");
      answer("a", [reading("A")]);
      await vi.advanceTimersByTimeAsync(0);
      expect(qa.readings()).toEqual([]);
    });
  });

  it("cycles through the readings and wraps", async () => {
    await withQuickAdd(
      { parseReadings: async () => [reading("A"), reading("B"), reading("C")] },
      async (qa) => {
        qa.setInput("x");
        await vi.advanceTimersByTimeAsync(PARSE_DEBOUNCE_MS);
        expect(qa.index()).toBe(0);
        qa.cycle(1);
        qa.cycle(1);
        expect(qa.current()?.title).toBe("C");
        qa.cycle(1);
        expect(qa.current()?.title).toBe("A");
        qa.cycle(-1);
        expect(qa.current()?.title).toBe("C");
      },
    );
  });

  it("commits the current reading, clears and reports the new id", async () => {
    const quickAdd = vi.fn(async () => ({ id: "new-id", warnings: [], undo_step: null }));
    await withQuickAdd(
      { parseReadings: async () => [reading("A"), reading("B")], quickAdd },
      async (qa, onAdded) => {
        qa.setInput("x");
        await vi.advanceTimersByTimeAsync(PARSE_DEBOUNCE_MS);
        qa.cycle(1);
        await qa.commit();
        expect(quickAdd).toHaveBeenCalledExactlyOnceWith(reading("B"));
        expect(onAdded).toHaveBeenCalledWith("new-id", reading("B"), [], null);
        expect(qa.input()).toBe("");
        expect(qa.readings()).toEqual([]);
      },
    );
  });

  it("passes the warnings and the undo step of the add on", async () => {
    const quickAdd = vi.fn(async () => ({ id: "t1", warnings: ["Couldn't read \"13/45\" as a due date"], undo_step: 4 }));
    await withQuickAdd({ parseReadings: async () => [reading("A")], quickAdd }, async (qa, onAdded) => {
      qa.setInput("x");
      await vi.advanceTimersByTimeAsync(PARSE_DEBOUNCE_MS);
      await qa.commit();
      expect(onAdded).toHaveBeenCalledWith("t1", reading("A"), ["Couldn't read \"13/45\" as a due date"], 4);
    });
  });

  it("parses first when Enter comes before the debounce fired", async () => {
    const parse = vi.fn(async (text: string) => [reading(text)]);
    const quickAdd = vi.fn(async () => ({ id: "id", warnings: [], undo_step: null }));
    await withQuickAdd({ parseReadings: parse, quickAdd }, async (qa) => {
      qa.setInput("fast");
      await qa.commit();
      expect(quickAdd).toHaveBeenCalledExactlyOnceWith(reading("fast"));
    });
  });

  it("keeps the text and shows the error when adding fails", async () => {
    await withQuickAdd(
      {
        parseReadings: async () => [reading("A")],
        quickAdd: async () => {
          throw new ApiError("invalid", "nope");
        },
      },
      async (qa, onAdded) => {
        qa.setInput("x");
        await vi.advanceTimersByTimeAsync(PARSE_DEBOUNCE_MS);
        await qa.commit();
        expect(qa.error()?.message).toBe("nope");
        expect(qa.input()).toBe("x");
        expect(onAdded).not.toHaveBeenCalled();
      },
    );
  });

  it("shows a parse error and no readings", async () => {
    await withQuickAdd(
      {
        parseReadings: async () => {
          throw new ApiError("internal", "parser down");
        },
      },
      async (qa) => {
        qa.setInput("x");
        await vi.advanceTimersByTimeAsync(PARSE_DEBOUNCE_MS);
        expect(qa.error()?.message).toBe("parser down");
        expect(qa.current()).toBeNull();
      },
    );
  });

  it("parses again against a new selected date", async () => {
    const parse = vi.fn(async () => [reading("Gym")]);
    await createRoot(async (dispose) => {
      const [selected, setSelected] = createSignal("2026-10-14");
      const qa = createQuickAdd(createFakeApi({ overrides: { parseReadings: parse } }), selected, vi.fn());
      qa.setInput("gym tue");
      await vi.advanceTimersByTimeAsync(PARSE_DEBOUNCE_MS);
      setSelected("2026-10-21");
      await vi.advanceTimersByTimeAsync(PARSE_DEBOUNCE_MS);
      expect(parse).toHaveBeenLastCalledWith("gym tue", "2026-10-21");
      expect(parse).toHaveBeenCalledTimes(2);
      dispose();
    });
  });

  it("keeps text typed while Enter waits for its parse, and adds the reading of the Enter text", async () => {
    const { parse, answer } = manualParse();
    const quickAdd = vi.fn(async () => ({ id: "id", warnings: [], undo_step: null }));
    await withQuickAdd({ parseReadings: parse, quickAdd }, async (qa, onAdded) => {
      qa.setInput("gym");
      const done = qa.commit();
      qa.setInput("gym tue");
      answer("gym", [reading("Gym")]);
      await done;
      expect(quickAdd).toHaveBeenCalledExactlyOnceWith(reading("Gym"));
      expect(onAdded).toHaveBeenCalledWith("id", reading("Gym"), [], null);
      expect(qa.input()).toBe("gym tue");
      await vi.advanceTimersByTimeAsync(PARSE_DEBOUNCE_MS);
      expect(parse).toHaveBeenLastCalledWith("gym tue", "2026-10-14");
      answer("gym tue", [reading("Gym", { date: "2026-10-13" })]);
      await vi.advanceTimersByTimeAsync(0);
      expect(qa.current()?.title).toBe("Gym");
    });
  });

  it("discards an answer for older text that arrives during a new debounce", async () => {
    const { parse, answer } = manualParse();
    await withQuickAdd({ parseReadings: parse }, async (qa) => {
      qa.setInput("a");
      await vi.advanceTimersByTimeAsync(PARSE_DEBOUNCE_MS);
      qa.setInput("ab");
      answer("a", [reading("A")]);
      await vi.advanceTimersByTimeAsync(0);
      expect(qa.readings()).toEqual([]);
    });
  });

  it("adds once when commit is called twice without waiting", async () => {
    const quickAdd = vi.fn(async () => ({ id: "id", warnings: [], undo_step: null }));
    await withQuickAdd({ parseReadings: async () => [reading("A")], quickAdd }, async (qa) => {
      qa.setInput("a");
      await vi.advanceTimersByTimeAsync(PARSE_DEBOUNCE_MS);
      await Promise.all([qa.commit(), qa.commit()]);
      expect(quickAdd).toHaveBeenCalledOnce();
    });
  });

  it("does not parse after the owner is disposed during the debounce", async () => {
    const parse = vi.fn(async () => [reading("A")]);
    await createRoot(async (dispose) => {
      const qa = createQuickAdd(createFakeApi({ overrides: { parseReadings: parse } }), () => "2026-10-14", vi.fn());
      qa.setInput("a");
      dispose();
      await vi.advanceTimersByTimeAsync(PARSE_DEBOUNCE_MS * 2);
      expect(parse).not.toHaveBeenCalled();
    });
  });

  it("reuses the parse already in flight for the same text instead of asking again", async () => {
    const { parse, answer } = manualParse();
    const quickAdd = vi.fn(async () => ({ id: "id", warnings: [], undo_step: null }));
    await withQuickAdd({ parseReadings: parse, quickAdd }, async (qa) => {
      qa.setInput("gym");
      await vi.advanceTimersByTimeAsync(PARSE_DEBOUNCE_MS);
      const done = qa.commit();
      answer("gym", [reading("Gym")]);
      await done;
      expect(parse).toHaveBeenCalledOnce();
      expect(quickAdd).toHaveBeenCalledExactlyOnceWith(reading("Gym"));
    });
  });

  it("waits for the re-parse after the selected date changed instead of adding the old reading", async () => {
    const { parse, answer } = manualParse((_text, date) => date);
    const quickAdd = vi.fn(async () => ({ id: "id", warnings: [], undo_step: null }));
    const [selected, setSelected] = createSignal("2026-10-14");
    await withQuickAdd(
      { parseReadings: parse, quickAdd },
      async (qa) => {
        qa.setInput("gym tue");
        await vi.advanceTimersByTimeAsync(PARSE_DEBOUNCE_MS);
        answer("2026-10-14", [reading("Gym", { date: "2026-10-20" })]);
        await vi.advanceTimersByTimeAsync(0);
        setSelected("2026-10-21");
        await vi.advanceTimersByTimeAsync(PARSE_DEBOUNCE_MS);
        const done = qa.commit();
        await vi.advanceTimersByTimeAsync(0);
        expect(quickAdd).not.toHaveBeenCalled();
        answer("2026-10-21", [reading("Gym", { date: "2026-10-27" })]);
        await done;
        expect(quickAdd).toHaveBeenCalledExactlyOnceWith(reading("Gym", { date: "2026-10-27" }));
      },
      selected,
    );
  });

  it("does not show the error of a failed add when the text changed meanwhile", async () => {
    let fail: (e: unknown) => void = () => {};
    const quickAdd = vi.fn(() => new Promise<AddedTask>((_, reject) => (fail = reject)));
    await withQuickAdd({ parseReadings: async () => [reading("A")], quickAdd }, async (qa) => {
      qa.setInput("a");
      await vi.advanceTimersByTimeAsync(PARSE_DEBOUNCE_MS);
      const done = qa.commit();
      await vi.advanceTimersByTimeAsync(0); // the add is under way
      qa.setInput("ab");
      fail(new ApiError("invalid", "nope"));
      await done;
      expect(qa.error()).toBeNull();
      expect(qa.input()).toBe("ab");
    });
  });

  it("does nothing on commit for empty text", async () => {
    const quickAdd = vi.fn();
    await withQuickAdd({ quickAdd }, async (qa) => {
      await qa.commit();
      expect(quickAdd).not.toHaveBeenCalled();
    });
  });
});
