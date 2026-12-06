import { fireEvent, screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { DW, field, openItem, panel, shows } from "./test/detailPanel";
import { deepWork, makeItem } from "./test/fixtures";
import { setup } from "./test/itemKeysApp";
import { createLoggedApi } from "./test/loggedApi";
import { renderApp } from "./test/renderApp";

/** Press a key on the page, as the shortcuts hear it. */
const press = (key: string, extra: { altKey?: boolean; shiftKey?: boolean; target?: Element } = {}) =>
  fireEvent.keyDown(extra.target ?? document.body, { key, altKey: extra.altKey, shiftKey: extra.shiftKey });
const later = () => press("ArrowDown", { altKey: true });
const earlier = () => press("ArrowUp", { altKey: true });
const longer = () => press("ArrowDown", { altKey: true, shiftKey: true });
const shorter = () => press("ArrowUp", { altKey: true, shiftKey: true });

/** The toast with this message, or `null`. */
const toast = (message: string) => screen.queryByText(message)?.closest(".toast") as HTMLElement | null;

describe("keys on the selected item", () => {
  it("nudges the item 15 minutes later and earlier, as this occurrence", async () => {
    const { editOccurrence } = setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    later();
    await waitFor(() => expect(editOccurrence).toHaveBeenCalledWith("dw", "2026-10-13", "this", { start_min: 555 }));
    await waitFor(() => expect(field("Start")).toHaveValue("09:15"));
    expect(field("End")).toHaveValue("11:15");
    expect(await screen.findByText("Moved Deep work to 9:15am")).toBeInTheDocument();
    earlier();
    await waitFor(() => expect(editOccurrence).toHaveBeenLastCalledWith("dw", "2026-10-13", "this", { start_min: 540 }));
    await waitFor(() => expect(field("Start")).toHaveValue("09:00"));
  });

  it("updates the grid with the moved item", async () => {
    setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    later();
    await screen.findByRole("button", { name: /^Deep work, Tue.*9:15/ });
  });

  it("resizes the end 15 minutes at a time and keeps the start", async () => {
    const { editOccurrence } = setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    longer();
    await waitFor(() => expect(editOccurrence).toHaveBeenCalledWith("dw", "2026-10-13", "this", { dur_min: 135 }));
    await waitFor(() => expect(field("End")).toHaveValue("11:15"));
    expect(field("Start")).toHaveValue("09:00");
    expect(await screen.findByText("Resized Deep work to 2h 15m")).toBeInTheDocument();
    shorter();
    await waitFor(() => expect(editOccurrence).toHaveBeenLastCalledWith("dw", "2026-10-13", "this", { dur_min: 120 }));
    await waitFor(() => expect(field("End")).toHaveValue("11:00"));
  });

  it("stops shortening at 15 minutes", async () => {
    const { editOccurrence } = setup({ items: [makeItem("dw", { title: "Deep work", dur_min: 30 })] });
    await openItem(/^Deep work/);
    await shows("Deep work");
    shorter();
    await waitFor(() => expect(field("End")).toHaveValue("09:15"));
    shorter();
    await screen.findByText("Deep work can't be shorter than 15m");
    expect(editOccurrence).toHaveBeenCalledOnce();
    expect(field("End")).toHaveValue("09:15");
  });

  it("does not move an item across midnight", async () => {
    const { editOccurrence } = setup({ items: [makeItem("dw", { title: "Deep work", start_min: 1430, dur_min: 10 })] });
    await openItem(/^Deep work/);
    await shows("Deep work");
    later();
    await waitFor(() => expect(field("Start")).toHaveValue("23:59"));
    later();
    await screen.findByText("Deep work can't move across midnight");
    expect(editOccurrence).toHaveBeenCalledOnce();
    expect(field("Start")).toHaveValue("23:59");
  });

  it("changes only this day of a series, whatever scope the panel has", async () => {
    const { editOccurrence } = setup();
    await openItem(/^Gym/);
    await shows("Gym");
    await userEvent.click(screen.getByRole("radio", { name: "All days" }));
    later();
    await waitFor(() => expect(editOccurrence).toHaveBeenCalledWith("gym", "2026-10-13", "this", { start_min: 555 }));
    // The panel follows the detached copy the edit made.
    await waitFor(() => expect(field("Start")).toHaveValue("09:15"));
    await screen.findByText("Changed from its repeating series.");
    later();
    await waitFor(() => expect(editOccurrence).toHaveBeenLastCalledWith("gym-copy", "2026-10-13", "this", { start_min: 570 }));
  });

  it("offers Undo on the toast, which reverts exactly that change", async () => {
    const { undoStep } = setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    later();
    const message = await screen.findByText("Moved Deep work to 9:15am");
    await userEvent.click(within(message.closest(".toast") as HTMLElement).getByRole("button", { name: /^Undo:/ }));
    await waitFor(() => expect(undoStep).toHaveBeenCalledWith(1));
    expect(await screen.findByText("Undid: Edit item")).toBeInTheDocument();
  });

  it("keeps Undo on the newest nudge's toast only, one toast per message", async () => {
    setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    later();
    await screen.findByText("Moved Deep work to 9:15am");
    later();
    await screen.findByText("Moved Deep work to 9:30am");
    expect(within(toast("Moved Deep work to 9:15am") as HTMLElement).queryByRole("button", { name: /^Undo:/ })).toBeNull();
    expect(within(toast("Moved Deep work to 9:30am") as HTMLElement).getByRole("button", { name: /^Undo:/ })).toBeInTheDocument();
  });

  it("shows no Undo when the change recorded no step", async () => {
    setup({ step: () => null });
    await openItem(/^Deep work/);
    await shows("Deep work");
    later();
    const message = await screen.findByText("Moved Deep work to 9:15am");
    expect(within(message.closest(".toast") as HTMLElement).queryByRole("button", { name: /^Undo:/ })).toBeNull();
  });

  it("deletes a one-off at once, closes the panel and offers Undo", async () => {
    const { deleteItem, undoStep } = setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    press("Delete");
    await waitFor(() => expect(deleteItem).toHaveBeenCalledWith("dw"));
    await waitFor(() => expect(panel()).toBeNull());
    const message = await screen.findByText("Deleted Deep work");
    await userEvent.click(within(message.closest(".toast") as HTMLElement).getByRole("button", { name: /^Undo:/ }));
    await waitFor(() => expect(undoStep).toHaveBeenCalledWith(1));
  });

  it("asks the panel's question before deleting a series, then deletes it with Undo", async () => {
    const { deleteItem } = setup();
    await openItem(/^Gym/);
    await shows("Gym");
    press("Backspace");
    const confirm = await screen.findByRole("group", { name: "Confirm delete" });
    expect(within(confirm).getByRole("button", { name: "Keep it" })).toHaveFocus();
    expect(deleteItem).not.toHaveBeenCalled();
    await userEvent.click(within(confirm).getByRole("button", { name: "Yes, delete series" }));
    await waitFor(() => expect(deleteItem).toHaveBeenCalledWith("gym"));
    const message = await screen.findByText("Deleted Gym");
    expect(within(message.closest(".toast") as HTMLElement).getByRole("button", { name: /^Undo:/ })).toBeInTheDocument();
  });

  it("starts and stops the timer of the selected occurrence", async () => {
    const logged = createLoggedApi({ items: [DW], occurrences: [deepWork], nowMs: () => new Date(2026, 9, 14, 14, 20).getTime() });
    renderApp({ api: logged.api });
    await openItem(/^Deep work/);
    await shows("Deep work");
    press("s");
    await waitFor(() => expect(logged.running()).toMatchObject({ itemId: "dw", date: "2026-10-13" }));
    await screen.findByRole("button", { name: "Stop" });
    press("s");
    await waitFor(() => expect(logged.running()).toBeNull());
    await screen.findByRole("button", { name: "Start now" });
  });

  it("does nothing while no item is selected", async () => {
    const startTimer = vi.fn();
    const stopTimer = vi.fn();
    const { editOccurrence, deleteItem } = setup({ overrides: { startTimer, stopTimer } });
    await screen.findByRole("button", { name: /^Deep work/ });
    for (const extra of [{ altKey: true }, { altKey: true, shiftKey: true }]) {
      press("ArrowUp", extra);
      press("ArrowDown", extra);
    }
    press("Delete");
    press("Backspace");
    press("s");
    await new Promise((r) => setTimeout(r, 20));
    expect(editOccurrence).not.toHaveBeenCalled();
    expect(deleteItem).not.toHaveBeenCalled();
    expect(startTimer).not.toHaveBeenCalled();
    expect(stopTimer).not.toHaveBeenCalled();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("does not act with focus on the toolbar's view switch or the sidebar", async () => {
    const { editOccurrence, deleteItem } = setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    const week = screen.getByRole("radio", { name: "Week" });
    const sidebar = within(screen.getByRole("complementary", { name: "Sidebar" })).getAllByRole("button")[0] as HTMLElement;
    for (const target of [week, sidebar]) {
      press("Backspace", { target });
      press("Delete", { target });
      press("ArrowUp", { altKey: true, target });
      press("ArrowDown", { altKey: true, shiftKey: true, target });
    }
    await new Promise((r) => setTimeout(r, 20));
    expect(editOccurrence).not.toHaveBeenCalled();
    expect(deleteItem).not.toHaveBeenCalled();
    expect(panel()).not.toBeNull();
  });

  it("does not delete or move the series from the panel's own scope control", async () => {
    const { editOccurrence, deleteItem } = setup();
    await openItem(/^Gym/);
    await shows("Gym");
    const scope = within(panel() as HTMLElement).getAllByRole("radio")[0] as HTMLElement;
    press("Backspace", { target: scope });
    press("ArrowUp", { altKey: true, target: scope });
    await new Promise((r) => setTimeout(r, 20));
    expect(deleteItem).not.toHaveBeenCalled();
    expect(editOccurrence).not.toHaveBeenCalled();
    expect(screen.queryByRole("group", { name: "Confirm delete" })).toBeNull();
  });

  it("leaves the keys to a text field", async () => {
    const { editOccurrence, deleteItem } = setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    const input = screen.getByRole("textbox", { name: "Title" });
    for (const key of ["Delete", "Backspace", "s"]) press(key, { target: input });
    press("ArrowDown", { altKey: true, target: input });
    press("ArrowDown", { altKey: true, shiftKey: true, target: input });
    await new Promise((r) => setTimeout(r, 20));
    expect(editOccurrence).not.toHaveBeenCalled();
    expect(deleteItem).not.toHaveBeenCalled();
    expect(panel()).not.toBeNull();
  });
});

describe("announcing the timer (D109)", () => {
  const nowMs = () => new Date(2026, 9, 14, 14, 20).getTime();

  it("says in a toast that the S key started the timer and, pressed again, that it stopped", async () => {
    const logged = createLoggedApi({ items: [DW], occurrences: [deepWork], nowMs });
    renderApp({ api: logged.api });
    await openItem(/^Deep work/);
    await shows("Deep work");
    press("s");
    expect(await screen.findByText("Started timer: Deep work")).toBeInTheDocument();
    await screen.findByRole("button", { name: "Stop" });
    press("s");
    expect(await screen.findByText(/^Stopped Deep work/)).toBeInTheDocument();
  });

  it("says it for the panel's Start now and Stop buttons too", async () => {
    const logged = createLoggedApi({ items: [DW], occurrences: [deepWork], nowMs });
    renderApp({ api: logged.api });
    await openItem(/^Deep work/);
    await shows("Deep work");
    await userEvent.click(screen.getByRole("button", { name: "Start now" }));
    expect(await screen.findByText("Started timer: Deep work")).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("button", { name: "Stop" }));
    expect(await screen.findByText(/^Stopped Deep work/)).toBeInTheDocument();
  });
});

describe("the key hints in the panel", () => {
  it("shows the delete, timer, move and resize keys where they are used", async () => {
    setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    const del = screen.getByRole("button", { name: "Delete" });
    expect(within(del).getByText("Del").tagName).toBe("KBD");
    expect(del).toHaveAttribute("aria-keyshortcuts", "Delete Backspace");
    expect(within(screen.getByRole("button", { name: "Start now" })).getByText("S").tagName).toBe("KBD");
    const hint = document.querySelector(".dp-keys") as HTMLElement;
    expect(hint).toHaveTextContent("move");
    expect(hint).toHaveTextContent("resize");
    expect(hint.querySelectorAll("kbd").length).toBeGreaterThanOrEqual(6);
  });

  it("describes the move and resize keys in words to Start and End, which the drawn key caps do not (D109)", async () => {
    setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    expect(document.querySelector(".dp-keys")).toHaveAttribute("aria-hidden", "true");
    for (const name of ["Start", "End"]) {
      expect(field(name)).toHaveAccessibleDescription(/Alt plus Up Arrow or Down Arrow moves the item 15 minutes earlier or later.*Alt plus Shift plus Up Arrow/);
    }
  });
});

describe("focus stays on the item's box after a nudge or a resize (D109, D117)", () => {
  /** A write can make the grid draw its boxes again, losing focus before the panel settles; here focus is lost while the item is read back. */
  const losingFocus = (items: { id: string }[]) => ({
    getItem: async (id: string) => {
      (document.activeElement as HTMLElement | null)?.blur();
      const found = items.find((i) => i.id === id);
      return found ? { ...found } : null;
    },
  });
  const focusedBox = () => {
    const at = document.activeElement as HTMLElement | null;
    return at?.dataset.itemId ? `${at.dataset.itemId}@${at.dataset.date}` : null;
  };
  const focusBox = async () => {
    await openItem(/^Deep work/);
    await shows("Deep work");
    (screen.getByRole("button", { name: /^Deep work/ }) as HTMLElement).focus();
    expect(focusedBox()).toBe("dw@2026-10-13");
  };

  it("after Alt+↓ (later) and Alt+↑ (earlier)", async () => {
    const { editOccurrence } = setup({ overrides: (items) => losingFocus(items as { id: string }[]) as never });
    await focusBox();
    press("ArrowDown", { altKey: true, target: document.activeElement as Element });
    await waitFor(() => expect(editOccurrence).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(focusedBox()).toBe("dw@2026-10-13"));
    press("ArrowUp", { altKey: true, target: document.activeElement as Element });
    await waitFor(() => expect(editOccurrence).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(focusedBox()).toBe("dw@2026-10-13"));
  });

  it("after Alt+⇧+↓ (longer) and Alt+⇧+↑ (shorter)", async () => {
    const { editOccurrence } = setup({ overrides: (items) => losingFocus(items as { id: string }[]) as never });
    await focusBox();
    press("ArrowDown", { altKey: true, shiftKey: true, target: document.activeElement as Element });
    await waitFor(() => expect(editOccurrence).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(focusedBox()).toBe("dw@2026-10-13"));
    press("ArrowUp", { altKey: true, shiftKey: true, target: document.activeElement as Element });
    await waitFor(() => expect(editOccurrence).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(focusedBox()).toBe("dw@2026-10-13"));
  });

  it("leaves focus in the panel when it was there", async () => {
    const { editOccurrence } = setup({ overrides: (items) => losingFocus(items as { id: string }[]) as never });
    const aside = await openItem(/^Deep work/);
    await shows("Deep work");
    const button = within(aside).getAllByRole("button")[0] as HTMLElement;
    button.focus();
    press("ArrowDown", { altKey: true, target: button });
    await waitFor(() => expect(editOccurrence).toHaveBeenCalledTimes(1));
    await new Promise((r) => setTimeout(r, 20));
    expect(focusedBox()).toBeNull();
  });
});
