import { createRoot, createSignal } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { type Api, ApiError, type Proposal, type SearchHit, type SearchPage } from "../lib/api";
import { deferred } from "../test/async";
import { createFakeApi } from "../test/fakeApi";
import { paletteCommand as command } from "../test/paletteFixtures";
import { itemHit, page, todoHit } from "../test/searchHits";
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
    const search = vi.fn(async () => page([itemHit("Gym")]));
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
    const answers: Record<string, ReturnType<typeof deferred<SearchPage>>> = {};
    const search = vi.fn((q: string) => (answers[q] = deferred<SearchPage>()).promise);
    await withSearch({ search }, async (s) => {
      s.show();
      s.setQuery("ab");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      s.setQuery("abc");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      expect(search).toHaveBeenCalledTimes(2);
      answers.abc?.resolve(page([itemHit("abc")]));
      await vi.advanceTimersByTimeAsync(0);
      answers.ab?.resolve(page([itemHit("ab-old"), itemHit("ab-old2")]));
      await vi.advanceTimersByTimeAsync(0);
      expect(s.hits().map((h) => (h.type === "item" ? h.title : ""))).toEqual(["abc"]);
    });
  });

  it("ignores an answer that arrives while the next text is still debouncing", async () => {
    const first = deferred<SearchPage>();
    const search = vi.fn().mockReturnValueOnce(first.promise).mockResolvedValue(page([itemHit("new")]));
    await withSearch({ search }, async (s) => {
      s.show();
      s.setQuery("old");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      s.setQuery("older");
      first.resolve(page([itemHit("stale")]));
      await vi.advanceTimersByTimeAsync(0);
      expect(s.hits()).toEqual([]);
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      expect(s.hits()).toHaveLength(1);
    });
  });

  it("clears at once for an empty query, without a request, and drops the answer in flight", async () => {
    const pending = deferred<SearchPage>();
    const search = vi.fn(() => pending.promise);
    await withSearch({ search }, async (s) => {
      s.show();
      s.setQuery("abc");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      s.setQuery("   ");
      expect(s.message()).toBe(SEARCH_PROMPT);
      pending.resolve(page([itemHit("late")]));
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS * 2);
      expect(s.hits()).toEqual([]);
      expect(search).toHaveBeenCalledOnce();
    });
  });

  it("says nothing matches only for the answered query", async () => {
    const search = vi.fn(async (q: string) => (q === "none" ? page([]) : page([itemHit("x")])));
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
    const search = vi.fn(async () => page([itemHit("x")]));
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
    const pending = deferred<SearchPage>();
    const search = vi.fn(() => pending.promise);
    await withSearch({ search }, async (s) => {
      s.show();
      s.setQuery("abc");
      s.hide();
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS * 2);
      expect(search).not.toHaveBeenCalled();
      s.show();
      s.hide();
      pending.resolve(page([itemHit("late")]));
      await vi.advanceTimersByTimeAsync(0);
      expect(s.hits()).toEqual([]);
    });
  });

  describe("active hit", () => {
    const three = async () => page([itemHit("a"), todoHit("b"), itemHit("c")]);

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

  describe("a capped answer (D128)", () => {
    const capped = async () => page([itemHit("a"), todoHit("b"), itemHit("c")], 250);

    it("says how many hits were left out: the total minus the hits shown", async () => {
      await withSearch({ search: capped }, async (s) => {
        s.show();
        expect(s.more()).toBe(0);
        s.setQuery("abc");
        await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
        expect(s.hits()).toHaveLength(3);
        expect(s.more()).toBe(247);
      });
    });

    it("says nothing when no hit was left out", async () => {
      await withSearch({ search: async () => page([itemHit("a"), itemHit("b")]) }, async (s) => {
        s.show();
        s.setQuery("ab");
        await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
        expect(s.more()).toBe(0);
      });
    });

    it("forgets it when the query is cleared, when a newer answer has no more left out and when a search fails", async () => {
      const search = vi
        .fn<Api["search"]>()
        .mockResolvedValueOnce(page([itemHit("a")], 9))
        .mockResolvedValueOnce(page([itemHit("a")]))
        .mockResolvedValueOnce(page([itemHit("a")], 4))
        .mockRejectedValueOnce(new ApiError("internal", "database is locked"));
      await withSearch({ search }, async (s) => {
        s.show();
        s.setQuery("ab");
        await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
        expect(s.more()).toBe(8);
        s.setQuery("abc");
        await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
        expect(s.more()).toBe(0);
        s.setQuery("abcd");
        await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
        expect(s.more()).toBe(3);
        s.setQuery("");
        expect(s.more()).toBe(0);
        s.setQuery("abcde");
        await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
        expect(s.more()).toBe(0);
        expect(s.error()).toBe("database is locked");
      });
    });

    it("is not an entry: the active index, moves and the tail keep to the hits shown", async () => {
      await withSearch({ search: capped }, async (s, onPick) => {
        s.show();
        s.setQuery("abc");
        await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
        expect(s.proposalsAt()).toBe(3);
        expect(s.placesAt()).toBe(3);
        for (let i = 0; i < 6; i++) s.move(1);
        expect(s.active()).toBe(2); // stops at the last hit, never on the line after them
        s.setActive(3);
        expect(s.active()).toBe(2); // there is no entry 3
        s.pick();
        expect(onPick).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ item_id: "c" }));
      });
    });

    it("lets Enter pick the first hit, as with an answer that was not cut", async () => {
      await withSearch({ search: capped }, async (s, onPick) => {
        s.show();
        s.setQuery("abc");
        await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
        s.pick();
        expect(onPick).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ item_id: "a" }));
      });
    });
  });

  describe("pick", () => {
    it("closes the palette and hands over the active hit, or the one given", async () => {
      await withSearch({ search: async () => page([itemHit("a"), todoHit("b")]) }, async (s, onPick) => {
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
      const oldHits = async () => page([itemHit("old")]);
      const title = (hit: unknown) => (hit as { title?: string }).title;

      it("searches for the current text at once and picks from that answer", async () => {
        const fresh = deferred<SearchPage>();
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
          fresh.resolve(page([itemHit("new-1"), itemHit("new-2")]));
          await vi.advanceTimersByTimeAsync(0);
          expect(onPick).toHaveBeenCalledOnce();
          expect(title(onPick.mock.calls[0]?.[0])).toBe("new-1");
          expect(s.open()).toBe(false);
          await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS * 2);
          expect(search).toHaveBeenCalledTimes(2); // the debounce timer was cancelled
        });
      });

      it("also waits for a request in flight for the current text", async () => {
        const fresh = deferred<SearchPage>();
        const search = vi.fn().mockImplementationOnce(oldHits).mockReturnValueOnce(fresh.promise);
        await withSearch({ search }, async (s, onPick) => {
          s.show();
          s.setQuery("ol");
          await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
          s.setQuery("new");
          await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS); // request for "new" is in flight
          s.pick();
          expect(onPick).not.toHaveBeenCalled();
          fresh.resolve(page([itemHit("new-1")]));
          await vi.advanceTimersByTimeAsync(0);
          expect(title(onPick.mock.calls[0]?.[0])).toBe("new-1");
        });
      });

      it("does not pick if the user typed on or closed the palette before the answer", async () => {
        const first = deferred<SearchPage>();
        const search = vi.fn().mockImplementationOnce(oldHits).mockReturnValueOnce(first.promise).mockResolvedValue(page([itemHit("x")]));
        await withSearch({ search }, async (s, onPick) => {
          s.show();
          s.setQuery("ol");
          await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
          s.setQuery("new");
          s.pick();
          s.setQuery("newer");
          first.resolve(page([itemHit("new-1")]));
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
    const search = async () => page([itemHit("a"), itemHit("b")]);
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
        const s = createSearch(createFakeApi({ overrides: { search: async () => page([itemHit("a"), itemHit("b")]) } }), vi.fn(), {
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

describe("createSearch with a date to jump to", () => {
  /** Two commands and two hits for every query, and a jump source on Wed 14 Oct 2026. */
  async function withJump(body: (s: ReturnType<typeof createSearch>, go: ReturnType<typeof vi.fn>, run: ReturnType<typeof vi.fn>, onPick: ReturnType<typeof vi.fn>) => Promise<void>) {
    const go = vi.fn();
    const run = vi.fn();
    const onPick = vi.fn();
    const search = async () => page([itemHit("a"), itemHit("b")]);
    await createRoot(async (dispose) => {
      try {
        const source = { list: () => [command("one"), command("two")], run };
        const s = createSearch(createFakeApi({ overrides: { search } }), onPick, source, { today: () => "2026-10-14", go });
        await body(s, go, run, onPick);
      } finally {
        dispose();
      }
    });
  }

  it("puts the date first, active, with the commands and then the hits after it", async () => {
    await withJump(async (s) => {
      s.show();
      s.setQuery("dec 3");
      expect(s.jump()).toBe("2026-12-03");
      expect(s.jumpActive()).toBe(true);
      expect(s.activeCommand()).toBeNull();
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      expect(s.active()).toBe(0); // the answer leaves it alone
      s.move(1);
      expect(s.jumpActive()).toBe(false);
      expect(s.activeCommand()?.id).toBe("one");
      s.move(1);
      s.move(1);
      expect(s.activeHit()).toMatchObject({ item_id: "a" });
      s.move(1);
      s.move(1);
      expect(s.active()).toBe(4);
    });
  });

  it("goes to the date on Enter, closing the palette, also before the search answered", async () => {
    await withJump(async (s, go, run, onPick) => {
      s.show();
      s.setQuery("dec 3");
      s.pick();
      expect(go).toHaveBeenCalledWith("2026-12-03");
      expect(s.open()).toBe(false);
      expect(run).not.toHaveBeenCalled();
      expect(onPick).not.toHaveBeenCalled();
    });
  });

  it("picks the entry at an index with the date shifting the others by one", async () => {
    await withJump(async (s, go, run, onPick) => {
      s.show();
      s.setQuery("dec 3");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      s.pick(1);
      expect(run).toHaveBeenCalledWith(expect.objectContaining({ id: "one" }));
      s.pick(3);
      expect(onPick).toHaveBeenCalledWith(expect.objectContaining({ item_id: "a" }));
      expect(go).not.toHaveBeenCalled();
    });
  });

  it("has no date entry for text that is not a date, and the first command is active", async () => {
    await withJump(async (s) => {
      s.show();
      s.setQuery("dec 3 dentist");
      expect(s.jump()).toBeNull();
      expect(s.jumpActive()).toBe(false);
      expect(s.activeCommand()?.id).toBe("one");
    });
  });

  it("starts a new query on its first entry, the date, even when a hit was active", async () => {
    await withJump(async (s) => {
      s.show();
      s.setQuery("dec");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      s.setActive(3);
      expect(s.activeHit()).toMatchObject({ item_id: "b" });
      s.setQuery("dec 3");
      expect(s.active()).toBe(0); // a new query starts on its first entry
    });
  });
});

describe("createSearch with a copy to offer", () => {
  /** Two commands and two hits for every query, a day view of Wed 14 Oct 2026 and a copy source. */
  async function withCopy(body: (s: ReturnType<typeof createSearch>, run: ReturnType<typeof vi.fn>, go: ReturnType<typeof vi.fn>, commandRun: ReturnType<typeof vi.fn>) => Promise<void>) {
    const run = vi.fn();
    const go = vi.fn();
    const commandRun = vi.fn();
    const search = async () => page([itemHit("a"), itemHit("b")]);
    await createRoot(async (dispose) => {
      try {
        const source = { list: () => [command("one"), command("two")], run: commandRun };
        const copy = { today: () => "2026-10-14", mode: () => "day" as const, selected: () => "2026-10-14", run };
        const s = createSearch(createFakeApi({ overrides: { search } }), vi.fn(), source, { today: () => "2026-10-14", go }, copy);
        await body(s, run, go, commandRun);
      } finally {
        dispose();
      }
    });
  }

  it("puts the copy first and active, the commands and hits after it", async () => {
    await withCopy(async (s) => {
      s.show();
      s.setQuery("copy to fri");
      expect(s.copy()).toMatchObject({ from: "2026-10-14", to: "2026-10-16", days: 1 });
      expect(s.jump()).toBeNull();
      expect(s.copyActive()).toBe(true);
      expect(s.jumpActive()).toBe(false);
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      expect(s.active()).toBe(0);
      s.move(1);
      expect(s.copyActive()).toBe(false);
      expect(s.activeCommand()?.id).toBe("one");
      s.move(1);
      s.move(1);
      expect(s.activeHit()).toMatchObject({ item_id: "a" });
    });
  });

  it("makes the copy on Enter, closing the palette first, and not before the search answered", async () => {
    await withCopy(async (s, run, go) => {
      s.show();
      s.setQuery("copy week to next fri");
      s.pick();
      expect(run).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ from: "2026-10-12", to: "2026-10-19", days: 7 }));
      expect(s.open()).toBe(false);
      expect(go).not.toHaveBeenCalled();
    });
  });

  it("picks the entries after it shifted by one", async () => {
    await withCopy(async (s, run, _go, commandRun) => {
      s.show();
      s.setQuery("copy to fri");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      s.pick(1);
      expect(commandRun).toHaveBeenCalledWith(expect.objectContaining({ id: "one" }));
      expect(run).not.toHaveBeenCalled();
    });
  });

  it("has no copy for the same day, and the first command is active", async () => {
    await withCopy(async (s) => {
      s.show();
      s.setQuery("copy to wed");
      expect(s.copy()).toBeNull();
      expect(s.activeCommand()?.id).toBe("one");
    });
  });

  it("offers no copy without a copy source", async () => {
    await withSearch({}, async (s) => {
      s.show();
      s.setQuery("copy to fri");
      expect(s.copy()).toBeNull();
    });
  });
});

describe("refresh (a change from outside, D106)", () => {
  it("asks the answered query again while the palette is open, and shows the new hits", async () => {
    let answers = page([itemHit("Gym")]);
    const search = vi.fn(async () => answers);
    await withSearch({ search }, async (s) => {
      s.show();
      s.setQuery("gym");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      expect(s.hits()).toHaveLength(1);
      answers = page([itemHit("Gym"), itemHit("Gym again")]);
      s.refresh();
      await vi.advanceTimersByTimeAsync(0);
      expect(search).toHaveBeenCalledTimes(2);
      expect(search).toHaveBeenLastCalledWith("gym");
      expect(s.hits()).toHaveLength(2);
    });
  });

  it("asks nothing while the palette is closed", async () => {
    const search = vi.fn(async () => page([itemHit("Gym")]));
    await withSearch({ search }, async (s) => {
      s.show();
      s.setQuery("gym");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      s.hide();
      s.refresh();
      await vi.advanceTimersByTimeAsync(0);
      expect(search).toHaveBeenCalledTimes(1);
    });
  });

  it("asks nothing when the palette is open but nothing was answered", async () => {
    const search = vi.fn(async () => page([itemHit("Gym")]));
    await withSearch({ search }, async (s) => {
      s.show();
      s.refresh();
      await vi.advanceTimersByTimeAsync(0);
      expect(search).not.toHaveBeenCalled();
    });
  });

  it("does not let an older answer replace the refreshed one", async () => {
    const first = deferred<SearchPage>();
    const second = deferred<SearchPage>();
    const search = vi.fn().mockReturnValueOnce(Promise.resolve(page([itemHit("Gym")]))).mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise);
    await withSearch({ search }, async (s) => {
      s.show();
      s.setQuery("gym");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      s.refresh();
      s.refresh();
      second.resolve(page([itemHit("new")]));
      await vi.advanceTimersByTimeAsync(0);
      first.resolve(page([itemHit("stale")]));
      await vi.advanceTimersByTimeAsync(0);
      expect(s.hits().map((h) => (h.type === "item" ? h.title : ""))).toEqual(["new"]);
    });
  });
});

describe("createSearch with proposals and places (D114, D115)", () => {
  const proposal = (key: string, title: string, date = "2026-10-17"): Proposal => ({
    plugin: "running",
    key,
    context_id: `proposal:running:${key}`,
    type_id: "running/run",
    title,
    date,
    planned: { start: 540, end: 600 },
    plan: [],
    reason: "because",
    mode: "ghost",
    stale: false,
  });

  /** One command ("one"), two hits and the proposals `list`, on Wed 14 Oct 2026. */
  async function withTail(
    list: Proposal[],
    body: (s: ReturnType<typeof createSearch>, spies: { open: ReturnType<typeof vi.fn>; go: ReturnType<typeof vi.fn>; say: ReturnType<typeof vi.fn>; onPick: ReturnType<typeof vi.fn> }) => Promise<void>,
    found: SearchHit[] = [itemHit("long walk"), itemHit("long jump")],
    withCommand = true,
  ) {
    const spies = { open: vi.fn(), go: vi.fn(), say: vi.fn(), onPick: vi.fn() };
    await createRoot(async (dispose) => {
      try {
        const source = { list: (q: string) => (withCommand && q.trim().length > 1 ? [command("long")] : []), run: vi.fn() };
        const s = createSearch(createFakeApi({ overrides: { search: async () => page(found) } }), spies.onPick, source, undefined, undefined, {
          proposals: { list: () => list, open: spies.open },
          places: { today: () => "2026-10-14", singleKeys: () => true, go: spies.go, say: spies.say },
        });
        await body(s, spies);
      } finally {
        dispose();
      }
    });
  }

  it("matches the proposals at once, without waiting for the answer, and lists them after the hits", async () => {
    await withTail([proposal("long", "Long run · 14 km"), proposal("easy", "Easy run")], async (s) => {
      s.show();
      s.setQuery("long");
      expect(s.proposals().map((m) => m.proposal.key)).toEqual(["long"]);
      expect(s.message()).toBeNull();
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      // command (0), hits (1, 2), proposal (3)
      expect(s.proposalsAt()).toBe(3);
      s.setActive(3);
      expect(s.activeProposal()?.proposal.key).toBe("long");
      expect(s.activeHit()).toBeNull();
      expect(s.activeCommand()).toBeNull();
      s.setActive(2);
      expect(s.activeProposal()).toBeNull();
      expect(s.activeHit()).toMatchObject({ item_id: "long jump" });
    });
  });

  it("is not told 'Nothing matches' while only a proposal matches", async () => {
    await withTail([proposal("long", "Long run")], async (s) => {
      s.show();
      s.setQuery("long run");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      expect(s.message()).toBeNull();
    }, []);
  });

  it("opens the proposal at its index, closing the palette first, and not through onPick", async () => {
    await withTail([proposal("long", "Long run")], async (s, { open, onPick }) => {
      s.show();
      s.setQuery("long");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      s.pick(s.proposalsAt());
      expect(s.open()).toBe(false);
      expect(open).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ key: "long" }));
      expect(onPick).not.toHaveBeenCalled();
    });
  });

  it("on Enter before the answer, without arrowing, opens the first entry after the commands: a hit if the answer has one, else the proposal", async () => {
    await withTail([proposal("long", "Long run")], async (s, { open, onPick }) => {
      s.show();
      s.setQuery("long");
      s.pick(); // the active entry is the default first one and no command is before it: Enter waits
      expect(onPick).not.toHaveBeenCalled();
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      expect(onPick).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ item_id: "long walk" }));
      expect(open).not.toHaveBeenCalled();
    }, undefined, false);
    await withTail([proposal("long", "Long run")], async (s, { open, onPick }) => {
      s.show();
      s.setQuery("long");
      s.pick(); // the answer is not there yet, and it will have no hit
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      expect(open).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ key: "long" }));
      expect(onPick).not.toHaveBeenCalled();
    }, [], false);
  });

  it("on Enter before the answer, after arrowing onto a row, opens that row at once, not the first hit (D114 amended)", async () => {
    await withTail([proposal("long", "Long run")], async (s, { open, onPick }) => {
      s.show();
      s.setQuery("long");
      s.setActive(s.proposalsAt()); // the proposal, before any hit is in: the command is 0
      expect(s.activeProposal()?.proposal.key).toBe("long");
      s.pick();
      expect(s.open()).toBe(false);
      expect(open).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ key: "long" }));
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS); // the answer comes, and picks nothing more
      expect(onPick).not.toHaveBeenCalled();
      expect(open).toHaveBeenCalledOnce();
    });
    await withTail([], async (s, { go, onPick }) => {
      s.show();
      s.setQuery("week");
      s.setActive(s.placesAt()); // a place
      s.pick();
      expect(go).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ label: "Week view" }));
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      expect(onPick).not.toHaveBeenCalled();
    }, []);
    await withTail([proposal("long", "Long run")], async (s, { onPick }) => {
      s.show();
      s.setQuery("long");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS); // hits "long walk" and "long jump" are in
      s.setQuery("long j"); // typed on: those hits are on screen but for older text
      s.setActive(2); // arrowed onto the second of them
      s.pick();
      expect(onPick).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ item_id: "long jump" }));
    });
  });

  it("lists the places after the proposals, active only when moved to, and goes to one on pick", async () => {
    await withTail([proposal("plug", "Plugin review")], async (s, { go, say }) => {
      s.show();
      s.setQuery("plug");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      expect(s.places().map((p) => p.label)).toEqual(["Plugins settings"]);
      expect(s.placesAt()).toBe(s.proposalsAt() + 1);
      expect(s.activePlace()).toBeNull();
      s.setActive(s.placesAt());
      expect(s.activePlace()?.label).toBe("Plugins settings");
      s.pick();
      expect(s.open()).toBe(false);
      expect(go).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ label: "Plugins settings" }));
      expect(say).not.toHaveBeenCalled(); // Settings takes focus itself
    });
  });

  it("says where a view or Today went", async () => {
    await withTail([], async (s, { go, say }) => {
      s.show();
      s.setQuery("week");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      s.pick(s.placesAt());
      expect(go).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ label: "Week view" }));
      expect(say).toHaveBeenCalledExactlyOnceWith("Week view");
    }, []);
  });

  it("has no proposals or places for an empty query", async () => {
    await withTail([proposal("long", "Long run")], async (s) => {
      s.show();
      expect(s.proposals()).toEqual([]);
      expect(s.places()).toEqual([]);
    });
  });

  it("keeps the date first: 'fri' is a date and finds no place", async () => {
    const go = vi.fn();
    await createRoot(async (dispose) => {
      try {
        const s = createSearch(createFakeApi({ overrides: { search: async () => page([]) } }), vi.fn(), undefined, { today: () => "2026-10-14", go }, undefined, {
          proposals: { list: () => [proposal("fri", "Friday long run")], open: vi.fn() },
          places: { today: () => "2026-10-14", singleKeys: () => true, go: vi.fn() },
        });
        s.show();
        s.setQuery("fri");
        expect(s.jump()).toBe("2026-10-16");
        expect(s.jumpActive()).toBe(true);
        expect(s.places()).toEqual([]);
        s.setQuery("friday");
        expect(s.proposalsAt()).toBe(1); // after the date, which is entry 0
      } finally {
        dispose();
      }
    });
  });
});

