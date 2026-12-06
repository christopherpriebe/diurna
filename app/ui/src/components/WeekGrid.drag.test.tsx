import { fireEvent, render, screen, waitFor, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";
import type { Occurrence, Plugin, Proposal } from "../lib/api";
import { weekDays } from "../lib/dates";
import type { GridWindow } from "../lib/layout";
import { EMPTY_PLUGIN_STATE } from "../lib/pluginState";
import { ghostInfos } from "../lib/proposals";
import type { GridDrop } from "../state/gridEdit";
import type { PluginView } from "../state/plugins";
import { makeOccurrence as occ } from "../test/fixtures";
import { WeekGrid } from "./WeekGrid";

const DAYS = weekDays("2026-10-12");
const NOW = new Date(2026, 9, 14, 14, 20, 0);
const SLEEP = "core-sleep/night";
const at = (x: number, y: number) => ({ clientX: x, clientY: y, pointerId: 1, button: 0, buttons: 1 });

const ghost: Proposal = {
  plugin: "running",
  key: "a",
  context_id: "proposal:running:a",
  type_id: "running/run",
  title: "Run a",
  date: "2026-10-17",
  planned: { start: 540, end: 630 },
  plan: [],
  reason: "why",
  mode: "ghost",
  stale: false,
};

const runningPlugin: Plugin = {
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
  health: { state: "healthy", error: null, consecutive_failures: 0 },
  call_micros: null,
};

function view(proposals: Proposal[] = []): PluginView {
  const state = { ...EMPTY_PLUGIN_STATE, proposals, plugins: [runningPlugin] };
  return {
    state: () => state,
    occupancy: () => new Map(),
    proposals: () => proposals,
    ghosts: () => ghostInfos(proposals, state),
    isBackground: (typeId) => typeId === SLEEP,
    warnings: () => [],
    dayWarnings: () => [],
    pluginWarnings: () => [],
    applyResult: () => {},
    refresh: async () => {},
    staleGhosts: () => 0,
  };
}

function renderGrid(
  occurrences: Occurrence[],
  extra: { proposals?: Proposal[]; drag?: boolean; window?: GridWindow; days?: readonly string[] } = {},
) {
  const onDragItem = vi.fn<(drop: GridDrop) => void>();
  render(() => (
    <WeekGrid
      days={extra.days ?? DAYS}
      selected="2026-10-14"
      onSelectDay={() => {}}
      occurrences={occurrences}
      clock={() => NOW}
      onSelect={() => {}}
      plugins={view(extra.proposals)}
      window={extra.window}
      onDragItem={extra.drag === false ? undefined : onDragItem}
    />
  ));
  return { onDragItem };
}

/** Press `target`, move it 45px down and let go. */
function dragDown(target: Element) {
  fireEvent.pointerDown(target, at(100, 300));
  fireEvent.pointerMove(target, at(100, 345));
  fireEvent.pointerUp(target, at(100, 345));
}

const meeting = occ("meet", "2026-10-13", [540, 600], { title: "Meeting" });

describe("<WeekGrid/> dragging boxes", () => {
  it("reports a dropped box with what it was and what it became", () => {
    const { onDragItem } = renderGrid([meeting]);
    dragDown(screen.getByRole("button", { name: /^Meeting,/ }));
    expect(onDragItem).toHaveBeenCalledWith({
      itemId: "meet",
      date: "2026-10-13",
      title: "Meeting",
      kind: "move",
      plan: { start: 540, duration: 60 },
      outcome: { start: 615, duration: 60, dateShift: 0, changed: true },
    });
  });

  it("draws the preview in the column the pointer is over, with the lane of the box", async () => {
    renderGrid([meeting]);
    const box = screen.getByRole("button", { name: /^Meeting,/ });
    fireEvent.pointerDown(box, at(100, 300));
    fireEvent.pointerMove(box, at(100, 330));
    const preview = screen.getByTestId("drag-preview");
    expect(within(screen.getByRole("group", { name: "Tuesday, October 13" })).getByTestId("drag-preview")).toBe(preview);
    expect(preview.style.left).toBe(box.style.left);
    expect(preview.style.width).toBe(box.style.width);
    expect(screen.getByRole("region", { name: "Week" })).toHaveAttribute("data-drag", "move");
    fireEvent.pointerUp(box, at(100, 330));
    await waitFor(() => expect(screen.getByRole("region", { name: "Week" })).not.toHaveAttribute("data-drag"));
  });

  it("cannot be dragged without a handler for the drop", () => {
    renderGrid([meeting], { drag: false });
    const box = screen.getByRole("button", { name: /^Meeting,/ });
    expect(within(box).queryByTestId("resize-handle")).toBeNull();
    fireEvent.pointerDown(box, at(100, 300));
    fireEvent.pointerMove(box, at(100, 345));
    expect(screen.queryByTestId("drag-preview")).toBeNull();
  });

  it("does not drag a ghost proposal", () => {
    const { onDragItem } = renderGrid([meeting], { proposals: [ghost] });
    const box = screen.getByTestId("ghost");
    expect(box.querySelector(".wk-resize")).toBeNull();
    dragDown(box);
    expect(screen.queryByTestId("drag-preview")).toBeNull();
    expect(onDragItem).not.toHaveBeenCalled();
  });

  it("does not drag a night of sleep, a background band", () => {
    const night = occ("n", "2026-10-13", [1380, 1860], { type_id: SLEEP, title: "Sleep" });
    const { onDragItem } = renderGrid([night]);
    const band = screen.getAllByTestId("sleep-band")[0] as HTMLElement;
    dragDown(band);
    expect(screen.queryByTestId("drag-preview")).toBeNull();
    expect(document.querySelector(".wk-sleep .wk-resize, [data-testid=sleep-band] .wk-resize")).toBeNull();
    expect(onDragItem).not.toHaveBeenCalled();
  });

  it("does not drag the copy of the next day's first hour at the bottom of a column, only the item itself", () => {
    const early = occ("early", "2026-10-14", [30, 90], { title: "Early" });
    const { onDragItem } = renderGrid([early]);
    const copies = [...document.querySelectorAll<HTMLElement>("[data-item-id=early]")];
    expect(copies).toHaveLength(2);
    const ahead = copies.find((c) => c.hasAttribute("data-ahead")) as HTMLElement;
    const own = copies.find((c) => !c.hasAttribute("data-ahead")) as HTMLElement;
    expect(ahead.querySelector(".wk-resize")).toBeNull();
    expect(own.querySelector(".wk-resize")).not.toBeNull();
    dragDown(ahead);
    expect(onDragItem).not.toHaveBeenCalled();
    dragDown(own);
    expect(onDragItem).toHaveBeenCalledOnce();
  });

  it("does not drag a box that shows only what was logged", () => {
    // The plan (9am) is above the drawn hours; the logged part (1pm) is drawn on its own.
    const logged = occ("l", "2026-10-13", [540, 600], { title: "Logged", actual: { start: 780, end: 840 } });
    const { onDragItem } = renderGrid([logged], { window: { start: 720, end: 1200, hourPx: 36 } });
    const box = screen.getByRole("button", { name: /^Logged,/ });
    expect(box).toHaveClass("wk-item--actual-only");
    expect(box.querySelector(".wk-resize")).toBeNull();
    dragDown(box);
    expect(onDragItem).not.toHaveBeenCalled();
  });

  it("has no resize handle where the box is cut off at the bottom of the drawn hours", () => {
    const late = occ("late", "2026-10-13", [1410, 1530], { title: "Late" });
    renderGrid([late]);
    const own = screen.getAllByRole("button", { name: /^Late,/ })[0] as HTMLElement;
    expect(own).toHaveClass("wk-cut-bottom");
    expect(own.querySelector(".wk-resize")).toBeNull();
  });

  it("keeps the day in the day view, which has one column", () => {
    const { onDragItem } = renderGrid([meeting], { days: ["2026-10-13"] });
    const box = screen.getByRole("button", { name: /^Meeting,/ });
    fireEvent.pointerDown(box, at(100, 300));
    fireEvent.pointerMove(box, at(900, 345));
    fireEvent.pointerUp(box, at(900, 345));
    expect(onDragItem.mock.calls[0]?.[0].outcome.dateShift).toBe(0);
  });

  it("follows the zoom: at 64px an hour, 16px are 15 minutes", () => {
    const { onDragItem } = renderGrid([meeting], { window: { start: 0, end: 1500, hourPx: 64 } });
    const box = screen.getByRole("button", { name: /^Meeting,/ });
    fireEvent.pointerDown(box, at(100, 300));
    fireEvent.pointerMove(box, at(100, 316));
    fireEvent.pointerUp(box, at(100, 316));
    expect(onDragItem.mock.calls[0]?.[0].outcome.start).toBe(555);
  });

  describe("the top edge's handle", () => {
    const topHandle = (box: Element) => box.querySelector(".wk-resize-top");

    it("is drawn on a box, apart from the bottom one", () => {
      renderGrid([meeting]);
      const box = screen.getByRole("button", { name: /^Meeting,/ });
      expect(within(box).getByTestId("resize-top-handle")).toBe(topHandle(box));
      expect(within(box).getByTestId("resize-handle")).not.toBe(topHandle(box));
    });

    it("reports a drop from it as a resize from the top, with the new start and the same end", () => {
      const { onDragItem } = renderGrid([meeting]);
      const box = screen.getByRole("button", { name: /^Meeting,/ });
      const handle = within(box).getByTestId("resize-top-handle");
      fireEvent.pointerDown(handle, at(100, 300));
      fireEvent.pointerMove(handle, at(100, 300 - 18));
      expect(screen.getByRole("region", { name: "Week" })).toHaveAttribute("data-drag", "resize-start");
      expect(screen.getByTestId("drag-preview")).toHaveAttribute("data-kind", "resize-start");
      expect(screen.getByTestId("drag-preview")).toHaveTextContent("8:30–10am");
      fireEvent.pointerUp(handle, at(100, 300 - 18));
      expect(onDragItem).toHaveBeenCalledOnce();
      expect(onDragItem.mock.calls[0]?.[0]).toMatchObject({
        kind: "resize-start",
        plan: { start: 540, duration: 60 },
        outcome: { start: 510, duration: 90, dateShift: 0, changed: true },
      });
    });

    it("is not drawn without a handler for the drop", () => {
      renderGrid([meeting], { drag: false });
      expect(topHandle(screen.getByRole("button", { name: /^Meeting,/ }))).toBeNull();
    });

    it("is not drawn on a ghost proposal", () => {
      renderGrid([meeting], { proposals: [ghost] });
      expect(topHandle(screen.getByTestId("ghost"))).toBeNull();
    });

    it("is not drawn on a box that shows only what was logged", () => {
      const logged = occ("l", "2026-10-13", [540, 600], { title: "Logged", actual: { start: 780, end: 840 } });
      renderGrid([logged], { window: { start: 720, end: 1200, hourPx: 36 } });
      expect(topHandle(screen.getByRole("button", { name: /^Logged,/ }))).toBeNull();
    });

    it("is not drawn on the copy of the next day's first hour at the bottom of a column, only on the item itself", () => {
      const early = occ("early", "2026-10-14", [30, 90], { title: "Early" });
      renderGrid([early]);
      const copies = [...document.querySelectorAll<HTMLElement>("[data-item-id=early]")];
      const ahead = copies.find((c) => c.hasAttribute("data-ahead")) as HTMLElement;
      const own = copies.find((c) => !c.hasAttribute("data-ahead")) as HTMLElement;
      expect(topHandle(ahead)).toBeNull();
      expect(topHandle(own)).not.toBeNull();
    });

    it("is not drawn where the box is cut off at the top of the drawn hours, and the bottom one still is", () => {
      const early = occ("e", "2026-10-13", [540, 720], { title: "Early" });
      renderGrid([early], { window: { start: 600, end: 1200, hourPx: 36 } });
      const box = screen.getByRole("button", { name: /^Early,/ });
      expect(box).toHaveClass("wk-cut-top");
      expect(topHandle(box)).toBeNull();
      expect(box.querySelector(".wk-resize")).not.toBeNull();
    });

    it("is still drawn where the box is cut off at the bottom, which has no bottom handle", () => {
      const late = occ("late", "2026-10-13", [1410, 1530], { title: "Late" });
      renderGrid([late]);
      const own = screen.getAllByRole("button", { name: /^Late,/ })[0] as HTMLElement;
      expect(own).toHaveClass("wk-cut-bottom");
      expect(topHandle(own)).not.toBeNull();
      expect(own.querySelector(".wk-resize")).toBeNull();
    });
  });
});
