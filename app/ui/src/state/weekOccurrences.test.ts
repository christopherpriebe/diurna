import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";
import type { Occurrence } from "../lib/api";
import { tick } from "../test/async";
import { createFakeApi } from "../test/fakeApi";
import { makeOccurrence } from "../test/fixtures";
import { createWeekOccurrences } from "./weekOccurrences";

const MON = makeOccurrence("mon", "2026-10-12", [540, 600]);
const NEXT = makeOccurrence("next", "2026-10-20", [540, 600]);

interface Range {
  from: string;
  to: string;
}

/**
 * A view and its loaded data, driven by hand: `show` moves the selection and
 * range, `load` says what the range data now holds (its range and list).
 */
function setup(range: Range, selected = "2026-10-14") {
  const api = createFakeApi({ occurrences: [MON, NEXT] });
  const [sel, setSel] = createSignal(selected);
  const [rng, setRng] = createSignal(range);
  const [list, setList] = createSignal<Occurrence[]>([MON]);
  const [loaded, setLoaded] = createSignal<Range | null>(range);
  const [reloads, setReloads] = createSignal(0);
  const week = createWeekOccurrences(
    api,
    { selected: sel, range: rng },
    { occurrences: list, loadedRange: loaded, reloads },
  );
  return {
    api,
    week,
    show: (date: string, next: Range) => {
      setSel(date);
      setRng(next);
    },
    load: (next: Range, items: Occurrence[]) => {
      setList(items);
      setLoaded(next);
    },
    reload: () => setReloads((n) => n + 1),
  };
}

const WEEK: Range = { from: "2026-10-12", to: "2026-10-19" };
const DAY: Range = { from: "2026-10-14", to: "2026-10-15" };

describe("createWeekOccurrences", () => {
  it("uses the loaded data when it covers the week", async () => {
    await createRoot(async (dispose) => {
      const { api, week } = setup(WEEK);
      await tick();
      expect(week().week).toBe("2026-10-12");
      expect(week().occurrences.map((o) => o.item_id)).toEqual(["mon"]);
      expect(api.occurrenceCalls).toEqual([]);
      dispose();
    });
  });

  it("reads the week itself when the view shows a single day, and again only on a reload", async () => {
    await createRoot(async (dispose) => {
      const { api, week, show, load, reload } = setup(DAY);
      load(DAY, []);
      await tick();
      expect(api.occurrenceCalls).toEqual([{ from: "2026-10-12", to: "2026-10-18" }]);
      expect(week().occurrences.map((o) => o.item_id)).toEqual(["mon"]);

      // Stepping to another day of the same week neither re-reads the week nor loses it.
      const next = { from: "2026-10-15", to: "2026-10-16" };
      show("2026-10-15", next);
      load(next, []);
      await tick();
      expect(api.occurrenceCalls).toHaveLength(1);

      reload();
      await tick();
      expect(api.occurrenceCalls).toHaveLength(2);
      dispose();
    });
  });

  it("keeps the last week until the new one is there", async () => {
    await createRoot(async (dispose) => {
      const { week, show, load } = setup(WEEK);
      show("2026-10-21", { from: "2026-10-19", to: "2026-10-26" });
      // The view moved on, but the data still holds the old range: nothing new to show yet.
      expect(week().week).toBe("2026-10-12");
      expect(week().occurrences.map((o) => o.item_id)).toEqual(["mon"]);
      load({ from: "2026-10-19", to: "2026-10-26" }, [NEXT]);
      expect(week().week).toBe("2026-10-19");
      expect(week().occurrences.map((o) => o.item_id)).toEqual(["next"]);
      dispose();
    });
  });

  it("keeps the last week while another one is read in the day view", async () => {
    await createRoot(async (dispose) => {
      const { week, show, load } = setup(WEEK);
      const day = { from: "2026-10-21", to: "2026-10-22" };
      show("2026-10-21", day);
      load(day, []);
      expect(week().week).toBe("2026-10-12");
      await tick();
      expect(week().week).toBe("2026-10-19");
      expect(week().occurrences.map((o) => o.item_id)).toEqual(["next"]);
      dispose();
    });
  });

  it("does not show a day-view read of the week after the data has taken over and moved on", async () => {
    await createRoot(async (dispose) => {
      const { week, show, load } = setup(DAY);
      load(DAY, []);
      await tick();
      expect(week().occurrences.map((o) => o.item_id)).toEqual(["mon"]); // the separate read

      // The week view loads the week, and it holds nothing now.
      show("2026-10-14", WEEK);
      load(WEEK, []);
      expect(week().occurrences).toEqual([]);

      // Back to the day view: the earlier separate read is out of date and must not come back.
      show("2026-10-14", DAY);
      load(DAY, []);
      expect(week().occurrences).toEqual([]);
      dispose();
    });
  });
});
