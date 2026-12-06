/**
 * A write by another process (the command line, D106): the backend's
 * `data:changed` event makes the app read what it shows again, as after an
 * undo, and takes the Undo buttons off the toasts.
 */
import { fireEvent, screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { QuickReading } from "./lib/api";
import { DW, openItem, panel, shows, title } from "./test/detailPanel";
import { deferred, tick } from "./test/async";
import { pushedDataEvents } from "./test/dataEvents";
import { createFakeApi } from "./test/fakeApi";
import { deepWork } from "./test/fixtures";
import { renderApp } from "./test/renderApp";
import { emptyGroups } from "./test/todoFixtures";

const input = () => screen.getByRole("combobox", { name: "Quick add" }) as HTMLInputElement;

/** The app on a fake whose panel item is `stored` (null once it is deleted outside). */
function setup(overrides: Parameters<typeof createFakeApi>[0] = {}) {
  const state: { stored: typeof DW | null } = { stored: DW };
  const todoGroups = vi.fn(async () => emptyGroups());
  const getItem = vi.fn(async () => state.stored);
  const api = createFakeApi({
    items: [DW],
    occurrences: [deepWork],
    ...overrides,
    overrides: { todoGroups, getItem, ...overrides.overrides },
  });
  const source = pushedDataEvents();
  return { ...renderApp({ api, dataEvents: source.events }), state, todoGroups, getItem, emit: source.emit };
}

describe("a change from the command line", () => {
  it("reads the occurrences and the todos again", async () => {
    const t = setup();
    await screen.findByRole("button", { name: /^Deep work, Tue/ });
    await waitFor(() => expect(t.todoGroups).toHaveBeenCalled());
    const loads = { range: t.api.occurrenceCalls.length, todos: t.todoGroups.mock.calls.length };

    t.emit({ newest_step: 42 });

    await waitFor(() => expect(t.api.occurrenceCalls.length).toBeGreaterThan(loads.range));
    await waitFor(() => expect(t.todoGroups.mock.calls.length).toBeGreaterThan(loads.todos));
  });

  it("shows the panel's item as it is stored now", async () => {
    const t = setup();
    await openItem(/^Deep work, Tue/);
    await shows("Deep work");
    t.state.stored = { ...DW, title: "Deep work (renamed outside)" };
    t.emit({ newest_step: 7 });
    await shows("Deep work (renamed outside)");
    expect(title()).toBeInTheDocument();
  });

  it("closes the panel when its item was deleted outside", async () => {
    const t = setup();
    await openItem(/^Deep work, Tue/);
    await shows("Deep work");
    t.state.stored = null;
    t.emit({ newest_step: 7 });
    await waitFor(() => expect(panel()).toBeNull());
  });

  it("takes the Undo button off the toasts that offer one", async () => {
    const todo: QuickReading = {
      type_id: "",
      title: "Draft report",
      date: "2026-10-14",
      start_min: 0,
      dur_min: 0,
      todo: { text: "Draft report", due: null, priority: "normal", estimate_min: null },
    };
    const quickAdd = vi.fn(async (_reading: QuickReading) => ({ id: "t1", warnings: [] as string[], undo_step: 9 }));
    const t = setup({ overrides: { parseReadings: async () => [todo], quickAdd } });
    await userEvent.type(input(), "/todo Draft report");
    await waitFor(() => expect(document.querySelector(".cmdline-summary")).toHaveTextContent("Draft report"));
    await userEvent.keyboard("{Enter}");
    const toast = (await screen.findByText("Added to the inbox: Draft report")).closest(".toast") as HTMLElement;
    expect(within(toast).getByRole("button", { name: /^Undo:/ })).toBeInTheDocument();

    t.emit({ newest_step: 10 });

    await waitFor(() => expect(screen.queryByRole("button", { name: /^Undo:/ })).toBeNull());
    expect(screen.getByText("Added to the inbox: Draft report")).toBeInTheDocument();
  });

  it("says an undo of the step it made came from the command line, and only that step", async () => {
    const undo = vi
      .fn()
      .mockResolvedValueOnce({ id: 11, label: "Edit item" })
      .mockResolvedValueOnce({ id: 10, label: "Add todo" });
    const t = setup({ overrides: { undo } });
    await screen.findByRole("button", { name: /^Deep work, Tue/ });
    t.emit({ newest_step: 10 });

    fireEvent.keyDown(document.body, { key: "z", ctrlKey: true });
    expect(await screen.findByText("Undid: Edit item")).toBeInTheDocument();
    // The next undo reverts the one the command line made.
    await waitFor(() => expect(undo).toHaveBeenCalledTimes(1));
    await tick(); // the first undo is over; a call made while one runs is ignored
    fireEvent.keyDown(document.body, { key: "z", ctrlKey: true });
    expect(await screen.findByText("Undid: Add todo (from the command line)")).toBeInTheDocument();
  });
});

describe("an outside change that arrives while the user's own write is in flight", () => {
  it("is read after the write, and the panel does not call the user's own rename an outside change", async () => {
    const write = deferred<{ item_id: string; date: string; undo_step: number | null }>();
    const editOccurrence = vi.fn(() => write.promise);
    const t = setup({ overrides: { editOccurrence: editOccurrence as never } });
    await openItem(/^Deep work, Tue/);
    await shows("Deep work");
    await userEvent.clear(title());
    await userEvent.type(title(), "Writing{Enter}");
    await waitFor(() => expect(editOccurrence).toHaveBeenCalled());
    const loads = t.api.occurrenceCalls.length;
    const reads = t.getItem.mock.calls.length;

    // The command line commits while the app's write is still pending.
    t.emit({ newest_step: 8 });
    await tick(60);
    expect(t.api.occurrenceCalls.length).toBe(loads);
    expect(t.getItem.mock.calls.length).toBe(reads);

    t.state.stored = { ...DW, title: "Writing" };
    write.resolve({ item_id: "dw", date: "2026-10-13", undo_step: 9 });
    await waitFor(() => expect(t.api.occurrenceCalls.length).toBeGreaterThan(loads));
    await shows("Writing");
    await tick(60);
    expect(screen.queryByText(/outside Diurna/)).toBeNull();
  });
});

describe("when the panel's item is changed or deleted outside (D109)", () => {
  /** Open the panel on Deep work. */
  async function openPanel() {
    const t = setup();
    await openItem(/^Deep work, Tue/);
    await shows("Deep work");
    return t;
  }

  it("says in a polite toast that it was deleted", async () => {
    const t = await openPanel();
    t.state.stored = null;
    t.emit({ newest_step: 7 });
    await waitFor(() => expect(panel()).toBeNull());
    const toast = (await screen.findByText("Deep work was deleted outside Diurna")).closest(".toast");
    expect(toast).not.toHaveAttribute("role", "alert");
    expect(toast?.closest(".toast-region")).toHaveAttribute("aria-live", "polite");
  });

  it("says in a polite toast that it was changed, and keeps the panel open", async () => {
    const t = await openPanel();
    t.state.stored = { ...DW, title: "Deep work 2" };
    t.emit({ newest_step: 7 });
    await shows("Deep work 2");
    expect(await screen.findByText("Deep work 2 was changed outside Diurna")).toBeInTheDocument();
  });

  it("says nothing when nothing of the item changed", async () => {
    const t = await openPanel();
    t.emit({ newest_step: 7 });
    await waitFor(() => expect(t.getItem.mock.calls.length).toBeGreaterThan(2));
    expect(screen.queryByText(/outside Diurna/)).toBeNull();
  });

  it("moves focus to the calendar when it was in the panel", async () => {
    const t = await openPanel();
    title().focus();
    t.state.stored = null;
    t.emit({ newest_step: 7 });
    await waitFor(() => expect(panel()).toBeNull());
    await waitFor(() => expect(document.querySelector("main")).toHaveFocus());
  });

  it("moves focus to the calendar when it was on the gone item's box or on nothing", async () => {
    const t = await openPanel();
    (screen.getByRole("button", { name: /^Deep work, Tue/ }) as HTMLElement).focus();
    t.state.stored = null;
    t.emit({ newest_step: 7 });
    await waitFor(() => expect(panel()).toBeNull());
    await waitFor(() => expect(document.querySelector("main")).toHaveFocus());
  });

  it("leaves focus in the command line, and what is typed there, alone", async () => {
    const t = await openPanel();
    await userEvent.click(input());
    await userEvent.keyboard("lunch with Sam");
    t.state.stored = null;
    t.emit({ newest_step: 7 });
    await waitFor(() => expect(panel()).toBeNull());
    await screen.findByText("Deep work was deleted outside Diurna");
    expect(input()).toHaveFocus();
    expect(input()).toHaveValue("lunch with Sam");
  });

  it("leaves focus where it is in the Settings screen", async () => {
    const t = await openPanel();
    fireEvent.keyDown(document.body, { key: ",", ctrlKey: true });
    const nav = await screen.findByRole("navigation", { name: "Settings sections" });
    const focused = document.activeElement;
    expect(nav).toContainElement(focused as HTMLElement);
    t.state.stored = null;
    t.emit({ newest_step: 7 });
    await screen.findByText("Deep work was deleted outside Diurna");
    expect(document.activeElement).toBe(focused);
  });

  it("leaves focus in the search palette alone", async () => {
    const t = await openPanel();
    fireEvent.keyDown(document.body, { key: "k", ctrlKey: true });
    const box = await screen.findByRole("combobox", { name: /search/i });
    box.focus();
    t.state.stored = null;
    t.emit({ newest_step: 7 });
    await screen.findByText("Deep work was deleted outside Diurna");
    expect(box).toHaveFocus();
  });
});