describe("createSearch keeps the active proposal or place (D114, D115)", () => {
  const proposal = (key: string, title: string, date: string): Proposal => ({
    plugin: "running",
    key,
    context_id: `proposal:running:${key}`,
    type_id: "running/run",
    title,
    date,
    planned: { start: 540, end: 600 },
    plan: [],
    reason: "because",
    mode: "ghost",
    stale: false,
  });
  const REVIEW = proposal("review", "Review run", "2026-10-17");
  const VIEWMAP = proposal("map", "View map", "2026-10-18");

  /** A search over a proposal list that `setList` changes, with one command for "long" and the hits `found`. */
  async function withList(
    initial: Proposal[],
    found: SearchHit[],
    body: (s: ReturnType<typeof createSearch>, setList: (next: Proposal[]) => void) => Promise<void>,
  ) {
    await createRoot(async (dispose) => {
      try {
        const [list, setList] = createSignal(initial);
        const source = { list: (q: string) => (q.includes("long") ? [command("long")] : []), run: vi.fn() };
        const s = createSearch(createFakeApi({ overrides: { search: async () => page(found) } }), vi.fn(), source, undefined, undefined, {
          proposals: { list, open: vi.fn() },
          places: { today: () => "2026-10-14", singleKeys: () => true, go: vi.fn() },
        });
        await body(s, setList);
      } finally {
        dispose();
      }
    });
  }

  /** The active entry names a row that exists. */
  const rowExists = (s: ReturnType<typeof createSearch>) => s.active() < s.placesAt() + s.places().length;

  it("keeps an arrowed-to proposal active when the answer arrives with hits", async () => {
    await withList([proposal("long", "Long run", "2026-10-17")], [itemHit("long walk"), itemHit("long jump")], async (s) => {
      s.show();
      s.setQuery("long");
      s.setActive(1); // before the answer: the command (0), then the proposal
      expect(s.activeProposal()?.proposal.key).toBe("long");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      expect(s.hits()).toHaveLength(2);
      expect(s.activeProposal()?.proposal.key).toBe("long");
      expect(s.active()).toBe(3);
    });
  });

  it("does not carry the default first entry, a place, past the hits that arrive", async () => {
    await withList([], [itemHit("plugins talk")], async (s) => {
      s.show();
      s.setQuery("plug");
      expect(s.activePlace()?.label).toBe("Plugins settings"); // nothing else yet
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      expect(s.activeHit()).not.toBeNull();
    });
  });

  it("keeps an arrowed-to place active when the answer arrives with hits", async () => {
    await withList([], [itemHit("view of the sea")], async (s) => {
      s.show();
      s.setQuery("week");
      s.setActive(s.placesAt() + 0);
      expect(s.activePlace()?.label).toBe("Week view");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      expect(s.hits()).toHaveLength(1);
      expect(s.activePlace()?.label).toBe("Week view");
    });
  });

  it("keeps the active place on it when a plugin refresh removes a proposal before it", async () => {
    await withList([REVIEW, VIEWMAP], [], async (s, setList) => {
      s.show();
      s.setQuery("view");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      expect(s.proposals()).toHaveLength(2);
      s.setActive(s.placesAt() + 1);
      expect(s.activePlace()?.label).toBe("Week view");
      setList([VIEWMAP]);
      expect(s.proposals()).toHaveLength(1);
      expect(s.activePlace()?.label).toBe("Week view");
      expect(rowExists(s)).toBe(true);
    });
  });

  it("keeps the active proposal on it when a plugin refresh adds or removes another one before it", async () => {
    const FIRST = proposal("first", "Review first", "2026-10-16");
    await withList([REVIEW, VIEWMAP], [], async (s, setList) => {
      s.show();
      s.setQuery("review");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      expect(s.proposals().map((m) => m.proposal.key)).toEqual(["review"]);
      s.setActive(0);
      expect(s.activeProposal()?.proposal.key).toBe("review");
      setList([REVIEW, FIRST]); // FIRST is earlier, so it is listed before
      expect(s.proposals().map((m) => m.proposal.key)).toEqual(["first", "review"]);
      expect(s.activeProposal()?.proposal.key).toBe("review");
      setList([REVIEW]);
      expect(s.activeProposal()?.proposal.key).toBe("review");
      expect(rowExists(s)).toBe(true);
    });
  });

  it("clamps the active entry when the active proposal is removed", async () => {
    const OTHER = proposal("other", "Review plan", "2026-10-19");
    await withList([REVIEW, OTHER], [], async (s, setList) => {
      s.show();
      s.setQuery("review");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      s.setActive(s.proposalsAt() + 1);
      expect(s.activeProposal()?.proposal.key).toBe("other");
      setList([REVIEW]); // the active one is gone: the entry is clamped to the last
      expect(s.activeProposal()?.proposal.key).toBe("review");
      expect(rowExists(s)).toBe(true);
      setList([]);
      expect(s.proposals()).toEqual([]);
      expect(s.active()).toBeLessThanOrEqual(Math.max(0, s.placesAt() + s.places().length - 1));
    });
  });

  it("leaves an active hit where it was when a proposal appears after it", async () => {
    await withList([], [itemHit("review notes")], async (s, setList) => {
      s.show();
      s.setQuery("review");
      await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS);
      expect(s.activeHit()).not.toBeNull();
      setList([REVIEW]);
      expect(s.activeHit()).not.toBeNull();
      expect(s.activeProposal()).toBeNull();
    });
  });
});
