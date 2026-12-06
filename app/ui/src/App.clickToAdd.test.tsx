import { fireEvent, screen } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { DW, openItem, panel } from "./test/detailPanel";
import { createFakeApi } from "./test/fakeApi";
import { deepWork } from "./test/fixtures";
import { renderApp } from "./test/renderApp";

/** Pixels per hour of the grid; jsdom has no layout, so a click's `clientY` is its offset in the column. */
const H = 36;

const input = () => screen.getByRole("combobox", { name: "Quick add" }) as HTMLInputElement;
const column = (date: string) => {
  const el = document.querySelector<HTMLElement>(`.wk-col[data-date="${date}"]`);
  if (!el) throw new Error(`no column for ${date}`);
  return el;
};

/** Click the empty part of a column at `hour` (a fraction of hours from midnight). */
const clickSlot = (date: string, hour: number) => fireEvent.click(column(date), { clientY: hour * H });

function setup() {
  return renderApp({ api: createFakeApi({ items: [DW], occurrences: [deepWork] }) });
}

describe("click to add: an empty slot fills the command line", () => {
  it("fills today's column with today and the time, focuses the line and leaves the caret at the end", () => {
    setup();
    clickSlot("2026-10-14", 15.5);
    expect(input()).toHaveValue("today 3:30pm ");
    expect(input()).toHaveFocus();
    expect(input().selectionStart).toBe("today 3:30pm ".length);
    expect(input().selectionEnd).toBe("today 3:30pm ".length);
  });

  it("names a weekday for a day later in the week and snaps down to the quarter hour", () => {
    setup();
    clickSlot("2026-10-16", 9.49);
    expect(input()).toHaveValue("fri 9:15am ");
  });

  it("names a date more than six days ahead by month and day", async () => {
    setup();
    await userEvent.click(screen.getByRole("button", { name: "Next week" }));
    await screen.findByRole("heading", { level: 1, name: "Oct 19 – 25, 2026" });
    clickSlot("2026-10-21", 12);
    expect(input()).toHaveValue("10/21 12pm ");
  });

  it("files the hour after midnight under the next date", () => {
    setup();
    clickSlot("2026-10-14", 24.3);
    expect(input()).toHaveValue("tomorrow 12:15am ");
  });

  it("replaces the earlier click's words by the new ones", () => {
    setup();
    clickSlot("2026-10-16", 9);
    clickSlot("2026-10-17", 18);
    expect(input()).toHaveValue("sat 6pm ");
  });

  it("keeps a title typed after the earlier click's words", async () => {
    setup();
    clickSlot("2026-10-16", 9);
    await userEvent.type(input(), "Dentist");
    clickSlot("2026-10-17", 18);
    expect(input()).toHaveValue("sat 6pm Dentist");
  });

  it("puts the words after text the user typed first", async () => {
    setup();
    await userEvent.type(input(), "Dentist");
    clickSlot("2026-10-16", 9);
    expect(input()).toHaveValue("Dentist fri 9am ");
  });

  it("starts over when the line was cleared after the earlier click", async () => {
    setup();
    clickSlot("2026-10-16", 9);
    await userEvent.clear(input());
    clickSlot("2026-10-17", 18);
    expect(input()).toHaveValue("sat 6pm ");
  });

  it("opens an item instead of filling the line when the click is on the item", async () => {
    setup();
    await openItem(/^Deep work/);
    expect(panel()).not.toBeNull();
    expect(input()).toHaveValue("");
  });

  it("does nothing in the month view", async () => {
    setup();
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    expect(document.querySelector(".wk-col")).toBeNull();
    expect(input()).toHaveValue("");
  });
});
