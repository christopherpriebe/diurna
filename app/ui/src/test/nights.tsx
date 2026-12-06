/**
 * Fixtures for the app-level tests of nights of sleep (D52): a sleep plugin
 * with a background-layer night type, stored nights, standing proposals, and an
 * app whose clock stands in the small hours of Tuesday 13 October 2026.
 */
import { screen } from "@solidjs/testing-library";
import { vi } from "vitest";
import type { Accepted, Api, Item, Occurrence, Plugin, Proposal } from "../lib/api";
import { createLoggedApi } from "./loggedApi";
import { emptyPluginsUpdate } from "./fakeApi";
import { makeItem, makeItemType, makeOccurrence, makePlugin } from "./fixtures";
import { renderApp } from "./renderApp";

/** The sleep plugin's night type. */
export const SLEEP = "core-sleep/night";

/** The sleep plugin, with its night type on the background layer. */
export const sleepPlugin: Plugin = makePlugin("core-sleep", "Sleep", {
  builtin: true,
  provides: {
    item_types: [makeItemType(SLEEP, { label: "Sleep", layer: "background", default_minutes: 480 })],
    extensions: [],
    collections: [], commands: [], settings: [],
  },
});

/** A stored night, one-off, planned from `start` for `minutes`, filed under `date`. */
export function storedNight(id: string, date: string, start = 1380, minutes = 480): { item: Item; occurrence: Occurrence } {
  return {
    item: makeItem(id, { type_id: SLEEP, title: "Sleep", date, start_min: start, dur_min: minutes }),
    occurrence: makeOccurrence(id, date, [start, start + minutes], { title: "Sleep", type_id: SLEEP }),
  };
}

/** The standing proposal of the night of `date`, planned like the plugin does: bedtime 23:00 for 8 hours. */
export function standingNight(date: string, start = 1380, minutes = 480): Proposal {
  return {
    plugin: "core-sleep",
    key: `sleep:${date}`,
    context_id: `proposal:core-sleep:sleep:${date}`,
    type_id: SLEEP,
    title: "Sleep",
    date,
    planned: { start, end: start + minutes },
    plan: [],
    reason: "Your usual bedtime",
    mode: "standing",
    stale: false,
  };
}

/** The instant `hour:minute` on Tuesday 13 October 2026 in epoch milliseconds. */
export const tuesday = (hour: number, minute = 0): number => new Date(2026, 9, 13, hour, minute).getTime();

/** Options for {@link renderNights}. */
export interface NightsOptions {
  /** Stored nights. */
  stored?: ReturnType<typeof storedNight>[];
  /** Standing proposals. */
  proposals?: Proposal[];
  /** The instant that is now; defaults to 02:00 on Tuesday 13 October. */
  now?: number;
  /** Replaced api commands. */
  overrides?: Partial<Api>;
}

/** Render the app at night: stored nights and standing proposals of the sleep plugin, a clock in the small hours. */
export function renderNights(options: NightsOptions = {}) {
  const stored = options.stored ?? [];
  const now = { ms: options.now ?? tuesday(2) };
  const acceptProposal = vi.fn(
    async (plugin: string, key: string, _actual: unknown): Promise<Accepted> => ({
      item_id: "accepted",
      diff: { added: [], updated: [], removed: [{ plugin, key }] },
      revision: 2,
      undo_step: null,
    }),
  );
  const logged = createLoggedApi({
    items: stored.map((s) => s.item),
    occurrences: stored.map((s) => s.occurrence),
    nowMs: () => now.ms,
    overrides: {
      pluginState: async () =>
        emptyPluginsUpdate({
          revision: 1,
          plugins: [sleepPlugin],
          proposals: { added: options.proposals ?? [], updated: [], removed: [] },
        }),
      acceptProposal: acceptProposal as unknown as Api["acceptProposal"],
      ...options.overrides,
    },
  });
  const rendered = renderApp({ api: logged.api, clock: () => new Date(now.ms) });
  return { ...rendered, ...logged, acceptProposal, now };
}

/** The band of the night drawn for an item or proposal id, once it is on screen. */
export const nightBand = (id: string): Promise<HTMLElement> =>
  screen.findAllByTestId("sleep-band").then((bands) => {
    const band = bands.find((b) => b.getAttribute("data-item-id") === id);
    if (!band) throw new Error(`no band for ${id}`);
    return band;
  });
