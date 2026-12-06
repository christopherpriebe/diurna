import { fireEvent, screen, waitFor } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ApiError, type Item, type OccurrenceEdited } from "./lib/api";
import { ASIDE, DW, GYM, commitField, field, gymOccurrence, openItem, shows } from "./test/detailPanel";
import { deferred, tick } from "./test/async";
import { createFakeApi } from "./test/fakeApi";
import { emptyGroups } from "./test/todoFixtures";
import { deepWork, edited, makeOccurrence } from "./test/fixtures";
import { mockNarrow, restoreMatchMedia } from "./test/narrow";
import { renderApp } from "./test/renderApp";
import { setupTodoApp } from "./test/todoApp";

afterEach(() => {
  vi.useRealTimers();
  restoreMatchMedia();
});

/** The polite live region the toasts appear in. */
const region = () => document.querySelector(".toast-region[aria-live=polite]") as HTMLElement;

const undoKey = (target: Element = document.body) => fireEvent.keyDown(target, { key: "z", ctrlKey: true });

describe("undo", () => {
  it("undoes with Ctrl+Z, says what was undone in a polite live region and reloads the screen", async () => {
    const undo = vi.fn(async () => ({ id: 3, label: "Add item" }));
    const todoGroups = vi.fn(async () => emptyGroups());
    const api = createFakeApi({ occurrences: [deepWork], overrides: { undo, todoGroups } });
    renderApp({ api });
    await screen.findByRole("button", { name: /^Deep work, Tue/ });
    const loads = { range: api.occurrenceCalls.length, todos: todoGroups.mock.calls.length };

    expect(undoKey()).toBe(false); // handled: the default is prevented
    expect(await screen.findByText("Undid: Add item")).toBeInTheDocument();
    expect(region()).toHaveAttribute("aria-live", "polite");
    expect(region()).toContainElement(screen.getByText("Undid: Add item"));
    expect(undo).toHaveBeenCalledOnce();
    await waitFor(() => expect(api.occurrenceCalls.length).toBeGreaterThan(loads.range));
    await waitFor(() => expect(todoGroups.mock.calls.length).toBeGreaterThan(loads.todos));
  });

  it("undoes from a focused todo checkbox and from a view radio", async () => {
    const undo = vi.fn(async () => ({ id: 3, label: "Tick todo" }));
    setupTodoApp(undefined, { undo });
    const box = await screen.findByRole("checkbox", { name: "Book physio" });
    box.focus();
    expect(undoKey(box)).toBe(false);
    await waitFor(() => expect(undo).toHaveBeenCalledTimes(1));
    await screen.findByText("Undid: Tick todo");
    await tick(); // the first undo is over; a call made while one runs is ignored
    const radio = screen.getByRole("radio", { name: "Month" });
    radio.focus();
    undoKey(radio);
    await waitFor(() => expect(undo).toHaveBeenCalledTimes(2));
  });

  it("also undoes with Meta+Z", async () => {
    const undo = vi.fn(async () => ({ id: 3, label: "Edit item" }));
    renderApp({ api: createFakeApi({ overrides: { undo } }) });
    await userEvent.keyboard("{Meta>}z{/Meta}");
    expect(await screen.findByText("Undid: Edit item")).toBeInTheDocument();
  });

  it("reads the panel's item again", async () => {
    let stored = DW;
    const api = createFakeApi({
      occurrences: [deepWork],
      overrides: {
        getItem: async () => stored,
        undo: async () => {
          stored = { ...DW, title: "Deep work (before)" };
          return { id: 1, label: "Rename item" };
        },
      },
    });
    renderApp({ api });
    await openItem(/^Deep work, Tue/);
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Title" })).toHaveValue("Deep work"));
    undoKey();
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Title" })).toHaveValue("Deep work (before)"));
  });

  it("closes the panel when the undone change removed its item", async () => {
    let stored: typeof DW | null = DW;
    const api = createFakeApi({
      occurrences: [deepWork],
      overrides: {
        getItem: async () => stored,
        undo: async () => {
          stored = null;
          return { id: 1, label: "Add item" };
        },
      },
    });
    renderApp({ api });
    await openItem(/^Deep work, Tue/);
    undoKey();
    await waitFor(() => expect(screen.queryByRole("complementary", { name: "Item details" })).toBeNull());
  });

  it("leaves a text field to its own undo", async () => {
    const undo = vi.fn(async () => null);
    renderApp({ api: createFakeApi({ overrides: { undo } }) });
    const line = screen.getByRole("combobox", { name: "Quick add" });
    await userEvent.click(line);
    expect(undoKey(line)).toBe(true); // not prevented
    await userEvent.keyboard("{Control>}z{/Control}");
    expect(undo).not.toHaveBeenCalled();
    expect(screen.queryByText("Nothing to undo")).toBeNull();
  });

  it("does not undo with Shift (redo)", async () => {
    const undo = vi.fn(async () => null);
    renderApp({ api: createFakeApi({ overrides: { undo } }) });
    fireEvent.keyDown(document.body, { key: "z", ctrlKey: true, shiftKey: true });
    expect(undo).not.toHaveBeenCalled();
  });

  it("says when there is nothing to undo", async () => {
    renderApp({ api: createFakeApi({ overrides: { undo: async () => null } }) });
    undoKey();
    expect(await screen.findByText("Nothing to undo")).toBeInTheDocument();
  });

  it("shows an error toast when a step cannot be undone, and keeps the screen", async () => {
    const message = 'could not undo "Delete todo" (the step was discarded): no such row';
    const { api } = setupTodoApp(undefined, {
      undo: async () => {
        throw new ApiError("undo_failed", message);
      },
    });
    const calls = api.occurrenceCalls.length;
    undoKey();
    const toast = (await screen.findByText(message)).closest(".toast") as HTMLElement;
    expect(toast).toHaveClass("toast-danger");
    expect(toast).toHaveAttribute("role", "alert"); // a failure is announced at once
    expect(region()).toContainElement(toast);
    expect(api.occurrenceCalls.length).toBe(calls);
  });

  it("dismisses the toast after about four seconds", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    renderApp({ api: createFakeApi({ overrides: { undo: async () => ({ id: 1, label: "Add item" }) } }) });
    undoKey();
    await vi.advanceTimersByTimeAsync(0);
    expect(screen.getByText("Undid: Add item")).toBeInTheDocument();
    await vi.advanceTimersByTimeAsync(3900);
    expect(screen.getByText("Undid: Add item")).toBeInTheDocument();
    await vi.advanceTimersByTimeAsync(200);
    expect(screen.queryByText("Undid: Add item")).toBeNull();
  });

  it("waits for a panel action in flight, then undoes and shows the result", async () => {
    const edit = deferred<OccurrenceEdited>();
    const editOccurrence = vi.fn(() => edit.promise);
    const undo = vi.fn(async () => ({ id: 1, label: "Rename item" }));
    const api = createFakeApi({
      occurrences: [deepWork],
      items: [DW],
      overrides: { editOccurrence: editOccurrence, undo },
    });
    renderApp({ api });
    await openItem(/^Deep work, Tue/);
    await shows("Deep work");
    commitField(screen.getByRole("textbox", { name: "Title" }), "Renamed");
    await waitFor(() => expect(editOccurrence).toHaveBeenCalledOnce());
    undoKey();
    await tick();
    expect(undo).not.toHaveBeenCalled(); // the rename has not finished
    edit.resolve(edited("dw"));
    await waitFor(() => expect(undo).toHaveBeenCalledOnce());
    expect(await screen.findByText("Undid: Rename item")).toBeInTheDocument();
  });

  it("holds back panel actions queued while it runs, and runs them after it", async () => {
    const undoing = deferred<{ id: number; label: string }>();
    const order: string[] = [];
    const api = createFakeApi({
      occurrences: [deepWork],
      items: [DW],
      overrides: {
        undo: async () => {
          order.push("undo start");
          const undone = await undoing.promise;
          order.push("undo end");
          return undone;
        },
        editOccurrence: async (id, _date, _scope, edit) => {
          order.push(`edit ${edit.title}`);
          return edited(id);
        },
      },
    });
    renderApp({ api });
    await openItem(/^Deep work, Tue/);
    await shows("Deep work");
    undoKey();
    await waitFor(() => expect(order).toEqual(["undo start"]));
    commitField(screen.getByRole("textbox", { name: "Title" }), "Renamed");
    await tick();
    expect(order).toEqual(["undo start"]); // the rename waits for the undo
    undoing.resolve({ id: 1, label: "Edit item" });
    await waitFor(() => expect(order).toEqual(["undo start", "undo end", "edit Renamed"]));
  });

  it("waits for a sidebar todo write in flight, then undoes", async () => {
    const writing = deferred<void>();
    const undo = vi.fn(async () => ({ id: 2, label: "Tick todo" }));
    const { todos } = setupTodoApp(undefined, { setTodoDone: () => writing.promise, undo });
    await userEvent.click(await screen.findByRole("checkbox", { name: "Book physio" }));
    undoKey();
    await tick();
    expect(undo).not.toHaveBeenCalled(); // the tick has not landed
    writing.resolve();
    await waitFor(() => expect(undo).toHaveBeenCalledOnce());
    expect(todos()).toHaveLength(7);
  });

  it("undoes while the narrow window's todo drawer is open", async () => {
    mockNarrow();
    const undo = vi.fn(async () => ({ id: 2, label: "Tick todo" }));
    const { calls } = setupTodoApp(undefined, { undo });
    await userEvent.click(await screen.findByRole("button", { name: /^Todos/ }));
    await userEvent.click(await screen.findByRole("checkbox", { name: "Book physio" }));
    expect(calls("setTodoDone")).toEqual([["physio", true]]);
    undoKey();
    expect(await screen.findByText("Undid: Tick todo")).toBeInTheDocument();
    expect(undo).toHaveBeenCalledOnce();
  });
});

