import { fireEvent, render, screen, waitFor } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "./App";
import { bootDemo } from "./demo/boot";
import { DW } from "./test/detailPanel";
import { createFakeApi } from "./test/fakeApi";
import { deepWork } from "./test/fixtures";
import { renderApp } from "./test/renderApp";

/** Pixels per hour of the default grid; jsdom has no layout, so a pointer's `clientY` is its offset in the column. */
const H = 36;

const input = () => screen.getByRole("combobox", { name: "Quick add" }) as HTMLInputElement;
const selection = () => screen.queryByTestId("slot-selection");
const column = (date: string) => {
  const el = document.querySelector<HTMLElement>(`.wk-col[data-date="${date}"]`);
  if (!el) throw new Error(`no column for ${date}`);
  return el;
};
const at = (hour: number) => ({ clientX: 100, clientY: hour * H, pointerId: 1, button: 0, buttons: 1 });

/**
 * Press the empty part of a column at `from` (hours from midnight), move to `to` and, unless `hold`, release there; a
 * browser then sends the click of a press and release on the same element, so the test does as well.
 */
function dragSlot(date: string, from: number, to: number, hold = false) {
  const col = column(date);
  fireEvent.pointerDown(col, at(from));
  fireEvent.pointerMove(col, at(to));
  if (hold) return;
  fireEvent.pointerUp(col, at(to));
  fireEvent.click(col, { clientY: to * H });
}

function setup() {
  return renderApp({ api: createFakeApi({ items: [DW], occurrences: [deepWork] }) });
}

describe("drag on an empty slot: the range goes into the command line", () => {
  it("draws the selection with its time range while the pointer is down, and fills nothing yet", () => {
    setup();
    dragSlot("2026-10-16", 15.1, 16.4, true);
    expect(selection()).toHaveTextContent("3–4:30pm");
    expect(selection()?.closest(".wk-col")).toHaveAttribute("data-date", "2026-10-16");
    expect(selection()?.style.top).toBe(`${15 * H}px`);
    expect(selection()?.style.height).toBe(`${1.5 * H}px`);
    expect(input()).toHaveValue("");
    fireEvent.pointerUp(column("2026-10-16"), at(16.4));
  });

  it("on release pre-fills the day and the range, focuses the line with the caret at its end, and keeps the selection", () => {
    setup();
    dragSlot("2026-10-16", 15.1, 16.4);
    expect(input()).toHaveValue("fri 3pm-4:30pm ");
    expect(input()).toHaveFocus();
    expect(input().selectionStart).toBe("fri 3pm-4:30pm ".length);
    expect(input().selectionEnd).toBe("fri 3pm-4:30pm ".length);
    expect(selection()).toHaveTextContent("3–4:30pm");
  });

  it("works upward: the start is the higher point", () => {
    setup();
    dragSlot("2026-10-16", 16.4, 15.1);
    expect(input()).toHaveValue("fri 3pm-4:30pm ");
    expect(selection()).toHaveTextContent("3–4:30pm");
  });

  it("is at least 15 minutes: a few pixels of travel select a quarter hour", () => {
    setup();
    dragSlot("2026-10-16", 9.1, 9.1 + 5 / H);
    expect(input()).toHaveValue("fri 9am-9:15am ");
  });

  it("names today and tomorrow as a click does", () => {
    setup();
    dragSlot("2026-10-14", 18, 19);
    expect(input()).toHaveValue("today 6pm-7pm ");
    dragSlot("2026-10-15", 8, 9.5);
    expect(input()).toHaveValue("tomorrow 8am-9:30am ");
  });

  it("files a drag in the hour after midnight under the next date, as a click does (D90)", () => {
    setup();
    dragSlot("2026-10-16", 24.25, 24.5);
    expect(input()).toHaveValue("sat 12:15am-12:30am ");
  });

  it("goes across midnight when it starts before it", () => {
    setup();
    dragSlot("2026-10-16", 23.5, 24.5);
    expect(input()).toHaveValue("fri 11:30pm-12:30am ");
    expect(selection()).toHaveTextContent("11:30pm–12:30am");
  });

  it("stays in the day it started in when the pointer goes to another column", () => {
    setup();
    const col = column("2026-10-16");
    fireEvent.pointerDown(col, at(9));
    fireEvent.pointerMove(col, { ...at(10), clientX: 900 });
    fireEvent.pointerUp(col, { ...at(10), clientX: 900 });
    expect(input()).toHaveValue("fri 9am-10am ");
  });

  it("puts the range in the day view too", async () => {
    setup();
    await userEvent.click(screen.getByRole("radio", { name: "Day" }));
    dragSlot("2026-10-14", 13, 14);
    expect(input()).toHaveValue("today 1pm-2pm ");
  });

  it("replaces the words of an earlier click or drag and keeps a title typed after them", async () => {
    setup();
    fireEvent.click(column("2026-10-16"), { clientY: 9 * H });
    expect(input()).toHaveValue("fri 9am ");
    dragSlot("2026-10-17", 18, 19);
    expect(input()).toHaveValue("sat 6pm-7pm ");
    await userEvent.type(input(), "Dinner");
    dragSlot("2026-10-18", 10, 11);
    expect(input()).toHaveValue("sun 10am-11am Dinner");
  });

  it("does not take the click that ends the drag for a click on a slot", () => {
    setup();
    dragSlot("2026-10-16", 15, 16);
    expect(input()).toHaveValue("fri 3pm-4pm "); // not "fri 4pm", which the click at the release point would write
  });
});

