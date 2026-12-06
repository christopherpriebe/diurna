/**
 * Grid zoom and visible hours (D94): the keys and the toolbar buttons that change the height of an hour, the Settings that
 * choose the drawn hours, the items outside them, and the preference surviving a restart. jsdom has no layout, so the hour
 * height is read from the grid's `--wk-hour` and the hours from its gutter labels.
 */
import { fireEvent, screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { createFakeApi } from "./test/fakeApi";
import { makeItem, makeOccurrence } from "./test/fixtures";
import { renderApp } from "./test/renderApp";

const press = (key: string, extra: { target?: Element } = {}) => fireEvent.keyDown(extra.target ?? document.body, { key });
const grid = () => screen.getByRole("region", { name: /^(Week|Day)$/ });
const hourPx = () => grid().style.getPropertyValue("--wk-hour");
const hourLabels = () => [...grid().querySelectorAll(".wk-gutter .wk-hour")].map((el) => el.textContent);
const zoomIn = () => screen.getByRole("button", { name: "Zoom in" });
const zoomOut = () => screen.getByRole("button", { name: "Zoom out" });

const FLIGHT = makeOccurrence("Early flight", "2026-10-14", [300, 345]);
const LATE = makeOccurrence("Late call", "2026-10-14", [1380, 1410]);
const NOON = makeOccurrence("Lunch", "2026-10-14", [720, 780]);

const items = [
  makeItem("Early flight", { date: "2026-10-14", start_min: 300, dur_min: 45 }),
  makeItem("Lunch", { date: "2026-10-14", start_min: 720, dur_min: 60 }),
  makeItem("Late call", { date: "2026-10-14", start_min: 1380, dur_min: 30 }),
];

function setup(occurrences = [FLIGHT, NOON, LATE]) {
  return renderApp({ api: createFakeApi({ items, occurrences }) });
}

/** Open Settings → General and pick `value` hours in the select called `name`, then go back to the calendar. */
async function chooseHours(user: ReturnType<typeof userEvent.setup>, name: string, value: string) {
  await user.keyboard(",");
  const nav = await screen.findByRole("navigation", { name: "Settings sections" });
  await user.click(within(nav).getByRole("button", { name: "General" }));
  await user.selectOptions(screen.getByLabelText(name), value);
}

/** Leave Settings with its "Back to calendar" button. */
async function back(user: ReturnType<typeof userEvent.setup>) {
  await user.click(screen.getByRole("button", { name: /Back to calendar/ }));
  await screen.findByRole("region", { name: "Week" });
}

beforeEach(() => localStorage.clear());
afterEach(() => localStorage.clear());

describe("zoom with the keys", () => {
  it("starts at 36px per hour, zooms in with = and out with -, and 0 goes back", () => {
    setup();
    expect(hourPx()).toBe("36px");
    press("=");
    expect(hourPx()).toBe("48px");
    press("-");
    press("-");
    expect(hourPx()).toBe("28px");
    press("0");
    expect(hourPx()).toBe("36px");
  });

  it("takes + (shifted =) as zoom in too", () => {
    setup();
    fireEvent.keyDown(document.body, { key: "+", shiftKey: true });
    expect(hourPx()).toBe("48px");
  });

  it("stops at the largest and the smallest hour", () => {
    setup();
    for (let i = 0; i < 6; i++) press("=");
    expect(hourPx()).toBe("64px");
    for (let i = 0; i < 9; i++) press("-");
    expect(hourPx()).toBe("28px");
  });

  it("makes the grid taller with the hour height", () => {
    setup();
    press("=");
    expect(grid().style.getPropertyValue("--wk-height")).toBe(`${25 * 48}px`);
  });

  it("is ignored while typing, and with a modifier (the webview's own zoom)", () => {
    setup();
    const line = screen.getByRole("combobox", { name: "Quick add" });
    press("=", { target: line });
    press("-", { target: line });
    fireEvent.keyDown(document.body, { key: "=", ctrlKey: true });
    fireEvent.keyDown(document.body, { key: "-", metaKey: true });
    expect(hourPx()).toBe("36px");
  });

  it("does nothing in the month view, which has no hours", async () => {
    setup();
    press("m");
    await screen.findByRole("region", { name: "Month view" });
    press("=");
    expect(screen.queryByRole("button", { name: "Zoom in" })).not.toBeInTheDocument();
    press("w");
    expect(hourPx()).toBe("36px");
  });

  it("applies to the day view as well", async () => {
    setup();
    press("=");
    press("d");
    await waitFor(() => expect(screen.getByRole("region", { name: "Day" })).toBeInTheDocument());
    expect(hourPx()).toBe("48px");
  });
});

describe("zoom with the toolbar buttons", () => {
  it("zoom in and out one level at a time and are marked unavailable at the ends", async () => {
    const user = userEvent.setup();
    setup();
    await user.click(zoomIn());
    expect(hourPx()).toBe("48px");
    await user.click(zoomIn());
    expect(hourPx()).toBe("64px");
    expect(zoomIn()).toHaveAttribute("aria-disabled", "true");
    await user.click(zoomIn());
    expect(hourPx()).toBe("64px");
    for (let i = 0; i < 5; i++) await user.click(zoomOut());
    expect(hourPx()).toBe("28px");
    expect(zoomOut()).toHaveAttribute("aria-disabled", "true");
    expect(zoomIn()).not.toHaveAttribute("aria-disabled", "true");
  });

  it("name their keys", () => {
    setup();
    expect(zoomIn()).toHaveAttribute("title", "Zoom in (=)");
    expect(zoomOut()).toHaveAttribute("title", "Zoom out (-)");
  });
});

describe("visible hours", () => {
  it("draw the whole day by default", () => {
    setup();
    expect(hourLabels()[0]).toBe("1am");
    expect(hourLabels().at(-1)).toBe("12am");
  });

  it("start later with Day starts at", async () => {
    const user = userEvent.setup();
    setup();
    await chooseHours(user, "Day starts at", "7");
    await back(user);
    expect(hourLabels()[0]).toBe("8am");
  });

  it("end earlier with Day ends at", async () => {
    const user = userEvent.setup();
    setup();
    await chooseHours(user, "Day ends at", "22");
    await back(user);
    expect(hourLabels().at(-1)).toBe("9pm");
  });

  it("push the end later when a later start would leave less than four hours", async () => {
    const user = userEvent.setup();
    setup();
    await chooseHours(user, "Day ends at", "12");
    await user.selectOptions(screen.getByLabelText("Day starts at"), "10");
    expect(screen.getByLabelText("Day ends at")).toHaveValue("14");
  });

  it("only offer ends after the start", async () => {
    const user = userEvent.setup();
    setup();
    await chooseHours(user, "Day starts at", "9");
    const ends = within(screen.getByLabelText("Day ends at")).getAllByRole("option").map((o) => o.textContent);
    expect(ends[0]).toBe("1pm");
    expect(ends.at(-1)).toBe("1am (next day)");
  });

  it("leave items outside them reachable through the edge markers", async () => {
    const user = userEvent.setup();
    setup();
    expect(screen.queryByTestId("edge-earlier")).not.toBeInTheDocument();
    await chooseHours(user, "Day starts at", "7");
    await user.selectOptions(screen.getByLabelText("Day ends at"), "22");
    await back(user);
    const earlier = await screen.findByTestId("edge-earlier");
    expect(earlier).toHaveAccessibleName(/^1 earlier: Early flight/);
    expect(screen.getByTestId("edge-later")).toHaveAccessibleName(/^1 later: Late call/);
    expect(screen.queryByRole("button", { name: /^Early flight/ })).not.toBeInTheDocument();
    expect(await screen.findByRole("button", { name: /^Lunch/ })).toBeInTheDocument();
    await user.click(earlier);
    expect(await screen.findByRole("complementary", { name: "Item details" })).toBeInTheDocument();
  });

  it("keep the early morning under the previous column when the day starts at midnight and ends at 1am", async () => {
    setup([makeOccurrence("Night owl", "2026-10-15", [30, 60])]);
    await screen.findAllByRole("button", { name: /^Night owl/, hidden: true });
    expect(document.querySelectorAll('.wk-col[data-date="2026-10-14"] [data-ahead]').length).toBe(1);
    expect(screen.queryByTestId("edge-earlier")).not.toBeInTheDocument();
  });
});

describe("the preference is kept", () => {
  it("opens at the zoom of the last run, at once", () => {
    const first = setup();
    press("=");
    first.unmount();
    setup();
    expect(hourPx()).toBe("48px");
  });

  it("opens with the hours of the last run", async () => {
    const user = userEvent.setup();
    const first = setup();
    await chooseHours(user, "Day starts at", "6");
    first.unmount();
    setup();
    expect(hourLabels()[0]).toBe("7am");
  });

  it("opens with the defaults when the stored value is junk", () => {
    localStorage.setItem("diurna.gridView", "{{{");
    setup();
    expect(hourPx()).toBe("36px");
    expect(hourLabels()[0]).toBe("1am");
  });

  it("goes back to normal with 0 and remembers that", () => {
    const first = setup();
    press("=");
    press("0");
    first.unmount();
    setup();
    expect(hourPx()).toBe("36px");
  });
});
