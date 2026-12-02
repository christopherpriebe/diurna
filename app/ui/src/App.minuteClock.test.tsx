import { render, screen } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { WeekGrid } from "./components/WeekGrid";
import { openItem } from "./test/detailPanel";
import { createFakeApi } from "./test/fakeApi";
import { deepWork, makeItem, wednesdayClock } from "./test/fixtures";
import { renderApp } from "./test/renderApp";

afterEach(() => vi.restoreAllMocks());

/** How many minute clocks are alive: each one listens for the document to become visible, and nothing else in the app does. */
function watchClocks() {
  const added = vi.spyOn(document, "addEventListener");
  const removed = vi.spyOn(document, "removeEventListener");
  const count = (spy: typeof added) => spy.mock.calls.filter(([type]) => type === "visibilitychange").length;
  return { alive: () => count(added) - count(removed), created: () => count(added) };
}

describe("the app's minute clock", () => {
  it("is one clock for the app, the grids and the detail panel, in every view", async () => {
    const clocks = watchClocks();
    renderApp({ api: createFakeApi({ occurrences: [deepWork], items: [makeItem("dw", { title: "Deep work" })] }) });
    expect(clocks.created()).toBe(1); // the app's, shared with the week grid

    await openItem(/Deep work/); // the detail panel mounts
    expect(clocks.created()).toBe(1);

    await userEvent.click(screen.getByRole("radio", { name: "Day" })); // a new grid
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    await userEvent.click(screen.getByRole("radio", { name: "Week" }));
    expect(clocks.created()).toBe(1);
    expect(clocks.alive()).toBe(1);
  });

  it("is still made by a grid rendered on its own, which owns it", () => {
    const clocks = watchClocks();
    const { unmount } = render(() => (
      <WeekGrid
        days={["2026-10-14"]}
        selected="2026-10-14"
        onSelectDay={() => {}}
        occurrences={[]}
        clock={wednesdayClock}
        scrollRequest={0}
        scrollTarget={null}
        scrollMemory={{ top: null }}
        selectedKey={null}
        onSelect={() => {}}
      />
    ));
    expect(clocks.alive()).toBe(1);
    unmount();
    expect(clocks.alive()).toBe(0);
  });
});
