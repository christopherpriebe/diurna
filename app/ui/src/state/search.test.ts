import { createRoot, createSignal } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { type Api, ApiError, type SearchHit } from "../lib/api";
import { deferred } from "../test/async";
import { createFakeApi } from "../test/fakeApi";
import { paletteCommand as command } from "../test/paletteFixtures";
import { itemHit, todoHit } from "../test/searchHits";
import { SEARCH_COMMANDS_PROMPT, SEARCH_DEBOUNCE_MS, SEARCH_PROMPT, createSearch } from "./search";

/** Run `body` inside a reactive root with a search on `overrides`. */
async function withSearch(
  overrides: Partial<Api>,
  body: (search: ReturnType<typeof createSearch>, onPick: ReturnType<typeof vi.fn>) => Promise<void>,
) {
  const onPick = vi.fn();
  await createRoot(async (dispose) => {
    try {
      await body(createSearch(createFakeApi({ overrides }), onPick), onPick);
    } finally {
      dispose();
    }
  });
}

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

describe("createSearch", () => {
  it("is closed and shows the prompt at first", async () => {
    await withSearch({}, async (s) => {
      expect(s.open()).toBe(false);
      expect(s.message()).toBe(SEARCH_PROMPT);
      expect(s.hits()).toEqual([]);
    });
  });

  it("searches once after the debounce with the trimmed text", async () => {
    const search = vi.fn(async () => [itemHit("Gym")]);
    await withSearch({ search }, async (s) => {
      s.show();
      s.setQuery("g");
      s.setQuery("gy");
      s.setQuery("  gym ");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS - 1);
      expect(search).not.toHaveBeenCalled();
      await vi.advanceTimersByTimeAsync(1);
      expect(search).toHaveBeenCalledExactlyOnceWith("gym");
      expect(s.hits()).toHaveLength(1);
      expect(s.message()).toBeNull();
    });
  });

  it("ignores an answer that arrives after newer input", async () => {
    const answers: Record<string, ReturnType<typeof deferred<SearchHit[]>>> = {};
    const search = vi.fn((q: string) => (answers[q] = deferred<SearchHit[]>()).promise);
    await withSearch({ search }, async (s) => {
      s.show();
      s.setQuery("ab");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      s.setQuery("abc");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      expect(search).toHaveBeenCalledTimes(2);
      answers.abc?.resolve([itemHit("abc")]);
      await vi.advanceTimersByTimeAsync(0);
      answers.ab?.resolve([itemHit("ab-old"), itemHit("ab-old2")]);
      await vi.advanceTimersByTimeAsync(0);
      expect(s.hits().map((h) => (h.type === "item" ? h.title : ""))).toEqual(["abc"]);
    });
  });

  it("ignores an answer that arrives while the next text is still debouncing", async () => {
    const first = deferred<SearchHit[]>();
    const search = vi.fn().mockReturnValueOnce(first.promise).mockResolvedValue([itemHit("new")]);
    await withSearch({ search }, async (s) => {
      s.show();
      s.setQuery("old");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      s.setQuery("older");
      first.resolve([itemHit("stale")]);
      await vi.advanceTimersByTimeAsync(0);
      expect(s.hits()).toEqual([]);
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      expect(s.hits()).toHaveLength(1);
    });
  });

  it("clears at once for an empty query, without a request, and drops the answer in flight", async () => {
    const pending = deferred<SearchHit[]>();
    const search = vi.fn(() => pending.promise);
    await withSearch({ search }, async (s) => {
      s.show();
      s.setQuery("abc");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      s.setQuery("   ");
      expect(s.message()).toBe(SEARCH_PROMPT);
      pending.resolve([itemHit("late")]);
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS * 2);
      expect(s.hits()).toEqual([]);
      expect(search).toHaveBeenCalledOnce();
    });
  });

  it("says nothing matches only for the answered query", async () => {
    const search = vi.fn(async (q: string) => (q === "none" ? [] : [itemHit("x")]));
    await withSearch({ search }, async (s) => {
      s.show();
      s.setQuery("none");
      expect(s.message()).toBeNull(); // not answered yet
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      expect(s.message()).toBe("Nothing matches “none”.");
      s.setQuery("none2");
      expect(s.message()).toBeNull(); // the old answer is about other text
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      expect(s.message()).toBeNull();
      expect(s.hits()).toHaveLength(1);
    });
  });

  it("reports a failed search and no hits", async () => {
    const search = vi.fn(async () => {
      throw new ApiError("internal", "database is locked");
    });
    await withSearch({ search }, async (s) => {
      s.show();
      s.setQuery("abc");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      expect(s.error()).toBe("database is locked");
      expect(s.hits()).toEqual([]);
      expect(s.message()).toBeNull();
    });
  });

  it("searches at once when opened with text still in the input", async () => {
    const search = vi.fn(async () => [itemHit("x")]);
    await withSearch({ search }, async (s) => {
      s.show();
      s.setQuery("abc");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      s.hide();
      search.mockClear();
      s.show();
      expect(s.query()).toBe("abc");
      expect(search).toHaveBeenCalledExactlyOnceWith("abc");
    });
  });

  it("counts shows, also while open", async () => {
    await withSearch({}, async (s) => {
      s.show();
      s.show();
      expect(s.shown()).toBe(2);
      expect(s.open()).toBe(true);
    });
  });

  it("drops a pending search and a late answer when closed", async () => {
    const pending = deferred<SearchHit[]>();
    const search = vi.fn(() => pending.promise);
    await withSearch({ search }, async (s) => {
      s.show();
      s.setQuery("abc");
      s.hide();
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS * 2);
      expect(search).not.toHaveBeenCalled();
      s.show();
      s.hide();
      pending.resolve([itemHit("late")]);
      await vi.advanceTimersByTimeAsync(0);
      expect(s.hits()).toEqual([]);
    });
  });

  describe("active hit", () => {
    const three = async () => [itemHit("a"), todoHit("b"), itemHit("c")];

    it("starts on the first, moves and stops at both ends", async () => {
      await withSearch({ search: three }, async (s) => {
        s.show();
        s.setQuery("abc");
        await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
        expect(s.active()).toBe(0);
        s.move(-1);
        expect(s.active()).toBe(0);
        s.move(1);
        s.move(1);
        s.move(1);
        expect(s.active()).toBe(2);
        s.setActive(1);
        expect(s.activeHit()?.type).toBe("todo");
        s.setActive(7);
        expect(s.active()).toBe(1);
      });
    });

    it("goes back to the first when new hits arrive", async () => {
      await withSearch({ search: three }, async (s) => {
        s.show();
        s.setQuery("abc");
        await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
        s.move(1);
        s.setQuery("abcd");
        await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
        expect(s.active()).toBe(0);
      });
    });

    it("has no active hit without hits and ignores moves", async () => {
      await withSearch({}, async (s) => {
        s.move(1);
        expect(s.active()).toBe(0);
        expect(s.activeHit()).toBeNull();
      });
    });
  });

  describe("pick", () => {
    it("closes the palette and hands over the active hit, or the one given", async () => {
      await withSearch({ search: async () => [itemHit("a"), todoHit("b")] }, async (s, onPick) => {
        s.show();
        s.setQuery("ab");
        await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
        s.move(1);
        s.pick();
        expect(s.open()).toBe(false);
        expect(onPick).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ type: "todo" }));
        s.show();
        await vi.advanceTimersByTimeAsync(0);
        s.pick(0);
        expect(onPick).toHaveBeenLastCalledWith(expect.objectContaining({ type: "item" }));
      });
    });

    describe("while the shown hits are for older text", () => {
      const oldHits = async () => [itemHit("old")];
      const title = (hit: unknown) => (hit as { title?: string }).title;

      it("searches for the current text at once and picks from that answer", async () => {
        const fresh = deferred<SearchHit[]>();
        const search = vi.fn().mockImplementationOnce(oldHits).mockReturnValueOnce(fresh.promise);
        await withSearch({ search }, async (s, onPick) => {
          s.show();
          s.setQuery("ol");
          await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
          s.setQuery("new"); // debouncing: the shown hit is still "old"
          s.pick();
          expect(search).toHaveBeenLastCalledWith("new");
          expect(onPick).not.toHaveBeenCalled();
          expect(s.open()).toBe(true);
          fresh.resolve([itemHit("new-1"), itemHit("new-2")]);
          await vi.advanceTimersByTimeAsync(0);
          expect(onPick).toHaveBeenCalledOnce();
          expect(title(onPick.mock.calls[0]?.[0])).toBe("new-1");
          expect(s.open()).toBe(false);
          await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS * 2);
          expect(search).toHaveBeenCalledTimes(2); // the debounce timer was cancelled
        });
      });

      it("also waits for a request in flight for the current text", async () => {
        const fresh = deferred<SearchHit[]>();
        const search = vi.fn().mockImplementationOnce(oldHits).mockReturnValueOnce(fresh.promise);
        await withSearch({ search }, async (s, onPick) => {
          s.show();
          s.setQuery("ol");
          await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
          s.setQuery("new");
          await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS); // request for "new" is in flight
          s.pick();
          expect(onPick).not.toHaveBeenCalled();
          fresh.resolve([itemHit("new-1")]);
          await vi.advanceTimersByTimeAsync(0);
          expect(title(onPick.mock.calls[0]?.[0])).toBe("new-1");
        });
      });

      it("does not pick if the user typed on or closed the palette before the answer", async () => {
        const first = deferred<SearchHit[]>();
        const search = vi.fn().mockImplementationOnce(oldHits).mockReturnValueOnce(first.promise).mockResolvedValue([itemHit("x")]);
        await withSearch({ search }, async (s, onPick) => {
          s.show();
          s.setQuery("ol");
          await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
          s.setQuery("new");
          s.pick();
          s.setQuery("newer");
          first.resolve([itemHit("new-1")]);
          await vi.advanceTimersByTimeAsync(0);
          expect(onPick).not.toHaveBeenCalled();
          expect(s.open()).toBe(true);
        });
      });

      it("picks the hit that was clicked, as shown, without a new search", async () => {
        const search = vi.fn(oldHits);
        await withSearch({ search }, async (s, onPick) => {
          s.show();
          s.setQuery("ol");
          await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
          s.setQuery("new");
          s.pick(0);
          expect(title(onPick.mock.calls[0]?.[0])).toBe("old");
          expect(search).toHaveBeenCalledTimes(1);
        });
      });
    });

    it("does nothing without hits", async () => {
      await withSearch({}, async (s, onPick) => {
        s.show();
        s.pick();
        expect(s.open()).toBe(true);
        expect(onPick).not.toHaveBeenCalled();
      });
    });
  });

  describe("focus", () => {
    it("gives focus back to the opener on hide, but not when told not to", async () => {
      const opener = document.createElement("button");
      document.body.append(opener);
      try {
        await withSearch({}, async (s) => {
          opener.focus();
          s.show();
          document.body.focus();
          s.hide();
          expect(opener).toHaveFocus();
          opener.blur();
          s.show();
          s.hide({ restoreFocus: false });
          expect(opener).not.toHaveFocus();
        });
      } finally {
        opener.remove();
      }
    });
  });
});

