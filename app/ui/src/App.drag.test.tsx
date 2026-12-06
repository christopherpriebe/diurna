import { fireEvent, screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Api, Item, Occurrence } from "./lib/api";
import { DW, GYM, field, gymOccurrence, openItem, panel, shows, title } from "./test/detailPanel";
import { createFakeApi } from "./test/fakeApi";
import { makeItem, makeOccurrence } from "./test/fixtures";
import { renderApp } from "./test/renderApp";

/** Pixels per hour of the default grid: 15 minutes are 9px. */
const H = 36;
const QUARTER = H / 4;

/** The occurrence a stored one-off item draws. */
const occurrenceOf = (item: Item): Occurrence =>
  makeOccurrence(item.id, item.date, [item.start_min, item.start_min + item.dur_min], { title: item.title, recurring: item.recur !== null });

/**
 * An api that remembers what the drops change: `editOccurrence` writes the edit into the stored item (a This-day edit of a series
 * makes a one-off copy) and, given a new date, moves it there; each recorded change gets the next undo step.
 */
function setup(options: { items?: Item[]; overrides?: Partial<Api> } = {}) {
  const items = (options.items ?? [DW, GYM]).map((i) => ({ ...i }));
  let step = 0;
  const editOccurrence = vi.fn(async (id: string, date: string, _scope: string, edit: { start_min?: number | null; dur_min?: number | null }, newDate?: string) => {
    const item = items.find((i) => i.id === id) as Item;
    const target = item.recur ? { ...item, id: `${id}-copy`, recur: null, date, detached_from: { series_id: id, date } } : item;
    if (target !== item) items.push(target);
    if (edit.start_min != null) target.start_min = edit.start_min;
    if (edit.dur_min != null) target.dur_min = edit.dur_min;
    if (newDate) target.date = newDate;
    return { item_id: target.id, undo_step: ++step };
  });
  const undoStep = vi.fn(async () => ({ id: 1, label: "Edit item" }));
  const api = createFakeApi({
    items,
    overrides: {
      occurrences: async () => items.map((i) => (i.id === "gym" ? gymOccurrence : occurrenceOf(i))),
      getItem: async (id) => {
        const found = items.find((i) => i.id === id);
        return found ? { ...found } : null;
      },
      editOccurrence,
      undoStep,
      ...options.overrides,
    },
  });
  return { ...renderApp({ api }), api, items, editOccurrence, undoStep };
}

const box = (name: RegExp) => screen.getByRole("button", { name });
const preview = () => screen.queryByTestId("drag-preview");

/** A pointer event's position. jsdom has no layout, so a column's rectangle is given and only distances matter vertically. */
const at = (x: number, y: number) => ({ clientX: x, clientY: y, pointerId: 1, button: 0, buttons: 1 });

/** Give the seven day columns a width (100px each, Monday first), so a pointer's x says which one it is over. */
function layOutColumns() {
  document.querySelectorAll<HTMLElement>(".wk-col").forEach((col, i) => {
    col.getBoundingClientRect = () => ({ top: 0, bottom: 900, left: i * 100, right: i * 100 + 100, width: 100, height: 900, x: i * 100, y: 0, toJSON: () => ({}) });
  });
}

/** Press `target`, move to `(x, y)` and release there; the arguments after are the pointer's start. */
function drag(target: Element, to: { x: number; y: number }, from = { x: 150, y: 400 }) {
  fireEvent.pointerDown(target, at(from.x, from.y));
  fireEvent.pointerMove(target, at(to.x, to.y));
  const here = preview();
  fireEvent.pointerUp(target, at(to.x, to.y));
  return here;
}

