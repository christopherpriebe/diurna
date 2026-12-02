import { fireEvent, render, screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";
import type { Attachment, ItemOccupancy, Plugin, Proposal } from "../lib/api";
import { weekDays } from "../lib/dates";
import { EMPTY_PLUGIN_STATE } from "../lib/pluginState";
import { ghostInfos } from "../lib/proposals";
import type { PluginView } from "../state/plugins";
import { makeOccurrence as occ } from "../test/fixtures";
import { WeekGrid } from "./WeekGrid";

const DAYS = weekDays("2026-10-12");
const NOW = new Date(2026, 9, 14, 14, 20, 0);

const ghost = (key: string, date: string, planned: [number, number], extra: Partial<Proposal> = {}): Proposal => ({
  plugin: "running",
  key,
  context_id: `proposal:running:${key}`,
  type_id: "running/run",
  title: `Run ${key}`,
  date,
  planned: { start: planned[0], end: planned[1] },
  plan: [],
  reason: "why",
  mode: "ghost",
  stale: false,
  ...extra,
});

const part = (label: string, start: number, end: number): Attachment => ({
  plugin: "core-overhead",
  extension: "core-overhead/steps",
  label,
  span: { start, end },
  stale: false,
});

const runningPlugin = (state: "healthy" | "paused" = "healthy"): Plugin => ({
  id: "running",
  name: "Running",
  version: "0.1.0",
  builtin: false,
  provides: { item_types: [], extensions: [], collections: [], commands: [], settings: [] },
  hooks: [],
  reads: [],
  reads_collections: [],
  permissions: [],
  enabled: true,
  health: { state, error: null, consecutive_failures: 0 },
  call_micros: null,
});

function view(proposals: Proposal[], entries: ItemOccupancy[] = [], plugin = runningPlugin()): PluginView {
  const state = { ...EMPTY_PLUGIN_STATE, proposals, plugins: [plugin] };
  const map = new Map(entries.map((e) => [`${e.context_id}@${e.date}`, e] as const));
  return {
    state: () => state,
    occupancy: () => map,
    proposals: () => proposals,
    ghosts: () => ghostInfos(proposals, state),
    isBackground: () => false,
    warnings: () => [],
    dayWarnings: () => [],
    pluginWarnings: () => [],
    applyResult: () => {},
    refresh: async () => {},
    staleGhosts: () => 0,
  };
}

function renderGrid(plugins: PluginView, extra: { selectedKey?: string; onSelect?: (id: string, date: string) => void } = {}) {
  return render(() => (
    <WeekGrid
      days={DAYS}
      selected="2026-10-14"
      onSelectDay={() => {}}
      occurrences={[occ("meet", "2026-10-17", [540, 600], { title: "Meeting" })]}
      clock={() => NOW}
      onSelect={extra.onSelect ?? (() => {})}
      selectedKey={extra.selectedKey}
      plugins={plugins}
    />
  ));
}

const column = (name: string) => screen.getByRole("group", { name });

describe("<WeekGrid/> ghost proposals", () => {
  it("draws a ghost as a dashed button with the proposer and its time", () => {
    renderGrid(view([ghost("a", "2026-10-17", [540, 630])]));
    const box = within(column("Saturday, October 17")).getByTestId("ghost");
    expect(box).toHaveClass("wk-ghost");
    expect(box).toHaveAccessibleName("Run a, 9–10:30am, proposed by Running");
    expect(box).toHaveTextContent("Proposed · 9–10:30am");
    expect(box).toHaveAttribute("data-item-id", "proposal:running:a");
  });

  it("packs a ghost into a lane beside the real item it overlaps", () => {
    renderGrid(view([ghost("a", "2026-10-17", [540, 630])]));
    const box = within(column("Saturday, October 17")).getByTestId("ghost");
    const item = screen.getByRole("button", { name: /^Meeting,/ });
    expect(box.style.width).toBe("calc(50% - 8px)");
    expect(item.style.width).toBe("calc(50% - 8px)");
    expect(box.style.left).not.toBe(item.style.left);
  });

  it("hatches the overhead the plugins computed, fainter", () => {
    const entry: ItemOccupancy = {
      context_id: "proposal:running:b",
      item_id: null,
      occurrence_date: null,
      proposal: { plugin: "running", key: "b" },
      date: "2026-10-18",
      planned: { start: 600, end: 645 },
      actual: null,
      occupied: { start: 590, end: 660 },
      attachments: [part("Warm-up", 590, 600), part("Shower", 645, 660)],
    };
    renderGrid(view([ghost("b", "2026-10-18", [600, 645])], [entry]));
    const hatches = within(column("Sunday, October 18")).getAllByTestId("overhead");
    expect(hatches).toHaveLength(2);
    for (const h of hatches) expect(h).toHaveClass("wk-ovh--ghost");
  });

  it("flags a stale ghost with the plugin's state", () => {
    renderGrid(view([ghost("c", "2026-10-18", [1200, 1260], { stale: true })], [], runningPlugin("paused")));
    const box = within(column("Sunday, October 18")).getByTestId("ghost");
    expect(box).toHaveAttribute("data-stale", "true");
    expect(box).toHaveClass("wk-ghost--stale");
    expect(box).toHaveTextContent("Stale · plugin paused");
    expect(box).toHaveAccessibleName(/, stale$/);
  });

  it("rings the ghost whose card is open and selects on click", () => {
    const onSelect = vi.fn();
    renderGrid(view([ghost("a", "2026-10-17", [540, 630])]), { selectedKey: "proposal:running:a@2026-10-17", onSelect });
    const box = within(column("Saturday, October 17")).getByTestId("ghost");
    expect(box).toHaveClass("wk-ghost--focus");
    expect(box).toHaveAttribute("aria-current", "true");
    fireEvent.click(box);
    expect(onSelect).toHaveBeenCalledWith("proposal:running:a", "2026-10-17");
  });
});