describe("a click on an empty slot is as before (D90)", () => {
  it("a press that hardly moves fills the day and time only, with no selection", () => {
    setup();
    const col = column("2026-10-16");
    fireEvent.pointerDown(col, at(15.5));
    fireEvent.pointerMove(col, { ...at(15.5), clientY: 15.5 * H + 2 });
    fireEvent.pointerUp(col, at(15.5));
    fireEvent.click(col, { clientY: 15.5 * H });
    expect(input()).toHaveValue("fri 3:30pm ");
    expect(selection()).toBeNull();
  });

  it("a click removes the selection of an earlier drag", () => {
    setup();
    dragSlot("2026-10-16", 15, 16);
    expect(selection()).not.toBeNull();
    fireEvent.click(column("2026-10-17"), { clientY: 9 * H });
    expect(input()).toHaveValue("sat 9am ");
    expect(selection()).toBeNull();
  });
});

describe("Escape cancels the drag", () => {
  it("leaves the line empty and draws no selection, and the app's Escape does not also close the panel", async () => {
    setup();
    await userEvent.click(await screen.findByRole("button", { name: /^Deep work/ }));
    expect(screen.getByRole("complementary", { name: "Item details" })).toBeInTheDocument();
    dragSlot("2026-10-16", 15, 16.4, true);
    expect(selection()).not.toBeNull();
    fireEvent.keyDown(document.body, { key: "Escape" });
    expect(selection()).toBeNull();
    fireEvent.pointerUp(column("2026-10-16"), at(16.4));
    fireEvent.click(column("2026-10-16"), { clientY: 16.4 * H });
    expect(input()).toHaveValue("");
    expect(selection()).toBeNull();
    expect(screen.getByRole("complementary", { name: "Item details" })).toBeInTheDocument();
  });
});

describe("what a drag does not start on", () => {
  it("an item box is dragged as an item, and creates no selection", async () => {
    setup();
    const box = await screen.findByRole("button", { name: /^Deep work/ });
    fireEvent.pointerDown(box, { clientX: 150, clientY: 400, pointerId: 1, button: 0, buttons: 1 });
    fireEvent.pointerMove(box, { clientX: 150, clientY: 440, pointerId: 1, buttons: 1 });
    expect(selection()).toBeNull();
    expect(screen.getByTestId("drag-preview")).toBeInTheDocument();
    fireEvent.pointerUp(box, { clientX: 150, clientY: 440, pointerId: 1 });
    expect(input()).toHaveValue("");
  });

  it("does nothing in the month view", async () => {
    setup();
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    expect(document.querySelector(".wk-col")).toBeNull();
    expect(selection()).toBeNull();
  });
});

describe("the selection stays until the line is submitted or dismissed", () => {
  const renderDemo = () => render(() => <App {...bootDemo("?demo")} />);

  it("adding the line creates the item at the dragged start and length, and the selection goes", async () => {
    renderDemo();
    await screen.findByRole("button", { name: /^Concert, Thu/ });
    dragSlot("2026-10-16", 15, 16.4);
    expect(input()).toHaveValue("fri 3pm-4:30pm ");
    await userEvent.type(input(), "Pottery{Enter}");
    expect(await screen.findByRole("button", { name: /^Pottery, Fri 3–4:30pm, planned/ })).toBeInTheDocument();
    expect(input()).toHaveValue("");
    expect(selection()).toBeNull();
  });

  it("a block can be asked for by typing the command in front", async () => {
    renderDemo();
    await screen.findByRole("button", { name: /^Concert, Thu/ });
    dragSlot("2026-10-16", 9, 11);
    // Put the command in front of the range and type the title after it, as a paste does.
    fireEvent.input(input(), { target: { value: `/block ${input().value}Essay` } });
    expect(input()).toHaveValue("/block fri 9am-11am Essay");
    await waitFor(() => expect(document.querySelector(".cmdline-summary")).toHaveTextContent(/Task block/));
    await userEvent.keyboard("{Enter}");
    expect(await screen.findByRole("button", { name: /^Essay, Fri 9–11am, planned/ })).toBeInTheDocument();
  });

  it("Escape in the line clears it and the selection", async () => {
    setup();
    dragSlot("2026-10-16", 15, 16);
    expect(selection()).not.toBeNull();
    await userEvent.keyboard("{Escape}");
    expect(input()).toHaveValue("");
    expect(selection()).toBeNull();
  });

  it("leaving the line takes the selection away and leaves the text", async () => {
    setup();
    dragSlot("2026-10-16", 15, 16);
    expect(selection()).not.toBeNull();
    await userEvent.tab();
    expect(input()).not.toHaveFocus();
    expect(selection()).toBeNull();
    expect(input()).toHaveValue("fri 3pm-4pm ");
  });

  it("emptying the line takes it away", async () => {
    setup();
    dragSlot("2026-10-16", 15, 16);
    await userEvent.clear(input());
    expect(selection()).toBeNull();
  });
});