describe("undo and the panel's selection", () => {
  it("follows a one-off whose day the undone change restored, selecting that day", async () => {
    let stored = { ...DW, date: "2026-10-13" };
    let list = [deepWork];
    const api = createFakeApi({
      occurrences: [],
      overrides: {
        occurrences: async () => list,
        getItem: async () => stored,
        undo: async () => {
          stored = { ...DW, date: "2026-10-22" };
          list = [makeOccurrence("dw", "2026-10-22", [540, 660], { title: "Deep work" })];
          return { id: 1, label: "Move item" };
        },
      },
    });
    renderApp({ api });
    await openItem(/^Deep work, Tue/);
    await shows("Deep work");
    undoKey();
    await waitFor(() => expect(field("Date")).toHaveValue("2026-10-22"));
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("Oct 19 – 25, 2026");
    expect(screen.getByRole("complementary", ASIDE)).toBeInTheDocument();
  });

  it("moves to the first real occurrence when the selected day no longer is one", async () => {
    let stored: Item = { ...GYM, recur: "daily" };
    let list = [makeOccurrence("gym", "2026-10-14", [540, 600], { title: "Gym", recurring: true })];
    const api = createFakeApi({
      occurrences: [],
      overrides: {
        occurrences: async (from, to) => list.filter((o) => o.date >= from && o.date <= to),
        getItem: async () => stored,
        undo: async () => {
          stored = { ...GYM, recur: "weekly" };
          list = ["2026-10-06", "2026-10-13", "2026-10-20"].map((d) =>
            makeOccurrence("gym", d, [540, 600], { title: "Gym", recurring: true }),
          );
          return { id: 1, label: "Change repeat" };
        },
      },
    });
    renderApp({ api });
    await openItem(/^Gym, Wed/);
    await shows("Gym");
    undoKey();
    await waitFor(() => expect(field("Date")).toHaveValue("2026-10-06"));
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("Oct 5 – 11, 2026");
  });

  it("keeps the selection when its day is still an occurrence", async () => {
    let stored = GYM;
    const api = createFakeApi({
      occurrences: [gymOccurrence],
      overrides: {
        getItem: async () => stored,
        undo: async () => {
          stored = { ...GYM, title: "Gym (before)" };
          return { id: 1, label: "Rename item" };
        },
      },
    });
    renderApp({ api });
    await openItem(/^Gym, Tue/);
    await shows("Gym");
    undoKey();
    await shows("Gym (before)");
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("Oct 12 – 18, 2026");
  });

  it("gives focus to the calendar when the item is gone", async () => {
    let stored: typeof DW | null = DW;
    const api = createFakeApi({
      occurrences: [deepWork],
      overrides: {
        getItem: async () => stored,
        undo: async () => {
          stored = null;
          return { id: 1, label: "Add item" };
        },
      },
    });
    renderApp({ api });
    await openItem(/^Deep work, Tue/);
    await shows("Deep work");
    undoKey();
    await waitFor(() => expect(screen.queryByRole("complementary", ASIDE)).toBeNull());
    expect(screen.getByRole("main")).toHaveFocus();
  });

  it("does not touch a panel the user has moved on from while the undo ran", async () => {
    const undoing = deferred<{ id: number; label: string }>();
    const api = createFakeApi({
      occurrences: [deepWork],
      items: [DW],
      overrides: { undo: () => undoing.promise },
    });
    renderApp({ api });
    await openItem(/^Deep work, Tue/);
    await shows("Deep work");
    undoKey();
    await userEvent.keyboard("{Escape}"); // closes the panel while the undo is in flight
    expect(screen.queryByRole("complementary", ASIDE)).toBeNull();
    undoing.resolve({ id: 1, label: "Edit item" });
    await screen.findByText("Undid: Edit item");
    expect(screen.queryByRole("complementary", ASIDE)).toBeNull();
  });
});
