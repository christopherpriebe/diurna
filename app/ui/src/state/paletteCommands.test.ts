import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { type Api, ApiError } from "../lib/api";
import { deferred } from "../test/async";
import { createFakeApi } from "../test/fakeApi";
import { paletteCommand } from "../test/paletteFixtures";
import { PREVIEW_DEBOUNCE_MS, type PaletteCommandDeps, type PaletteCommands, createPaletteCommands, ranMessage } from "./paletteCommands";

const A = paletteCommand("a");
const B = paletteCommand("b");

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

/** Run `body` with the palette commands over `overrides`; `deps` replace the app's connections. */
async function withCommands(
  overrides: Partial<Api>,
  body: (c: PaletteCommands, deps: PaletteCommandDeps) => Promise<void>,
  extra: Partial<PaletteCommandDeps> = {},
) {
  const deps: PaletteCommandDeps = {
    plugins: () => [],
    selection: () => null,
    day: () => "2026-10-14",
    close: vi.fn(),
    exclusive: (task) => task(),
    afterRun: vi.fn(),
    toasts: { show: vi.fn() },
    ...extra,
  };
  await createRoot(async (dispose) => {
    try {
      await body(createPaletteCommands(createFakeApi({ overrides }), deps), deps);
    } finally {
      dispose();
    }
  });
}

const preview = (id: string, token = `tok-${id}`) => ({ summary: `Summary ${id}`, details: [], edits: 1, token });
const answer = (_p: string, id: string) => Promise.resolve(preview(id));
const result = (summary: string, rerun = false) => ({ summary, details: [], edits: 1, rerun, undo_step: null });

describe("the preview of the active command", () => {
  it("is asked for once the command has rested, and not at all when the active entry moves off it first", async () => {
    const previewCommand = vi.fn(answer);
    await withCommands({ previewCommand }, async (c) => {
      c.follow(A);
      await vi.advanceTimersByTimeAsync(PREVIEW_DEBOUNCE_MS - 1);
      c.follow(null); // a hit became active
      await vi.advanceTimersByTimeAsync(PREVIEW_DEBOUNCE_MS * 2);
      expect(previewCommand).not.toHaveBeenCalled();
      expect(c.view()).toEqual({ status: "none" });
      c.follow(B);
      await vi.advanceTimersByTimeAsync(PREVIEW_DEBOUNCE_MS);
      expect(previewCommand).toHaveBeenCalledExactlyOnceWith("p", "b", null);
      expect(c.view()).toEqual({ status: "ready", summary: "Summary b", details: [] });
      expect(c.summary()).toBe("Summary b");
    });
  });

  it("is asked for at once by previewNow", async () => {
    const previewCommand = vi.fn(answer);
    await withCommands({ previewCommand }, async (c) => {
      c.follow(A);
      await c.previewNow();
      expect(previewCommand).toHaveBeenCalledTimes(1);
      expect(c.view()).toMatchObject({ status: "ready", summary: "Summary a" });
      await vi.advanceTimersByTimeAsync(PREVIEW_DEBOUNCE_MS * 2);
      expect(previewCommand).toHaveBeenCalledTimes(1);
    });
  });

  it("is still shown for the active command when another one is run meanwhile (a click)", async () => {
    await withCommands({ previewCommand: vi.fn(answer), runCommand: async () => result("x") }, async (c) => {
      c.follow(A);
      c.run(B);
      await vi.advanceTimersByTimeAsync(PREVIEW_DEBOUNCE_MS);
      expect(c.view()).toMatchObject({ status: "ready", summary: "Summary a" });
    });
  });

  it("does not keep an error, so the command is asked again", async () => {
    let first = true;
    const previewCommand = vi.fn(async (_p: string, id: string) => {
      if (first) {
        first = false;
        throw new ApiError("internal", "boom");
      }
      return preview(id);
    });
    await withCommands({ previewCommand }, async (c) => {
      c.follow(A);
      await vi.advanceTimersByTimeAsync(PREVIEW_DEBOUNCE_MS);
      expect(c.view()).toEqual({ status: "error", message: "boom" });
      c.follow(B);
      c.follow(A);
      await vi.advanceTimersByTimeAsync(PREVIEW_DEBOUNCE_MS);
      expect(previewCommand).toHaveBeenCalledTimes(2); // A twice: B was passed over
      expect(c.view()).toMatchObject({ status: "ready", summary: "Summary a" });
    });
  });
});