describe("createSearch with plugin commands", () => {
  /** Two commands that every query finds, and a search that answers two hits. */
  async function withCommands(body: (s: ReturnType<typeof createSearch>, run: ReturnType<typeof vi.fn>, onPick: ReturnType<typeof vi.fn>) => Promise<void>) {
    const run = vi.fn();
    const onPick = vi.fn();
    const search = async () => [itemHit("a"), itemHit("b")];
    await createRoot(async (dispose) => {
      try {
        const s = createSearch(createFakeApi({ overrides: { search } }), onPick, { list: () => [command("one"), command("two")], run });
        await body(s, run, onPick);
      } finally {
        dispose();
      }
    });
  }

  it("lists the commands first, active from the start, and moves through the commands and then the hits", async () => {
    await withCommands(async (s) => {
      s.show();
      s.setQuery("x");
      expect(s.commands().map((c) => c.id)).toEqual(["one", "two"]);
      expect(s.activeCommand()?.id).toBe("one");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      expect(s.active()).toBe(0); // the answer leaves the active command alone
      s.move(1);
      expect(s.activeCommand()?.id).toBe("two");
      s.move(1);
      expect(s.activeCommand()).toBeNull();
      expect(s.activeHit()).toMatchObject({ item_id: "a" });
      s.move(1);
      s.move(1);
      expect(s.active()).toBe(3);
    });
  });

  it("moves the active entry to the first hit only when it was on a hit", async () => {
    await withCommands(async (s) => {
      s.show();
      s.setQuery("x");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      s.setActive(3);
      s.setQuery("xy");
      expect(s.active()).toBe(0); // typing starts over at the first entry
      s.setActive(3);
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      expect(s.active()).toBe(2); // a new answer: the first hit, after the two commands
    });
  });

  it("runs an active command on Enter without waiting for the search, and keeps the palette open", async () => {
    await withCommands(async (s, run, onPick) => {
      s.show();
      s.setQuery("x");
      s.pick();
      expect(run).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ id: "one" }));
      expect(s.open()).toBe(true);
      expect(onPick).not.toHaveBeenCalled();
    });
  });

  it("runs the command that is clicked and opens the hit that is clicked", async () => {
    await withCommands(async (s, run, onPick) => {
      s.show();
      s.setQuery("x");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      s.pick(1);
      expect(run).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ id: "two" }));
      s.pick(3);
      expect(onPick).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ item_id: "b" }));
      expect(s.open()).toBe(false);
    });
  });

  it("says nothing matches only when no command does either", async () => {
    await withCommands(async (s) => {
      s.show();
      s.setQuery("x");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      expect(s.message()).toBeNull();
    });
  });

  it("keeps the active command when the list changes under it, and a hit's place after the commands", async () => {
    const run = vi.fn();
    const [shown, setShown] = createSignal([command("one"), command("two")]);
    await createRoot(async (dispose) => {
      try {
        const s = createSearch(createFakeApi({ overrides: { search: async () => [itemHit("a"), itemHit("b")] } }), vi.fn(), {
          list: () => shown(),
          run,
        });
        s.show();
        s.setQuery("x");
        await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
        s.setActive(1);
        setShown([command("zero"), command("one"), command("two")]); // a plugin came on, say
        expect(s.activeCommand()?.id).toBe("two");
        setShown([command("two")]);
        expect(s.activeCommand()?.id).toBe("two");
        setShown([command("other")]); // the active one is gone: the first
        expect(s.active()).toBe(0);
        s.setActive(2); // the second hit
        setShown([command("a"), command("b"), command("c")]);
        expect(s.activeHit()).toMatchObject({ item_id: "b" });
      } finally {
        dispose();
      }
    });
  });

  it("says in its prompt that commands can be run only when some are offered", async () => {
    await withCommands(async (s) => expect(s.message()).toBe(SEARCH_COMMANDS_PROMPT));
    await withSearch({}, async (s) => expect(s.message()).toBe(SEARCH_PROMPT));
    await withCommands(async (s) => expect(s.canRunCommands()).toBe(true));
    await withSearch({}, async (s) => expect(s.canRunCommands()).toBe(false));
  });
});
