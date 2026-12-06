import { createRoot } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import { type Api, ApiError, type Item, type Occurrence } from "../lib/api";
import { deferred, tick } from "../test/async";
import { createFakeApi } from "../test/fakeApi";
import { edited, makeItem } from "../test/fixtures";
import { createDetail } from "./detail";

/** A detail panel on `api` whose calendar and range are stubs. */
const newDetail = (api: Api) => createDetail(api, { select: vi.fn() }, { reload: vi.fn() });

describe("createDetail", () => {
  it("selects the id the api returned, shows the error and reports success when the item read afterwards fails", async () => {
    const series = makeItem("gym", { recur: "weekly", date: "2026-10-06" });
    const api = createFakeApi({
      overrides: {
        getItem: async (id) => {
          if (id === "gym-copy") throw new ApiError("internal", "read failed");
          return id === "gym" ? series : null;
        },
        editOccurrence: async () => edited("gym-copy"),
      },
    });
    const reload = vi.fn();
    await createRoot(async (dispose) => {
      const detail = createDetail(api, { select: vi.fn() }, { reload });
      detail.open("gym", "2026-10-13");
      await tick();
      expect(detail.item()?.id).toBe("gym");
      const ok = await detail.setStart(600);
      expect(ok).toBe(true); // the change was applied
      expect(detail.selection()).toEqual({ itemId: "gym-copy", date: "2026-10-13" });
      expect(detail.error()).toBe("read failed");
      expect(detail.item()).toBeNull();
      expect(reload).toHaveBeenCalled();
      dispose();
    });
  });

  it("follows a duplicate to its day and resets the scope even when the copy cannot be read", async () => {
    const series = makeItem("gym", { recur: "weekly", date: "2026-10-06" });
    const api = createFakeApi({
      overrides: {
        getItem: async (id) => {
          if (id === "copy") throw new ApiError("internal", "read failed");
          return id === "gym" ? series : null;
        },
        duplicate: async () => "copy",
      },
    });
    const select = vi.fn();
    await createRoot(async (dispose) => {
      const detail = createDetail(api, { select }, { reload: vi.fn() });
      detail.open("gym", "2026-10-13");
      await tick();
      detail.setScope("all");
      expect(await detail.duplicate("2026-10-20")).toBe(true);
      expect(detail.selection()).toEqual({ itemId: "copy", date: "2026-10-20" });
      expect(detail.error()).toBe("read failed");
      expect(select).toHaveBeenCalledWith("2026-10-20");
      expect(detail.scope()).toBe("this");
      dispose();
    });
  });

  describe("actual and notes", () => {
    const one = makeItem("a", { title: "A" });
    const two = makeItem("b", { title: "B" });
    const items = [one, two];
    const seed = (overrides: Partial<Api>) => createFakeApi({ items, overrides });

    it("reads the actual and, for a series, the day note too", async () => {
      const series = makeItem("gym", { recur: "weekly", date: "2026-10-06" });
      const getNote = vi.fn(async (_id: string, date: string | null) => (date ? "day" : "series"));
      const api = createFakeApi({
        items: [series, one],
        overrides: { getActual: async () => ({ start: 540, end: 600 }), getNote },
      });
      await createRoot(async (dispose) => {
        const detail = newDetail(api);
        detail.open("gym", "2026-10-13");
        await tick();
        expect(detail.logged()).toEqual({ actual: { start: 540, end: 600 }, note: "series", dayNote: "day", fields: [], seriesFields: [], fieldsError: null });
        detail.open("a", "2026-10-13");
        expect(detail.logged()).toBeNull(); // not the other item's
        await tick();
        expect(detail.logged()).toEqual({ actual: { start: 540, end: 600 }, note: "series", dayNote: "", fields: [], seriesFields: [], fieldsError: null });
        expect(getNote).not.toHaveBeenCalledWith("a", "2026-10-13"); // a one-off has no day note
        dispose();
      });
    });

    it("drops the logged data of the previous day when the same item is opened on another day", async () => {
      const series = makeItem("gym", { recur: "weekly", date: "2026-10-06" });
      const api = createFakeApi({
        items: [series],
        overrides: { getActual: async (_id, date) => (date === "2026-10-13" ? { start: 1, end: 2 } : null) },
      });
      await createRoot(async (dispose) => {
        const detail = newDetail(api);
        detail.open("gym", "2026-10-13");
        await tick();
        expect(detail.logged()?.actual).toEqual({ start: 1, end: 2 });
        detail.open("gym", "2026-10-20");
        expect(detail.logged()).toBeNull();
        await tick();
        expect(detail.logged()?.actual).toBeNull();
        dispose();
      });
    });

    it("does not show the logged data that arrives after the panel moved on", async () => {
      const slow = deferred<{ start: number; end: number } | null>();
      const api = seed({
        getActual: (id) => (id === "a" ? slow.promise : Promise.resolve({ start: 7, end: 8 })),
      });
      await createRoot(async (dispose) => {
        const detail = newDetail(api);
        detail.open("a", "2026-10-13");
        await tick();
        detail.open("b", "2026-10-13");
        await tick();
        expect(detail.logged()?.actual).toEqual({ start: 7, end: 8 });
        slow.resolve({ start: 1, end: 2 });
        await tick();
        expect(detail.logged()?.actual).toEqual({ start: 7, end: 8 });
        dispose();
      });
    });

    it("queues the actions in order and sends the typed actual snapped and wrapped", async () => {
      const log: string[] = [];
      const first = deferred<void>();
      const api = seed({
        setActual: async (...args) => {
          log.push(`set ${args.slice(2).join(",")}`);
          await first.promise;
        },
        clearActual: async () => {
          log.push("clear");
          return true;
        },
        startTimer: async () => {
          log.push("start");
          return null;
        },
      });
      await createRoot(async (dispose) => {
        const detail = newDetail(api);
        detail.open("a", "2026-10-13"); // planned 9:00
        await tick();
        const a = detail.setActual(550, 60); // 9:10 to 1:00: the end wraps to the next day
        const b = detail.clearActual();
        const c = detail.startTimer();
        await tick();
        expect(log).toEqual(["set 550,1500"]);
        first.resolve();
        expect(await Promise.all([a, b, c])).toEqual([true, true, true]);
        expect(log).toEqual(["set 550,1500", "clear", "start"]);
        dispose();
      });
    });

    it("still saves a note that was waiting when the panel moved to another item, against the item it was written for", async () => {
      const hold = deferred<void>();
      const notes: string[] = [];
      const reload = vi.fn();
      const api = seed({
        setNote: async (id, _date, body) => {
          notes.push(`${id}:${body}`);
          await hold.promise;
        },
      });
      await createRoot(async (dispose) => {
        const detail = createDetail(api, { select: vi.fn() }, { reload });
        detail.open("a", "2026-10-13");
        await tick();
        const running = detail.setNote("item", "first");
        const waiting = detail.setNote("item", "second");
        await tick();
        detail.open("b", "2026-10-13");
        reload.mockClear();
        hold.resolve();
        expect(await running).toBe(true);
        expect(await waiting).toBe(true);
        expect(notes).toEqual(["a:first", "a:second"]);
        expect(reload).toHaveBeenCalled(); // the range shows the change
        await tick();
        // The panel stays where the user went.
        expect(detail.selection()).toEqual({ itemId: "b", date: "2026-10-13" });
        expect(detail.item()?.id).toBe("b");
        expect(detail.error()).toBeNull();
        dispose();
      });
    });

    it("a note chained behind an edit that re-selects the item lands on the new item", async () => {
      const copy = makeItem("copy", { title: "Copy" });
      const hold = deferred<void>();
      const written: string[] = [];
      const api = createFakeApi({
        items: [one, copy],
        overrides: {
          editOccurrence: async () => {
            await hold.promise;
            return edited("copy");
          },
          setNote: async (id, _date, body) => void written.push(`${id}:${body}`),
        },
      });
      await createRoot(async (dispose) => {
        const detail = newDetail(api);
        detail.open("a", "2026-10-13");
        await tick();
        const edit = detail.rename("New");
        const note = detail.setNote("item", "mine");
        hold.resolve();
        await Promise.all([edit, note]);
        expect(written).toEqual(["copy:mine"]);
        dispose();
      });
    });

    describe("notes behind a This-day edit of a series", () => {
      // Renaming one day of a series detaches a one-off copy that took over the day's note.
      const series = makeItem("gym", { recur: "weekly", date: "2026-10-06" });
      const copy = makeItem("copy", { title: "Renamed" });

      /** Rename gym@13 (held), queue a day note then a series note behind it, optionally move on, release. */
      const run = async (moveTo: string | null) => {
        const hold = deferred<void>();
        const written: string[] = [];
        const api = createFakeApi({
          items: [series, copy, one, two],
          overrides: {
            editOccurrence: async () => {
              await hold.promise;
              return edited("copy");
            },
            setNote: async (id, date, body) => void written.push(`${id}@${date}:${body}`),
          },
        });
        const result = { written, selection: null as unknown, ok: [] as boolean[] };
        await createRoot(async (dispose) => {
          const detail = newDetail(api);
          detail.open("gym", "2026-10-13");
          await tick();
          const edit = detail.rename("Renamed");
          const day = detail.setNote("day", "for the day");
          const item = detail.setNote("item", "for the item");
          await tick(); // the rename is now in flight at the api
          if (moveTo) detail.open(moveTo, "2026-10-13");
          hold.resolve();
          result.ok = await Promise.all([edit, day, item]);
          await tick();
          result.selection = detail.selection();
          dispose();
        });
        return result;
      };

      it("writes them to the copy, the day note as its item note, while the panel follows", async () => {
        const result = await run(null);
        expect(result.ok).toEqual([true, true, true]);
        expect(result.written).toEqual(["copy@null:for the day", "copy@null:for the item"]);
        expect(result.selection).toEqual({ itemId: "copy", date: "2026-10-13" });
      });

      it("writes them to the copy just the same when the user moved to another item meanwhile", async () => {
        const result = await run("a");
        expect(result.ok).toEqual([true, true, true]);
        expect(result.written).toEqual(["copy@null:for the day", "copy@null:for the item"]);
        expect(result.selection).toEqual({ itemId: "a", date: "2026-10-13" });
      });
    });

    it("shows the error of a note that failed after the panel moved on", async () => {
      const hold = deferred<void>();
      const api = seed({
        setNote: async () => {
          await hold.promise;
          throw new ApiError("internal", "disk full");
        },
      });
      await createRoot(async (dispose) => {
        const detail = newDetail(api);
        detail.open("a", "2026-10-13");
        await tick();
        const save = detail.setNote("item", "text");
        detail.open("b", "2026-10-13");
        hold.resolve();
        expect(await save).toBe(false);
        expect(detail.error()).toBe("disk full");
        dispose();
      });
    });

    it("blank notes clear instead of saving, and a day note is addressed by its date", async () => {
      const series = makeItem("gym", { recur: "weekly", date: "2026-10-06" });
      const setNote = vi.fn(async () => undefined);
      const clearNote = vi.fn(async () => true);
      const api = createFakeApi({ items: [series], overrides: { setNote, clearNote } });
      await createRoot(async (dispose) => {
        const detail = newDetail(api);
        detail.open("gym", "2026-10-13");
        await tick();
        await detail.setNote("day", "  \n ");
        await detail.setNote("item", "  keep spaces ");
        await detail.setNote("day", "Leg day");
        expect(clearNote).toHaveBeenCalledWith("gym", "2026-10-13");
        expect(setNote).toHaveBeenCalledWith("gym", null, "  keep spaces ");
        expect(setNote).toHaveBeenCalledWith("gym", "2026-10-13", "Leg day");
        dispose();
      });
    });

    it("shows the error of a refused action and reads the stored notes again", async () => {
      const getNote = vi.fn(async () => "stored");
      const api = seed({
        getNote,
        setNote: async () => {
          throw new ApiError("invalid", "refused");
        },
      });
      await createRoot(async (dispose) => {
        const detail = newDetail(api);
        detail.open("a", "2026-10-13");
        await tick();
        const reads = getNote.mock.calls.length;
        expect(await detail.setNote("item", "mine")).toBe(false);
        expect(detail.error()).toBe("refused");
        expect(getNote.mock.calls.length).toBeGreaterThan(reads);
        expect(detail.logged()?.note).toBe("stored");
        dispose();
      });
    });
  });
  describe("exclusive", () => {
    it("runs after the actions queued before it and holds back the ones queued meanwhile", async () => {
      const order: string[] = [];
      const gate = deferred<void>();
      const api = createFakeApi({
        items: [makeItem("a")],
        overrides: {
          editOccurrence: async (id, _date, _scope, edit) => {
            order.push(`rename ${edit.title}`);
            return edited(id);
          },
        },
      });
      await createRoot(async (dispose) => {
        const detail = newDetail(api);
        detail.open("a", "2026-10-13");
        await tick();
        const before = detail.rename("before");
        const exclusive = detail.exclusive(async () => {
          order.push("exclusive start");
          await gate.promise;
          order.push("exclusive end");
          return "result";
        });
        const after = detail.rename("after");
        await tick();
        expect(order).toEqual(["rename before", "exclusive start"]); // "after" waits for the gate
        gate.resolve();
        expect(await exclusive).toBe("result");
        await Promise.all([before, after]);
        expect(order).toEqual(["rename before", "exclusive start", "exclusive end", "rename after"]);
        dispose();
      });
    });

    it("lets the queue go on when the task fails", async () => {
      const api = createFakeApi({ items: [makeItem("a")], overrides: { editOccurrence: async (id) => edited(id) } });
      await createRoot(async (dispose) => {
        const detail = newDetail(api);
        detail.open("a", "2026-10-13");
        await tick();
        await expect(detail.exclusive(() => Promise.reject(new Error("boom")))).rejects.toThrow("boom");
        expect(await detail.rename("later")).toBe(true);
        dispose();
      });
    });
  });

  describe("refresh", () => {
    const a = makeItem("a", { title: "A" });
    const b = makeItem("b", { title: "B" });
    const weekly = makeItem("a", { title: "A", recur: "weekly", date: "2026-10-06" });

    it("leaves the new selection alone when the user opened another occurrence while the item was read", async () => {
      const hold = deferred<Item | null>();
      let held = false;
      const api = createFakeApi({
        items: [a, b],
        overrides: { getItem: async (id) => (held && id === "a" ? hold.promise : id === "a" ? a : b) },
      });
      await createRoot(async (dispose) => {
        const detail = newDetail(api);
        detail.open("a", "2026-10-13");
        await tick();
        held = true;
        const refreshing = detail.refresh();
        detail.open("b", "2026-10-13");
        await tick();
        hold.resolve(null); // the item "a" is gone, which would close the panel
        await refreshing;
        expect(detail.selection()).toEqual({ itemId: "b", date: "2026-10-13" });
        expect(detail.item()?.id).toBe("b");
        dispose();
      });
    });

    it("leaves the new selection alone when the occurrences were still being listed", async () => {
      const hold = deferred<Occurrence[]>();
      let held = false;
      const api = createFakeApi({
        items: [weekly, b],
        overrides: { occurrences: async () => (held ? hold.promise : []) },
      });
      await createRoot(async (dispose) => {
        const detail = newDetail(api);
        detail.open("a", "2026-10-13");
        await tick();
        held = true;
        const refreshing = detail.refresh();
        await tick();
        detail.open("b", "2026-10-13");
        await tick();
        hold.resolve([]); // no occurrence listed: the panel would move to the series' first day
        await refreshing;
        expect(detail.selection()).toEqual({ itemId: "b", date: "2026-10-13" });
        dispose();
      });
    });

    it("does not report a failed read after the user moved on", async () => {
      const hold = deferred<Item | null>();
      let held = false;
      const api = createFakeApi({
        items: [a, b],
        overrides: { getItem: async (id) => (held && id === "a" ? hold.promise : id === "a" ? a : b) },
      });
      await createRoot(async (dispose) => {
        const detail = newDetail(api);
        detail.open("a", "2026-10-13");
        await tick();
        held = true;
        const refreshing = detail.refresh();
        detail.open("b", "2026-10-13");
        await tick();
        hold.reject(new ApiError("internal", "read failed"));
        await refreshing;
        expect(detail.error()).toBeNull();
        dispose();
      });
    });
  });
});