describe("running", () => {
  it("is busy while it runs", async () => {
    const run = deferred<ReturnType<typeof result>>();
    await withCommands({ previewCommand: vi.fn(answer), runCommand: () => run.promise }, async (c) => {
      expect(c.running()).toBe(false);
      c.run(A);
      await vi.advanceTimersByTimeAsync(0);
      expect(c.running()).toBe(true);
      expect(c.summary()).toBe("Running…");
      run.resolve(result("Summary a"));
      await vi.advanceTimersByTimeAsync(0);
      expect(c.running()).toBe(false);
    });
  });

  it("is not busy for a palette opened while an earlier session's run goes on, which can run a command of its own", async () => {
    const first = deferred<ReturnType<typeof result>>();
    const runCommand = vi.fn((_p: string, id: string) => (id === "a" ? first.promise : Promise.resolve(result("b done"))));
    await withCommands({ previewCommand: vi.fn(answer), runCommand }, async (c, deps) => {
      c.run(A);
      await vi.advanceTimersByTimeAsync(0);
      expect(c.running()).toBe(true);
      c.reset(); // closed, then opened again
      expect(c.running()).toBe(false);
      expect(c.summary()).toBeNull();
      c.run(B);
      await vi.advanceTimersByTimeAsync(0);
      expect(runCommand).toHaveBeenCalledTimes(2);
      expect(deps.close).toHaveBeenCalledTimes(1); // B's, in the session it started in
      first.resolve(result("a done"));
      await vi.advanceTimersByTimeAsync(0);
      expect(c.running()).toBe(false);
      expect(deps.toasts.show).toHaveBeenCalledWith("Ran: a");
    });
  });

  it("keeps a newer session's run marked busy when an earlier session's run ends", async () => {
    const first = deferred<ReturnType<typeof result>>();
    const second = deferred<ReturnType<typeof result>>();
    const runCommand = vi.fn((_p: string, id: string) => (id === "a" ? first.promise : second.promise));
    await withCommands({ previewCommand: vi.fn(answer), runCommand }, async (c) => {
      c.run(A);
      await vi.advanceTimersByTimeAsync(0);
      c.reset();
      c.run(B);
      await vi.advanceTimersByTimeAsync(0);
      expect(c.running()).toBe(true);
      first.resolve(result("a done"));
      await vi.advanceTimersByTimeAsync(0);
      expect(c.running()).toBe(true);
      second.resolve(result("b done"));
      await vi.advanceTimersByTimeAsync(0);
      expect(c.running()).toBe(false);
    });
  });

  it("sends nothing when the palette closed before the command was sent", async () => {
    const gate = deferred<void>();
    const runCommand = vi.fn(async () => result("x"));
    await withCommands(
      { previewCommand: vi.fn(answer), runCommand },
      async (c, deps) => {
        c.run(A);
        await vi.advanceTimersByTimeAsync(0);
        c.reset(); // Escape while the panel's queue is busy
        gate.resolve();
        await vi.advanceTimersByTimeAsync(0);
        expect(runCommand).not.toHaveBeenCalled();
        expect(deps.close).not.toHaveBeenCalled();
        expect(deps.toasts.show).not.toHaveBeenCalled();
        expect(c.running()).toBe(false);
      },
      { exclusive: (task) => gate.promise.then(task) },
    );
  });

  it("leaves the palette alone and toasts the outcome when it closed after the command was sent", async () => {
    const run = deferred<ReturnType<typeof result>>();
    await withCommands({ previewCommand: vi.fn(answer), runCommand: () => run.promise }, async (c, deps) => {
      c.run(A);
      await vi.advanceTimersByTimeAsync(0);
      c.reset();
      run.resolve(result("Summary a"));
      await vi.advanceTimersByTimeAsync(0);
      expect(deps.close).not.toHaveBeenCalled();
      expect(deps.afterRun).toHaveBeenCalledTimes(1);
      expect(deps.toasts.show).toHaveBeenCalledExactlyOnceWith("Ran: a");
    });
  });

  it("announces a command with the step it recorded, and one that recorded none plainly", async () => {
    const announce = vi.fn();
    const show = vi.fn();
    // `b` had edits that changed nothing: the store drops its empty step, so the result carries none.
    const runCommand = vi.fn(async (_p: string, id: string) => ({ ...result(`Summary ${id}`), undo_step: id === "a" ? 7 : null }));
    await withCommands(
      { previewCommand: vi.fn(answer), runCommand },
      async (c) => {
        c.run(A);
        await vi.advanceTimersByTimeAsync(0);
        expect(announce).toHaveBeenCalledExactlyOnceWith("Ran: a", 7);
        expect(show).not.toHaveBeenCalled();
        c.reset();
        c.run(B);
        await vi.advanceTimersByTimeAsync(0);
        expect(show).toHaveBeenCalledExactlyOnceWith("Ran: b");
        expect(announce).toHaveBeenCalledOnce();
      },
      { toasts: { show, announce } },
    );
  });

  it("toasts a failure when the palette closed meanwhile, and shows none in the palette", async () => {
    const run = deferred<ReturnType<typeof result>>();
    await withCommands({ previewCommand: vi.fn(answer), runCommand: () => run.promise }, async (c, deps) => {
      c.run(A);
      await vi.advanceTimersByTimeAsync(0);
      c.reset();
      run.reject(new ApiError("internal", "edit 1: full"));
      await vi.advanceTimersByTimeAsync(0);
      expect(deps.toasts.show).toHaveBeenCalledExactlyOnceWith('Could not run "a": edit 1: full', "danger");
      expect(c.error()).toBeNull();
    });
  });

  it("shows a failure in the palette until the active command or the query changes", async () => {
    await withCommands(
      {
        previewCommand: vi.fn(answer),
        runCommand: async () => {
          throw new ApiError("internal", "nope");
        },
      },
      async (c) => {
        c.follow(A);
        c.run(A);
        await vi.advanceTimersByTimeAsync(0);
        expect(c.error()).toBe("nope");
        c.follow(A); // the same command again keeps it
        expect(c.error()).toBe("nope");
        c.clearError(); // the query changed
        expect(c.error()).toBeNull();
        c.run(A);
        await vi.advanceTimersByTimeAsync(0);
        expect(c.error()).toBe("nope");
        c.follow(B);
        expect(c.error()).toBeNull();
      },
    );
  });
});

describe("ranMessage", () => {
  it("names the command, and the new summary only when a plugin asked again says something else", () => {
    expect(ranMessage("Add tag", "S", { summary: "S", rerun: false })).toBe("Ran: Add tag");
    expect(ranMessage("Add tag", "S", { summary: "other", rerun: false })).toBe("Ran: Add tag");
    expect(ranMessage("Add tag", "S", { summary: "S", rerun: true })).toBe("Ran: Add tag");
    expect(ranMessage("Add tag", "S", { summary: "T", rerun: true })).toBe("Ran: Add tag. Now: T");
  });
});
