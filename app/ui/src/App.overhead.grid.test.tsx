import { screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";
import type { Api, ItemOccupancy } from "./lib/api";
import { emptyPluginsUpdate } from "./test/fakeApi";
import { makeOccurrence } from "./test/fixtures";
import { createLoggedApi } from "./test/loggedApi";
import { pushedEvents } from "./test/pluginEvents";
import { renderApp } from "./test/renderApp";

const ID = "12016877-caab-4f53-9c82-309750231eec";
const clock = () => new Date(2026, 9, 21, 10, 0, 0);

/** The entry the backend answers for the report's Therapy event (read from its `plugin_state`). */
const therapy: ItemOccupancy = {
  actual: null,
  attachments: [
    { extension: "core-overhead/steps", label: "Drive", plugin: "core-overhead", span: { start: 790, end: 810 }, stale: false },
    { extension: "core-overhead/steps", label: "Drive", plugin: "core-overhead", span: { start: 855, end: 875 }, stale: false },
  ],
  context_id: ID,
  date: "2026-10-23",
  item_id: ID,
  occupied: { start: 790, end: 875 },
  occurrence_date: null,
  planned: { start: 810, end: 855 },
  proposal: null,
};

describe("overhead on the week grid when the plugins answer after start-up", () => {
  it("draws the hatches of an event that was on the grid first, when the update that gives it overhead arrives", async () => {
    const window = { from: "2026-10-19", to: "2026-10-26" };
    const bare: ItemOccupancy = { ...therapy, attachments: [], occupied: therapy.planned };
    const { events: pluginEvents, emit } = pushedEvents();
    const logged = createLoggedApi({
      items: [],
      occurrences: [makeOccurrence(ID, "2026-10-23", [810, 855], { title: "Therapy" })],
      overrides: {
        pluginState: async () => emptyPluginsUpdate({ revision: 1, occupancy: { ...window, items: [bare] } }),
      } as Partial<Api>,
    });
    renderApp({ api: logged.api, clock, pluginEvents });
    await screen.findByText("Therapy");
    expect(screen.queryAllByTestId("overhead")).toHaveLength(0);
    emit(emptyPluginsUpdate({ revision: 2, occupancy: { ...window, items: [therapy] } }));
    expect(await screen.findAllByTestId("overhead")).toHaveLength(2);
  });
});
