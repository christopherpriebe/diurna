import { fireEvent, screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { DW, field, gymOccurrence, openItem, panel, shows } from "./test/detailPanel";
import { SHORTCUTS_KEY } from "./state/shortcutPrefs";
import { makeItem } from "./test/fixtures";
import { occurrenceOf, setup } from "./test/itemKeysApp";
import { setupTodoApp } from "./test/todoApp";

afterEach(() => localStorage.clear());

/** Press Alt with an arrow on the page (or on `target`), as the shortcuts hear it. */
const press = (key: "ArrowLeft" | "ArrowRight", target: Element = document.body, extra: { shiftKey?: boolean } = {}) =>
  fireEvent.keyDown(target, { key, altKey: true, ...extra });
const heading = () => screen.getByRole("heading", { level: 1 }).textContent;

/** The box of the occurrence that has focus, as `id@date`, or `null`. */
const focused = () => {
  const at = document.activeElement as HTMLElement | null;
  return at?.dataset.itemId ? `${at.dataset.itemId}@${at.dataset.date}` : null;
};

describe("Alt with ← or → moves the selected item to another day (D117)", () => {
  it("moves a one-off a day later, as this occurrence, in one call with the new date and no other change", async () => {
    const { editOccurrence } = setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    press("ArrowRight");
    await waitFor(() => expect(editOccurrence).toHaveBeenCalledWith("dw", "2026-10-13", "this", {}, "2026-10-14"));
    expect(editOccurrence).toHaveBeenCalledTimes(1);
    await screen.findByRole("button", { name: /^Deep work, Wed 9–11am/ });
    expect(screen.queryByRole("button", { name: /^Deep work, Tue/ })).toBeNull();
  });

  it("moves it a day earlier with ←, keeping the time", async () => {
    const { editOccurrence } = setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    press("ArrowLeft");
    await waitFor(() => expect(editOccurrence).toHaveBeenCalledWith("dw", "2026-10-13", "this", {}, "2026-10-12"));
    await screen.findByRole("button", { name: /^Deep work, Mon 9–11am/ });
  });

  it("says so as a drag does, with an Undo for exactly that step", async () => {
    const { undoStep } = setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    press("ArrowRight");
    const message = await screen.findByText("Moved Deep work to Wed 9am");
    await userEvent.click(within(message.closest(".toast") as HTMLElement).getByRole("button", { name: /^Undo:/ }));
    await waitFor(() => expect(undoStep).toHaveBeenCalledWith(1));
    expect(await screen.findByText("Undid: Edit item")).toBeInTheDocument();
  });

  it("keeps the item selected: the panel follows it to its new day", async () => {
    setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    expect(field("Date")).toHaveValue("2026-10-13");
    press("ArrowRight");
    await waitFor(() => expect(field("Date")).toHaveValue("2026-10-14"));
    expect(field("Start")).toHaveValue("09:00");
    press("ArrowRight");
    await waitFor(() => expect(field("Date")).toHaveValue("2026-10-15"));
  });

  it("moves focus to the moved box when the old box had it", async () => {
    setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    // Opening the item may put focus in the panel: a keyboard user comes back to the box (it is a button) and presses the keys there.
    (screen.getByRole("button", { name: /^Deep work/ }) as HTMLElement).focus();
    expect(focused()).toBe("dw@2026-10-13");
    press("ArrowRight", document.activeElement as Element);
    await waitFor(() => expect(focused()).toBe("dw@2026-10-14"));
  });

  it("moves focus to the moved box even when the grid drew its boxes again, losing focus, before the panel settled", async () => {
    // A plugin refresh after the write redraws every box of the grid; here the focus is simply lost while the item is read back.
    const { editOccurrence } = setup({
      overrides: (items) => ({
        getItem: async (id) => {
          (document.activeElement as HTMLElement | null)?.blur();
          const found = items.find((i) => i.id === id);
          return found ? { ...found } : null;
        },
      }),
    });
    await openItem(/^Deep work/);
    await shows("Deep work");
    (screen.getByRole("button", { name: /^Deep work/ }) as HTMLElement).focus();
    press("ArrowRight", document.activeElement as Element);
    await waitFor(() => expect(editOccurrence).toHaveBeenCalled());
    await waitFor(() => expect(focused()).toBe("dw@2026-10-14"));
  });

  it("leaves focus in the panel when it was there, and acts from a button of the panel", async () => {
    const { editOccurrence } = setup();
    const aside = await openItem(/^Deep work/);
    await shows("Deep work");
    const button = within(aside).getAllByRole("button")[0] as HTMLElement;
    button.focus();
    press("ArrowRight", button);
    await waitFor(() => expect(editOccurrence).toHaveBeenCalledWith("dw", "2026-10-13", "this", {}, "2026-10-14"));
    await waitFor(() => expect(field("Date")).toHaveValue("2026-10-14"));
    expect(panel()?.contains(document.activeElement)).toBe(true);
  });

  it("detaches a day of a series into a one-off copy on the new day, which the panel and focus follow", async () => {
    // The grid shows the copy instead of the series' day once an edit detached it, as the store does.
    const { editOccurrence } = setup({
      overrides: (items) => ({
        occurrences: async () =>
          items.flatMap((i) => {
            if (i.id !== "gym") return [occurrenceOf(i)];
            return items.some((c) => c.detached_from?.series_id === "gym" && c.detached_from.date === "2026-10-13") ? [] : [gymOccurrence];
          }),
      }),
    });
    await openItem(/^Gym/);
    await shows("Gym");
    (screen.getByRole("button", { name: /^Gym/ }) as HTMLElement).focus();
    press("ArrowRight", document.activeElement as Element);
    await waitFor(() => expect(editOccurrence).toHaveBeenCalledWith("gym", "2026-10-13", "this", {}, "2026-10-14"));
    await screen.findByText("Changed from its repeating series.");
    await waitFor(() => expect(field("Date")).toHaveValue("2026-10-14"));
    await waitFor(() => expect(focused()).toBe("gym-copy@2026-10-14"));
    expect(await screen.findByText("Moved Gym to Wed 9am")).toBeInTheDocument();
    // A further move edits the copy.
    press("ArrowRight");
    await waitFor(() => expect(editOccurrence).toHaveBeenLastCalledWith("gym-copy", "2026-10-14", "this", {}, "2026-10-15"));
  });

  it("moves an item filed under the evening before (an early start past midnight) as a drag does: the date only", async () => {
    const { editOccurrence } = setup({ items: [makeItem("nap", { title: "Sleep", start_min: 1500, dur_min: 420 })] });
    await openItem(/^Sleep/);
    await shows("Sleep");
    press("ArrowRight");
    await waitFor(() => expect(editOccurrence).toHaveBeenCalledWith("nap", "2026-10-13", "this", {}, "2026-10-14"));
  });

  it("shows the next week when the item leaves the week's last day, and the previous one at its first", async () => {
    setup({ items: [makeItem("dw", { title: "Deep work", date: "2026-10-18" })] });
    expect(heading()).toBe("Oct 12 – 18, 2026");
    await openItem(/^Deep work/);
    await shows("Deep work");
    press("ArrowRight");
    await waitFor(() => expect(heading()).toBe("Oct 19 – 25, 2026"));
    await screen.findByRole("button", { name: /^Deep work, Mon 9–10am/ });
    press("ArrowLeft");
    await waitFor(() => expect(heading()).toBe("Oct 12 – 18, 2026"));
    await screen.findByRole("button", { name: /^Deep work, Sun 9–10am/ });
  });

  it("shows the day the item went to in the day view", async () => {
    setup({ items: [makeItem("dw", { title: "Deep work", date: "2026-10-14" })] });
    await userEvent.click(screen.getByRole("radio", { name: "Day" }));
    expect(heading()).toBe("Wed, Oct 14, 2026");
    await openItem(/^Deep work/);
    await shows("Deep work");
    press("ArrowRight");
    await waitFor(() => expect(heading()).toBe("Thu, Oct 15, 2026"));
    await screen.findByRole("button", { name: /^Deep work, Thu/ });
  });

  it("shows a refusal and leaves the item where it is", async () => {
    setup({ overrides: { editOccurrence: async () => Promise.reject(new Error("can't move that")) } });
    await openItem(/^Deep work/);
    await shows("Deep work");
    press("ArrowRight");
    expect(await screen.findByText(/can't move that/)).toBeInTheDocument();
    expect(field("Date")).toHaveValue("2026-10-13");
    expect(screen.getByRole("button", { name: /^Deep work, Tue/ })).toBeInTheDocument();
  });

  it("does nothing while no item is open, nor with Shift", async () => {
    const { editOccurrence } = setup();
    await screen.findByRole("button", { name: /^Deep work/ });
    press("ArrowRight");
    press("ArrowLeft");
    await new Promise((r) => setTimeout(r, 20));
    expect(editOccurrence).not.toHaveBeenCalled();
    await openItem(/^Deep work/);
    await shows("Deep work");
    press("ArrowRight", document.body, { shiftKey: true });
    await new Promise((r) => setTimeout(r, 20));
    expect(editOccurrence).not.toHaveBeenCalled();
  });

  it("does nothing with focus in the sidebar, the toolbar, the scope control or a text field", async () => {
    const { editOccurrence } = setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    const sidebar = within(screen.getByRole("complementary", { name: "Sidebar" })).getAllByRole("button")[0] as HTMLElement;
    const week = screen.getByRole("radio", { name: "Week" });
    const input = screen.getByRole("textbox", { name: "Title" });
    for (const target of [sidebar, week, input]) {
      press("ArrowRight", target);
      press("ArrowLeft", target);
    }
    await new Promise((r) => setTimeout(r, 20));
    expect(editOccurrence).not.toHaveBeenCalled();
    expect(panel()).not.toBeNull();
  });

  it("is not the plain arrows' job: ← and → alone still step the week", async () => {
    const { editOccurrence } = setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    fireEvent.keyDown(document.body, { key: "ArrowRight" });
    await waitFor(() => expect(heading()).toBe("Oct 19 – 25, 2026"));
    expect(editOccurrence).not.toHaveBeenCalled();
  });

  it("works with the single-key shortcuts off, which turn the plain keys off", async () => {
    localStorage.setItem(SHORTCUTS_KEY, JSON.stringify({ singleKeys: false }));
    const { editOccurrence } = setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    fireEvent.keyDown(document.body, { key: "d" }); // a single key: nothing happens
    expect(screen.getByRole("radio", { name: "Week" })).toBeChecked();
    press("ArrowRight");
    await waitFor(() => expect(editOccurrence).toHaveBeenCalledWith("dw", "2026-10-13", "this", {}, "2026-10-14"));
  });
});

describe("Alt with ← or → in a todo row of the panel (D117)", () => {
  it("is the row's indent and outdent, and does not move the block", async () => {
    const editOccurrence = vi.fn(async () => ({ item_id: "dw", undo_step: null }));
    setupTodoApp(undefined, { editOccurrence });
    await userEvent.click(await screen.findByRole("button", { name: /^Deep work, Tue/ }));
    const aside = await screen.findByRole("complementary", { name: "Item details" });
    const checkbox = await within(aside).findByRole("checkbox", { name: "Outline section 3" });
    const row = checkbox.closest("li.todo") as HTMLElement;
    expect(row).not.toBeNull();
    for (const target of [checkbox, row, within(row).getByRole("button", { name: "Remove Outline section 3" })]) {
      press("ArrowRight", target);
      press("ArrowLeft", target);
    }
    await new Promise((r) => setTimeout(r, 20));
    expect(editOccurrence).not.toHaveBeenCalled();
    expect(field("Date")).toHaveValue("2026-10-13");
    expect(screen.getByRole("button", { name: /^Deep work, Tue/ })).toBeInTheDocument();
  });
});

describe("the key hints", () => {
  it("shows the day keys beside move and resize in the panel, and describes them in words", async () => {
    setup({ items: [DW] });
    await openItem(/^Deep work/);
    await shows("Deep work");
    const hint = document.querySelector(".dp-keys") as HTMLElement;
    expect(hint).toHaveTextContent("day");
    expect(field("Start")).toHaveAccessibleDescription(/Alt plus Left Arrow or Right Arrow moves the item to the previous or next day/);
  });
});