describe("dragging an item on the grid", () => {
  it("moves the item: the vertical distance is the new start, snapped to 15 minutes, and nothing is sent until the drop", async () => {
    const { editOccurrence } = setup();
    const deepWork = await screen.findByRole("button", { name: /^Deep work/ });
    fireEvent.pointerDown(deepWork, at(150, 400));
    fireEvent.pointerMove(deepWork, at(150, 400 + 2 * QUARTER + 2));
    expect(preview()).toHaveTextContent("Deep work");
    expect(preview()).toHaveTextContent("9:30–11:30am");
    expect(editOccurrence).not.toHaveBeenCalled();
    fireEvent.pointerUp(deepWork, at(150, 400 + 2 * QUARTER + 2));
    await waitFor(() => expect(editOccurrence).toHaveBeenCalledWith("dw", "2026-10-13", "this", { start_min: 570 }));
    expect(editOccurrence).toHaveBeenCalledOnce();
    expect(await screen.findByText("Moved Deep work to 9:30am")).toBeInTheDocument();
    await screen.findByRole("button", { name: /^Deep work, Tue.*9:30/ });
    await waitFor(() => expect(preview()).toBeNull());
  });

  it("shows the item at its new place while the pointer is down and the original faint", async () => {
    setup();
    const deepWork = await screen.findByRole("button", { name: /^Deep work/ });
    fireEvent.pointerDown(deepWork, at(150, 400));
    expect(preview()).toBeNull(); // a press alone shows nothing
    fireEvent.pointerMove(deepWork, at(150, 400 - 4 * QUARTER));
    expect(preview()).toHaveTextContent("8–10am");
    expect(preview()).toHaveAttribute("data-kind", "move");
    expect(deepWork).toHaveClass("wk-item--dragging");
    expect(preview()?.style.top).toBe(`${(540 - 60) * (H / 60)}px`);
    fireEvent.pointerUp(deepWork, at(150, 400 - 4 * QUARTER));
  });

  it("changes the end when the bottom edge is dragged, in 15 minute steps", async () => {
    const { editOccurrence } = setup();
    const deepWork = await screen.findByRole("button", { name: /^Deep work/ });
    const handle = within(deepWork).getByTestId("resize-handle");
    fireEvent.pointerDown(handle, at(150, 400));
    fireEvent.pointerMove(handle, at(150, 400 + QUARTER));
    expect(preview()).toHaveAttribute("data-kind", "resize");
    expect(preview()).toHaveTextContent("9–11:15am");
    fireEvent.pointerUp(handle, at(150, 400 + QUARTER));
    await waitFor(() => expect(editOccurrence).toHaveBeenCalledWith("dw", "2026-10-13", "this", { dur_min: 135 }));
    expect(await screen.findByText("Resized Deep work to 2h 15m")).toBeInTheDocument();
  });

  it("never makes an item shorter than 15 minutes", async () => {
    const { editOccurrence } = setup();
    const deepWork = await screen.findByRole("button", { name: /^Deep work/ });
    const handle = within(deepWork).getByTestId("resize-handle");
    drag(handle, { x: 150, y: 400 - 100 * H });
    await waitFor(() => expect(editOccurrence).toHaveBeenCalledWith("dw", "2026-10-13", "this", { dur_min: 15 }));
    expect(await screen.findByText("Resized Deep work to 15m")).toBeInTheDocument();
  });

  describe("resizing from the top edge", () => {
    const topHandle = (name: RegExp) => within(box(name)).getByTestId("resize-top-handle");

    it("changes the start and keeps the end: one call with both, announced with the new times", async () => {
      const { editOccurrence } = setup();
      await screen.findByRole("button", { name: /^Deep work/ });
      const handle = topHandle(/^Deep work/);
      fireEvent.pointerDown(handle, at(150, 400));
      fireEvent.pointerMove(handle, at(150, 400 - QUARTER));
      expect(preview()).toHaveAttribute("data-kind", "resize-start");
      expect(preview()).toHaveTextContent("8:45–11am");
      expect(editOccurrence).not.toHaveBeenCalled(); // nothing is sent until the drop
      fireEvent.pointerUp(handle, at(150, 400 - QUARTER));
      await waitFor(() => expect(editOccurrence).toHaveBeenCalledWith("dw", "2026-10-13", "this", { start_min: 525, dur_min: 135 }));
      expect(editOccurrence).toHaveBeenCalledOnce();
      expect(await screen.findByText("Resized Deep work to 8:45–11am")).toBeInTheDocument();
      await screen.findByRole("button", { name: /^Deep work, Tue.*8:45/ });
      await waitFor(() => expect(preview()).toBeNull());
    });

    it("shortens the item from the top, snapped to 15 minutes", async () => {
      const { editOccurrence } = setup();
      await screen.findByRole("button", { name: /^Deep work/ });
      drag(topHandle(/^Deep work/), { x: 150, y: 400 + 2 * QUARTER + 2 });
      await waitFor(() => expect(editOccurrence).toHaveBeenCalledWith("dw", "2026-10-13", "this", { start_min: 570, dur_min: 90 }));
      expect(await screen.findByText("Resized Deep work to 9:30–11am")).toBeInTheDocument();
    });

    it("never makes an item shorter than 15 minutes: the start stops a quarter hour before the end", async () => {
      const { editOccurrence } = setup();
      await screen.findByRole("button", { name: /^Deep work/ });
      drag(topHandle(/^Deep work/), { x: 150, y: 400 + 100 * H });
      await waitFor(() => expect(editOccurrence).toHaveBeenCalledWith("dw", "2026-10-13", "this", { start_min: 645, dur_min: 15 }));
      expect(await screen.findByText("Resized Deep work to 10:45–11am")).toBeInTheDocument();
    });

    it("does not take the start across midnight: the end stays and the item grows to the first minute of the day", async () => {
      const { editOccurrence } = setup({ items: [makeItem("dw", { title: "Deep work", start_min: 30, dur_min: 60 })] });
      await screen.findByRole("button", { name: /^Deep work/ });
      drag(topHandle(/^Deep work/), { x: 150, y: 400 - 10 * H });
      await waitFor(() => expect(editOccurrence).toHaveBeenCalledWith("dw", "2026-10-13", "this", { start_min: 0, dur_min: 90 }));
      expect(await screen.findByText("Resized Deep work to 12–1:30am")).toBeInTheDocument();
    });

    it("sends nothing and says nothing when the start comes back to where it was", async () => {
      const { editOccurrence } = setup();
      await screen.findByRole("button", { name: /^Deep work/ });
      const handle = topHandle(/^Deep work/);
      fireEvent.pointerDown(handle, at(150, 400));
      fireEvent.pointerMove(handle, at(150, 400 - 3 * QUARTER));
      fireEvent.pointerMove(handle, at(150, 401));
      fireEvent.pointerUp(handle, at(150, 401));
      expect(preview()).toBeNull();
      expect(editOccurrence).not.toHaveBeenCalled();
      expect(screen.queryByText(/^Resized/)).toBeNull();
    });

    it("offers Undo on the toast, which reverts exactly the step the call returned", async () => {
      const { undoStep, editOccurrence } = setup();
      await screen.findByRole("button", { name: /^Deep work/ });
      drag(topHandle(/^Deep work/), { x: 150, y: 400 - QUARTER });
      const message = await screen.findByText("Resized Deep work to 8:45–11am");
      const returned = (await editOccurrence.mock.results[0]?.value) as { undo_step: number };
      await userEvent.click(within(message.closest(".toast") as HTMLElement).getByRole("button", { name: /^Undo:/ }));
      await waitFor(() => expect(undoStep).toHaveBeenCalledWith(returned.undo_step));
      expect(await screen.findByText("Undid: Edit item")).toBeInTheDocument();
    });

    it("makes a series occurrence a one-off copy, and the panel that showed it follows the copy", async () => {
      const { editOccurrence } = setup();
      await openItem(/^Gym/);
      await shows("Gym");
      drag(topHandle(/^Gym/), { x: 150, y: 400 - 2 * QUARTER });
      await waitFor(() => expect(editOccurrence).toHaveBeenCalledWith("gym", "2026-10-13", "this", { start_min: 510, dur_min: 90 }));
      await waitFor(() => expect(field("Start")).toHaveValue("08:30"));
      expect(field("End")).toHaveValue("10:00");
      await screen.findByText("Changed from its repeating series.");
    });

    it("leaves a panel alone that was pointed at another item while the drop was on its way", async () => {
      let finish: (value: { item_id: string; undo_step: number }) => void = () => {};
      setup({ overrides: { editOccurrence: () => new Promise((resolve) => (finish = resolve)) } });
      await openItem(/^Gym/);
      await shows("Gym");
      drag(topHandle(/^Gym/), { x: 150, y: 400 - 2 * QUARTER });
      await waitFor(() => expect(preview()).toHaveClass("wk-drag--settling"));
      await userEvent.click(await screen.findByRole("button", { name: /^Deep work/ }));
      await shows("Deep work");
      finish({ item_id: "gym", undo_step: 1 });
      await screen.findByText("Resized Gym to 8:30–10am");
      expect(title()).toHaveValue("Deep work");
    });

    it("keeps the preview until the reloaded calendar has landed", async () => {
      const reload: { answer: ((list: Occurrence[]) => void) | null } = { answer: null };
      let held = false;
      const { editOccurrence } = setup({
        overrides: {
          occurrences: () => (held ? new Promise<Occurrence[]>((resolve) => (reload.answer = resolve)) : Promise.resolve([occurrenceOf(DW), gymOccurrence])),
        },
      });
      await screen.findByRole("button", { name: /^Deep work/ });
      held = true;
      drag(topHandle(/^Deep work/), { x: 150, y: 400 - QUARTER });
      await waitFor(() => expect(editOccurrence).toHaveBeenCalled());
      await waitFor(() => expect(reload.answer).not.toBeNull());
      await screen.findByText("Resized Deep work to 8:45–11am");
      expect(preview()).toHaveTextContent("8:45–11am");
      reload.answer?.([occurrenceOf({ ...DW, start_min: 525, dur_min: 135 }), gymOccurrence]);
      await screen.findByRole("button", { name: /^Deep work, Tue.*8:45/ });
      await waitFor(() => expect(preview()).toBeNull());
    });

    it("cancels with Escape: nothing is sent, and the panel behind stays open", async () => {
      const { editOccurrence } = setup();
      await openItem(/^Gym/);
      await shows("Gym");
      const handle = topHandle(/^Deep work/);
      fireEvent.pointerDown(handle, at(150, 400));
      fireEvent.pointerMove(handle, at(150, 400 - 4 * QUARTER));
      expect(preview()).not.toBeNull();
      fireEvent.keyDown(document.body, { key: "Escape" });
      expect(preview()).toBeNull();
      fireEvent.pointerUp(handle, at(150, 400 - 4 * QUARTER));
      expect(editOccurrence).not.toHaveBeenCalled();
      expect(panel()).not.toBeNull();
      expect(title()).toHaveValue("Gym");
    });

    it("does not hear the global shortcuts while it is on: Delete deletes nothing, and the drop lands where it was shown", async () => {
      const deleteItem = vi.fn(async () => ({ undo_step: 7 }));
      const { editOccurrence } = setup({ overrides: { deleteItem } });
      await openItem(/^Deep work/);
      await shows("Deep work");
      const handle = topHandle(/^Deep work/);
      fireEvent.pointerDown(handle, at(150, 400));
      fireEvent.pointerMove(handle, at(150, 400 - QUARTER));
      fireEvent.keyDown(document.body, { key: "Delete" });
      fireEvent.pointerUp(handle, at(150, 400 - QUARTER));
      await waitFor(() => expect(editOccurrence).toHaveBeenCalledWith("dw", "2026-10-13", "this", { start_min: 525, dur_min: 135 }));
      expect(deleteItem).not.toHaveBeenCalled();
      expect(panel()).not.toBeNull();
    });
  });

  it("does not take an item across midnight", async () => {
    const { editOccurrence } = setup({ items: [makeItem("dw", { title: "Deep work", start_min: 1380, dur_min: 30 })] });
    const deepWork = await screen.findByRole("button", { name: /^Deep work/ });
    drag(deepWork, { x: 150, y: 400 + 10 * H });
    await waitFor(() => expect(editOccurrence).toHaveBeenCalledWith("dw", "2026-10-13", "this", { start_min: 1425 }));
  });

  it("moves to another day when the pointer is over another column: one call, with the new date", async () => {
    const { editOccurrence } = setup();
    const deepWork = await screen.findByRole("button", { name: /^Deep work/ });
    layOutColumns();
    fireEvent.pointerDown(deepWork, at(150, 400));
    fireEvent.pointerMove(deepWork, at(350, 400));
    const here = preview();
    expect(here?.closest(".wk-col")).toHaveAttribute("data-date", "2026-10-15");
    expect(here).toHaveTextContent("9–11am");
    fireEvent.pointerUp(deepWork, at(350, 400));
    await waitFor(() => expect(editOccurrence).toHaveBeenCalledWith("dw", "2026-10-13", "this", {}, "2026-10-15")); // the time did not change
    expect(editOccurrence).toHaveBeenCalledTimes(1);
    expect(await screen.findByText("Moved Deep work to Thu 9am")).toBeInTheDocument();
  });

  it("moves day and time together in one call", async () => {
    const { editOccurrence } = setup();
    const deepWork = await screen.findByRole("button", { name: /^Deep work/ });
    layOutColumns();
    drag(deepWork, { x: 50, y: 400 + 4 * QUARTER });
    await waitFor(() => expect(editOccurrence).toHaveBeenCalledWith("dw", "2026-10-13", "this", { start_min: 600 }, "2026-10-12"));
    expect(editOccurrence).toHaveBeenCalledTimes(1);
    expect(await screen.findByText("Moved Deep work to Mon 10am")).toBeInTheDocument();
  });

  it("offers Undo on the toast of a move to another day, which reverts the step the call returned", async () => {
    const { undoStep, editOccurrence } = setup();
    const deepWork = await screen.findByRole("button", { name: /^Deep work/ });
    layOutColumns();
    drag(deepWork, { x: 350, y: 400 + 2 * QUARTER });
    const message = await screen.findByText("Moved Deep work to Thu 9:30am");
    const returned = (await editOccurrence.mock.results[0]?.value) as { undo_step: number };
    expect(returned.undo_step).toBe(1);
    await userEvent.click(within(message.closest(".toast") as HTMLElement).getByRole("button", { name: /^Undo:/ }));
    await waitFor(() => expect(undoStep).toHaveBeenCalledWith(returned.undo_step));
  });

  it("offers Undo on the toast, which reverts exactly that change", async () => {
    const { undoStep } = setup();
    const deepWork = await screen.findByRole("button", { name: /^Deep work/ });
    drag(deepWork, { x: 150, y: 400 + 2 * QUARTER });
    const message = await screen.findByText("Moved Deep work to 9:30am");
    await userEvent.click(within(message.closest(".toast") as HTMLElement).getByRole("button", { name: /^Undo:/ }));
    await waitFor(() => expect(undoStep).toHaveBeenCalledWith(1));
    expect(await screen.findByText("Undid: Edit item")).toBeInTheDocument();
  });

  it("makes a series occurrence a one-off copy, and the panel that showed it follows the copy", async () => {
    const { editOccurrence } = setup();
    await openItem(/^Gym/);
    await shows("Gym");
    const gym = box(/^Gym/);
    drag(gym, { x: 150, y: 400 + 2 * QUARTER });
    await waitFor(() => expect(editOccurrence).toHaveBeenCalledWith("gym", "2026-10-13", "this", { start_min: 570 }));
    await waitFor(() => expect(field("Start")).toHaveValue("09:30"));
    await screen.findByText("Changed from its repeating series.");
  });

  it("moves the plan only: an item with an actual keeps what was logged", async () => {
    const withActual = { ...occurrenceOf(DW), actual: { start: 545, end: 650 } };
    const { editOccurrence } = setup({ overrides: { occurrences: async () => [withActual] } });
    const deepWork = await screen.findByRole("button", { name: /^Deep work/ });
    drag(deepWork, { x: 150, y: 400 + QUARTER });
    await waitFor(() => expect(editOccurrence).toHaveBeenCalledWith("dw", "2026-10-13", "this", { start_min: 555 }));
  });

  it("does not open the panel for another item, and leaves the one that is open as it is", async () => {
    setup();
    await openItem(/^Gym/);
    await shows("Gym");
    drag(await screen.findByRole("button", { name: /^Deep work/ }), { x: 150, y: 400 + QUARTER });
    await screen.findByText("Moved Deep work to 9:15am");
    expect(field("Start")).toHaveValue("09:00");
    expect(title()).toHaveValue("Gym");
  });

  it("leaves a panel alone that was pointed at another item while the drop was on its way", async () => {
    let finish: (value: { item_id: string; undo_step: number }) => void = () => {};
    setup({ overrides: { editOccurrence: () => new Promise((resolve) => (finish = resolve)) } });
    await openItem(/^Gym/);
    await shows("Gym");
    drag(box(/^Gym/), { x: 150, y: 400 + 2 * QUARTER }); // the call is on its way
    await waitFor(() => expect(preview()).toHaveClass("wk-drag--settling"));
    await userEvent.click(await screen.findByRole("button", { name: /^Deep work/ }));
    await shows("Deep work");
    finish({ item_id: "gym", undo_step: 1 });
    await screen.findByText("Moved Gym to 9:30am");
    expect(title()).toHaveValue("Deep work"); // the drop did not take the panel back to Gym
    expect(field("Start")).toHaveValue("09:00");
  });

  it("follows the occurrence when the panel is still on it as the drop lands, even if it was opened during the call", async () => {
    let finish: (value: { item_id: string; undo_step: number }) => void = () => {};
    setup({ overrides: { editOccurrence: () => new Promise((resolve) => (finish = resolve)) } });
    const deepWork = await screen.findByRole("button", { name: /^Deep work/ });
    drag(deepWork, { x: 150, y: 400 + 2 * QUARTER });
    await userEvent.click(await screen.findByRole("button", { name: /^Deep work/ }));
    await shows("Deep work");
    finish({ item_id: "dw", undo_step: 1 });
    await screen.findByText("Moved Deep work to 9:30am");
    expect(title()).toHaveValue("Deep work");
  });

  it("keeps the preview until the reloaded calendar has landed, so the box does not flash back to its old place", async () => {
    const reload: { answer: ((list: Occurrence[]) => void) | null } = { answer: null };
    let held = false;
    const moved: Item = { ...DW, start_min: 570 };
    const { editOccurrence } = setup({
      overrides: {
        occurrences: () => (held ? new Promise<Occurrence[]>((resolve) => (reload.answer = resolve)) : Promise.resolve([occurrenceOf(DW), gymOccurrence])),
      },
    });
    const deepWork = await screen.findByRole("button", { name: /^Deep work/ });
    held = true; // the next load (the one after the drop) is slow
    drag(deepWork, { x: 150, y: 400 + 2 * QUARTER });
    await waitFor(() => expect(editOccurrence).toHaveBeenCalled());
    await waitFor(() => expect(reload.answer).not.toBeNull());
    await screen.findByText("Moved Deep work to 9:30am");
    expect(preview()).not.toBeNull(); // the data is not here yet: the box must not show 9am again
    expect(preview()).toHaveTextContent("9:30–11:30am");
    reload.answer?.([occurrenceOf(moved), gymOccurrence]);
    await screen.findByRole("button", { name: /^Deep work, Tue.*9:30/ });
    await waitFor(() => expect(preview()).toBeNull());
  });

  it("takes the Undo button off the toast once a silent edit in the panel has recorded a newer step", async () => {
    const { editOccurrence } = setup();
    const deepWork = await screen.findByRole("button", { name: /^Deep work/ });
    drag(deepWork, { x: 150, y: 400 + 2 * QUARTER });
    const message = await screen.findByText("Moved Deep work to 9:30am");
    expect(within(message.closest(".toast") as HTMLElement).getByRole("button", { name: /^Undo:/ })).toBeInTheDocument();
    await openItem(/^Gym/);
    await shows("Gym");
    await userEvent.type(title(), " (late){Enter}");
    await waitFor(() => expect(editOccurrence).toHaveBeenCalledTimes(2)); // the drag, then the rename (a field, silent)
    await waitFor(() => expect(screen.queryByRole("button", { name: /^Undo:/ })).toBeNull());
    expect(screen.getByText("Moved Deep work to 9:30am")).toBeInTheDocument(); // the message stays; only the button that could be refused goes
  });

  it("keeps the Undo button of the change a panel action announced itself", async () => {
    setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    fireEvent.keyDown(document.body, { key: "ArrowDown", altKey: true });
    const message = await screen.findByText("Moved Deep work to 9:15am");
    expect(within(message.closest(".toast") as HTMLElement).getByRole("button", { name: /^Undo:/ })).toBeInTheDocument();
  });

  it("does nothing for a drop at the original place", async () => {
    const { editOccurrence } = setup();
    const deepWork = await screen.findByRole("button", { name: /^Deep work/ });
    fireEvent.pointerDown(deepWork, at(150, 400));
    fireEvent.pointerMove(deepWork, at(150, 400 + 6 * QUARTER));
    fireEvent.pointerMove(deepWork, at(150, 401));
    fireEvent.pointerUp(deepWork, at(150, 401));
    expect(preview()).toBeNull();
    expect(editOccurrence).not.toHaveBeenCalled();
    expect(screen.queryByText(/^Moved/)).toBeNull();
  });

  it("cancels with Escape: nothing is sent, the panel stays closed, and an open one stays open", async () => {
    const { editOccurrence } = setup();
    await openItem(/^Gym/);
    await shows("Gym");
    const deepWork = await screen.findByRole("button", { name: /^Deep work/ });
    fireEvent.pointerDown(deepWork, at(150, 400));
    fireEvent.pointerMove(deepWork, at(150, 400 + 4 * QUARTER));
    expect(preview()).not.toBeNull();
    fireEvent.keyDown(document.body, { key: "Escape" });
    expect(preview()).toBeNull();
    fireEvent.pointerUp(deepWork, at(150, 400 + 4 * QUARTER));
    fireEvent.click(deepWork);
    expect(editOccurrence).not.toHaveBeenCalled();
    expect(panel()).not.toBeNull(); // Escape went to the drag, not to the panel
    expect(title()).toHaveValue("Gym"); // and the click that ended the drag did not open Deep work
  });

  describe("the global shortcuts are not heard while a drag is on", () => {
    afterEach(() => localStorage.clear()); // the zoom is kept there
    const hour = () => document.querySelector<HTMLElement>(".wk")?.style.getPropertyValue("--wk-hour");

    it("= does not change the zoom under the pointer, so the drop lands where the preview was", async () => {
      const { editOccurrence } = setup();
      const deepWork = await screen.findByRole("button", { name: /^Deep work/ });
      fireEvent.pointerDown(deepWork, at(150, 400));
      fireEvent.pointerMove(deepWork, at(150, 400 + 2 * QUARTER));
      expect(fireEvent.keyDown(document.body, { key: "=" })).toBe(false); // its default is prevented
      expect(hour()).toBe(`${H}px`);
      expect(preview()).toHaveTextContent("9:30–11:30am");
      fireEvent.pointerUp(deepWork, at(150, 400 + 2 * QUARTER));
      await waitFor(() => expect(editOccurrence).toHaveBeenCalledWith("dw", "2026-10-13", "this", { start_min: 570 }));
    });

    it("an arrow does not change the week, so the drop does not move the item a week away", async () => {
      const { editOccurrence } = setup();
      const heading = screen.getByRole("heading", { level: 1 }).textContent;
      const deepWork = await screen.findByRole("button", { name: /^Deep work/ });
      fireEvent.pointerDown(deepWork, at(150, 400));
      fireEvent.pointerMove(deepWork, at(150, 400 + 2 * QUARTER));
      fireEvent.keyDown(document.body, { key: "ArrowRight" });
      expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent(heading ?? "");
      fireEvent.pointerUp(deepWork, at(150, 400 + 2 * QUARTER));
      await waitFor(() => expect(editOccurrence).toHaveBeenCalledWith("dw", "2026-10-13", "this", { start_min: 570 }));
      expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent(heading ?? "");
    });

    it("Delete does not delete the item that is being dragged", async () => {
      const deleteItem = vi.fn(async () => ({ undo_step: 7 }));
      const { editOccurrence } = setup({ overrides: { deleteItem } });
      await openItem(/^Deep work/);
      await shows("Deep work");
      const deepWork = box(/^Deep work/);
      fireEvent.pointerDown(deepWork, at(150, 400));
      fireEvent.pointerMove(deepWork, at(150, 400 + 2 * QUARTER));
      fireEvent.keyDown(document.body, { key: "Delete" });
      fireEvent.keyDown(document.body, { key: "Backspace" });
      fireEvent.pointerUp(deepWork, at(150, 400 + 2 * QUARTER));
      await waitFor(() => expect(editOccurrence).toHaveBeenCalled());
      await screen.findByText("Moved Deep work to 9:30am");
      expect(deleteItem).not.toHaveBeenCalled();
      expect(panel()).not.toBeNull();
    });

    it("a zoom from the toolbar's buttons cancels the drag", async () => {
      const { editOccurrence } = setup();
      const deepWork = await screen.findByRole("button", { name: /^Deep work/ });
      fireEvent.pointerDown(deepWork, at(150, 400));
      fireEvent.pointerMove(deepWork, at(150, 400 + 2 * QUARTER));
      fireEvent.click(screen.getByRole("button", { name: "Zoom in" }));
      expect(preview()).toBeNull();
      fireEvent.pointerUp(deepWork, at(150, 400 + 2 * QUARTER));
      expect(editOccurrence).not.toHaveBeenCalled();
    });
  });

  it("a press that moves less than 4px is a click: it selects and sends nothing", async () => {
    const { editOccurrence } = setup();
    const deepWork = await screen.findByRole("button", { name: /^Deep work/ });
    fireEvent.pointerDown(deepWork, at(150, 400));
    fireEvent.pointerMove(deepWork, at(152, 402));
    expect(preview()).toBeNull();
    fireEvent.pointerUp(deepWork, at(152, 402));
    fireEvent.click(deepWork);
    await shows("Deep work");
    expect(editOccurrence).not.toHaveBeenCalled();
  });

  it("a real click with the mouse still opens the item", async () => {
    setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
  });

  it("the click that ends a drag does not open the item", async () => {
    setup();
    const deepWork = await screen.findByRole("button", { name: /^Deep work/ });
    drag(deepWork, { x: 150, y: 400 + 2 * QUARTER });
    fireEvent.click(deepWork);
    await screen.findByText("Moved Deep work to 9:30am");
    expect(panel()).toBeNull();
  });

  it("a click on an empty part of the column still fills the command line", async () => {
    setup();
    const col = document.querySelector<HTMLElement>('.wk-col[data-date="2026-10-14"]') as HTMLElement;
    fireEvent.pointerDown(col, at(250, 540));
    fireEvent.pointerUp(col, at(250, 540));
    fireEvent.click(col, { clientY: 15.5 * H });
    expect(screen.getByRole("combobox", { name: "Quick add" })).toHaveValue("today 3:30pm ");
  });

  it("shows a refusal as a toast and puts the box back", async () => {
    setup({ overrides: { editOccurrence: async () => Promise.reject(new Error("no such item")) } });
    const deepWork = await screen.findByRole("button", { name: /^Deep work/ });
    drag(deepWork, { x: 150, y: 400 + 2 * QUARTER });
    expect(await screen.findByText(/no such item/)).toBeInTheDocument();
    await waitFor(() => expect(preview()).toBeNull());
    expect(await screen.findByRole("button", { name: /^Deep work, Tue 9–11am/ })).toBeInTheDocument();
  });
});
