/**
 * Where keyboard focus goes when what it was on goes away (WCAG 2.4.3, D109): the last toast closed from the keyboard, a
 * series occurrence that a nudge detaches into a copy.
 */
import { fireEvent, screen, waitFor } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";
import { DW, gymOccurrence, openItem, shows } from "./test/detailPanel";
import { occurrenceOf, setup } from "./test/itemKeysApp";

const press = (key: string, extra: { altKey?: boolean; target?: Element } = {}) =>
  fireEvent.keyDown(extra.target ?? document.body, { key, altKey: extra.altKey });

/** The grid box of an occurrence. */
const boxOf = (itemId: string, date = "2026-10-13") => document.querySelector<HTMLElement>(`[data-item-id="${itemId}"][data-date="${date}"]`);

describe("focus after the last toast", () => {
  it("goes to the restored occurrence when Undo of a deletion is pressed from the keyboard", async () => {
    setup({
      overrides: (items) => ({
        undoStep: vi.fn(async () => {
          items.push({ ...DW });
          return { id: 1, label: "Delete item" };
        }),
      }),
    });
    await openItem(/^Deep work/);
    await shows("Deep work");
    press("Delete");
    await screen.findByText("Deleted Deep work");
    await waitFor(() => expect(boxOf("dw")).toBeNull());
    const undo = screen.getByRole("button", { name: "Undo: Deleted Deep work" });
    undo.focus();
    fireEvent.click(undo); // detail 0: the keyboard
    await waitFor(() => expect(boxOf("dw")).not.toBeNull());
    await waitFor(() => expect(boxOf("dw")).toHaveFocus());
    expect(await screen.findByText("Undid: Delete item")).toBeInTheDocument();
  });

  it("goes back to the element it came from when the only toast is closed from the keyboard", async () => {
    setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    press("ArrowDown", { altKey: true });
    await screen.findByText("Moved Deep work to 9:15am");
    const box = screen.getByRole("button", { name: /^Deep work/ });
    box.focus();
    const close = screen.getByRole("button", { name: "Dismiss: Moved Deep work to 9:15am" });
    close.focus();
    fireEvent.click(close);
    expect(box).toHaveFocus();
  });
});

describe("focus after a series occurrence is detached", () => {
  /** The grid shows the copy instead of the series' day once an edit detached it, as the store does. */
  function seriesSetup() {
    return setup({
      overrides: (items) => ({
        occurrences: async () =>
          items.flatMap((i) => {
            if (i.id !== "gym") return [occurrenceOf(i)];
            const detached = items.some((c) => c.detached_from?.series_id === "gym" && c.detached_from.date === "2026-10-13");
            return detached ? [] : [gymOccurrence];
          }),
      }),
    });
  }

  it("moves focus to the copy's box when the series occurrence's box had it", async () => {
    const { editOccurrence } = seriesSetup();
    await openItem(/^Gym/);
    await shows("Gym");
    const box = boxOf("gym") as HTMLElement;
    box.focus();
    press("ArrowDown", { altKey: true, target: box });
    await waitFor(() => expect(editOccurrence).toHaveBeenCalledWith("gym", "2026-10-13", "this", { start_min: 555 }));
    await waitFor(() => expect(boxOf("gym-copy")).not.toBeNull());
    await waitFor(() => expect(boxOf("gym-copy")).toHaveFocus());
    expect(boxOf("gym")).toBeNull();
  });

  it("leaves focus where it is when it was not on the occurrence's box (in the panel)", async () => {
    seriesSetup();
    await openItem(/^Gym/);
    await shows("Gym");
    const inPanel = screen.getByRole("complementary", { name: "Item details" });
    const control = Array.from(inPanel.querySelectorAll<HTMLElement>("button")).find((b) => b.getAttribute("role") === null) as HTMLElement;
    control.focus();
    // The Alt arrows work from a button of the panel; the box did not have focus, so the copy's box does not take it.
    press("ArrowDown", { altKey: true, target: control });
    await waitFor(() => expect(boxOf("gym-copy")).not.toBeNull());
    expect(control).toHaveFocus();
  });
});
