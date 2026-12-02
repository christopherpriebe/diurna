import { render, screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { App } from "./App";
import type { PluginsUpdate, Unlisten, Warning } from "./lib/api";
import type { PluginEvents } from "./state/plugins";
import { tick } from "./test/async";
import { createFakeApi, emptyPluginsUpdate } from "./test/fakeApi";
import { makeItem, makeItemType, makeOccurrence, makePlugin, wednesdayClock } from "./test/fixtures";

const SLEEP = "core-sleep/night";
const sleepPlugin = makePlugin("core-sleep", "Sleep", {
  provides: { item_types: [makeItemType(SLEEP, { layer: "background" })], extensions: [], collections: [], commands: [], settings: [] },
});

const concertItem = makeItem("concert", { title: "Concert", date: "2026-10-14", start_min: 1290, dur_min: 150 });
const concert = makeOccurrence("concert", "2026-10-14", [1290, 1440], { title: "Concert" });
const nightMon = makeOccurrence("n1", "2026-10-13", [1410, 1860], {
  type_id: SLEEP,
  title: "Sleep",
  actual: { start: 1430, end: 1845 },
});
const nightWed = makeOccurrence("n2", "2026-10-14", [1410, 1860], { type_id: SLEEP, title: "Sleep" });

const warning: Warning = {
  plugin: "core-sleep",
  field: null,
  severity: "conflict",
  message: "Cuts into planned sleep by 40m, overhead included.",
  stale: false,
  context_id: "concert",
  item_id: "concert",
  occurrence_date: null,
  proposal: null,
};

function setup(state: Partial<PluginsUpdate>) {
  let handler: ((u: PluginsUpdate) => void) | null = null;
  const events: PluginEvents = async (h) => {
    handler = h;
    return (() => {}) as Unlisten;
  };
  const pluginState = vi.fn(async () => emptyPluginsUpdate({ revision: 1, plugins: [sleepPlugin], ...state }));
  const api = createFakeApi({
    occurrences: [concert, nightMon, nightWed],
    items: [concertItem],
    overrides: { pluginState },
  });
  const view = render(() => <App api={api} clock={wednesdayClock} pluginEvents={events} />);
  return { ...view, api, emit: (u: PluginsUpdate) => handler?.(u) };
}

describe("plugin state in the app", () => {
  it("draws the sleep band and the conflict from the plugin list and the occurrences", async () => {
    setup({});
    await screen.findByRole("button", { name: /^Concert/ });
    await waitFor(() => expect(screen.getAllByTestId("sleep-band").length).toBeGreaterThan(0));
    expect(screen.getByRole("button", { name: /^Concert/ })).toHaveClass("wk-item--conflict");
  });

  it("shows the plugin's warning sentence in the detail panel, and follows later events", async () => {
    const { emit } = setup({ checked: ["core-sleep"], warnings: [warning] });
    await tick();
    await userEvent.click(await screen.findByRole("button", { name: /^Concert/ }));
    const panel = await screen.findByRole("complementary", { name: "Item details" });
    await waitFor(() => expect(within(panel).getByRole("list", { name: "Warnings" })).toHaveTextContent(warning.message));
    emit(emptyPluginsUpdate({ revision: 2, checked: ["core-sleep"], warnings: [] }));
    await waitFor(() => expect(within(panel).queryByRole("list", { name: "Warnings" })).toBeNull());
  });

  it("shows the sleep logged for the night in the month cells", async () => {
    setup({});
    await userEvent.click(await screen.findByRole("radio", { name: "Month" }));
    const cell = (await screen.findAllByRole("cell")).find((c) => c.getAttribute("data-date") === "2026-10-13");
    await waitFor(() => expect(within(cell as HTMLElement).getByTitle("Sleep logged that night")).toHaveTextContent("6h 55m"));
  });

  it("shows a day warning in the month cell's header", async () => {
    setup({
      day_warnings: [{ plugin: "core-sleep", day: "2026-10-13", severity: "warn", message: "Slept little.", stale: false }],
    });
    await userEvent.click(await screen.findByRole("radio", { name: "Month" }));
    const cell = (await screen.findAllByRole("cell")).find((c) => c.getAttribute("data-date") === "2026-10-13") as HTMLElement;
    await waitFor(() => expect(cell.querySelector(".mo-warn--warn")).not.toBeNull());
    expect(within(cell).getByRole("button", { name: /^Open / })).toHaveAccessibleDescription("core-sleep: Slept little. (warn).");
  });
});
