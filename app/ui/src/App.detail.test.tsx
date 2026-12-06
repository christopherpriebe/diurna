import { fireEvent, screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { ApiError, type Api, type Item, type Occurrence, type OccurrenceEdited } from "./lib/api";
import { tick } from "./test/async";
import {
  ASIDE,
  DW,
  GYM,
  commitField,
  field,
  gymOccurrence,
  openItem,
  panel,
  renderQuickAddApp,
  shows,
  title,
} from "./test/detailPanel";
import { createFakeApi } from "./test/fakeApi";
import { deepWork, edited, makeItem, makeOccurrence } from "./test/fixtures";
import { COMMANDS } from "./test/slashFixtures";
import { renderApp } from "./test/renderApp";

/** The one-off copy that a This-day edit of the Gym series creates. */
const GYM_COPY: Item = makeItem("gym-copy", {
  title: "Gym (late)",
  detached_from: { series_id: "gym", date: "2026-10-13" },
});

/** The same copy, moved to Wednesday 14 Oct (what Move or Duplicate to that day returns). */
const GYM_COPY_WED: Item = { ...GYM_COPY, date: "2026-10-14" };

type Overrides = Partial<Api>;

function setup(options: { items?: Item[]; occurrences?: Occurrence[]; overrides?: Overrides } = {}) {
  const editOccurrence = vi.fn(async () => edited("gym-copy"));
  const api = createFakeApi({
    items: options.items ?? [DW, GYM, GYM_COPY],
    occurrences: options.occurrences ?? [deepWork, gymOccurrence],
    overrides: { editOccurrence, ...options.overrides },
  });
  return { ...renderApp({ api }), api, editOccurrence };
}

const scopeRadio = (name: string) => screen.getByRole("radio", { name });

describe("opening", () => {
  it("has no panel until an item is selected", () => {
    setup();
    expect(panel()).toBeNull();
  });

  it("opens on the item, highlights it and moves focus to the heading", async () => {
    setup();
    const aside = await openItem(/^Deep work/);
    expect(aside).toHaveAccessibleName("Item details");
    expect(within(aside).getByRole("heading", { level: 2 })).toHaveTextContent("Event");
    await shows("Deep work");
    expect(screen.getByRole("heading", { level: 2, name: "Event: Deep work" })).toHaveFocus();
    expect(screen.getByRole("button", { name: /^Deep work/ })).toHaveAttribute("aria-current", "true");
    expect(screen.getByRole("button", { name: /^Gym/ })).not.toHaveAttribute("aria-current");
    expect(within(aside).getByText("Tuesday, October 13 · one-off")).toBeInTheDocument();
    expect(field("Date")).toHaveValue("2026-10-13");
    expect(field("Start")).toHaveValue("09:00");
    expect(field("End")).toHaveValue("11:00");
    expect(field("Repeat")).toHaveValue("");
  });

  it("opens from the month view", async () => {
    setup();
    await userEvent.click(screen.getByRole("radio", { name: /^Month/ }));
    await userEvent.click(await screen.findByRole("button", { name: /^Deep work/ }));
    await shows("Deep work");
  });

  it("opens for an item added through the command line", async () => {
    renderQuickAddApp();
    await userEvent.type(screen.getByRole("combobox", { name: "Quick add" }), "deep work{Enter}");
    await shows("Deep work");
    expect(screen.getByRole("complementary", ASIDE)).toBeInTheDocument();
  });

  it("switches to another item and keeps one panel", async () => {
    setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    await openItem(/^Gym/);
    await shows("Gym");
    expect(screen.getAllByRole("complementary", ASIDE)).toHaveLength(1);
    expect(screen.getByRole("button", { name: /^Deep work/ })).not.toHaveAttribute("aria-current");
  });
});

describe("scope selector", () => {
  it("is absent for a one-off", async () => {
    setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    expect(screen.queryByRole("radiogroup", { name: "Changes apply to" })).toBeNull();
  });

  it("is shown for a series, starts at This day and resets for another selection", async () => {
    setup();
    await openItem(/^Gym/);
    await shows("Gym");
    expect(screen.getByRole("radiogroup", { name: "Changes apply to" })).toBeInTheDocument();
    expect(scopeRadio("This day")).toBeChecked();
    expect(scopeRadio("This and later")).toBeInTheDocument();
    await userEvent.click(scopeRadio("All days"));
    expect(scopeRadio("All days")).toBeChecked();

    await openItem(/^Deep work/);
    await shows("Deep work");
    await openItem(/^Gym/);
    await shows("Gym");
    expect(scopeRadio("This day")).toBeChecked();
  });
});

describe("edits", () => {
  it("renames on Enter with the scope, then reloads the range", async () => {
    const { editOccurrence, api } = setup({ overrides: { editOccurrence: vi.fn(async () => edited("dw")) } });
    const edit = api.editOccurrence as unknown as typeof editOccurrence;
    await openItem(/^Deep work/);
    await shows("Deep work");
    const loads = api.occurrenceCalls.length;
    await userEvent.clear(title());
    await userEvent.type(title(), "Writing{Enter}");
    await waitFor(() => expect(edit).toHaveBeenCalledWith("dw", "2026-10-13", "this", { title: "Writing" }));
    await waitFor(() => expect(api.occurrenceCalls.length).toBeGreaterThan(loads));
  });

  it("renames on blur, and does nothing when the title is unchanged", async () => {
    const edit = vi.fn(async () => edited("dw"));
    setup({ overrides: { editOccurrence: edit } });
    await openItem(/^Deep work/);
    await shows("Deep work");
    title().focus();
    title().blur();
    await tick();
    expect(edit).not.toHaveBeenCalled();
    await userEvent.type(title(), "!");
    await userEvent.tab();
    await waitFor(() => expect(edit).toHaveBeenCalledWith("dw", "2026-10-13", "this", { title: "Deep work!" }));
  });

  it("converts an item with the Type chip, offering the creatable types but not Todo", async () => {
    const setItemType = vi.fn(async () => ({ item_id: "dw", date: "2026-10-13", unlinked_todos: 0, filed_date: null, undo_step: null }));
    const edit = vi.fn(async () => edited("dw"));
    setup({ overrides: { editOccurrence: edit, setItemType, slashCommands: async () => COMMANDS } });
    await openItem(/^Deep work/);
    await shows("Deep work");
    expect(screen.queryByRole("radiogroup", { name: "Kind" })).toBeNull();
    const chip = screen.getByRole("button", { name: "Type: Event" });
    await userEvent.click(chip);
    const list = await screen.findByRole("listbox", { name: "Item type" });
    expect(within(list).getAllByRole("option").map((o) => o.textContent)).toEqual([
      "Event/event",
      "Task block/block",
      "Sleep/sleep",
      "Run/run",
    ]);
    expect(within(list).getByRole("option", { name: /^Event/ })).toHaveAttribute("aria-selected", "true");
    await userEvent.click(within(list).getByRole("option", { name: /^Task block/ }));
    await waitFor(() => expect(setItemType).toHaveBeenCalledWith("dw", "2026-10-13", "this", "core/block"));
    expect(edit).not.toHaveBeenCalled();
    expect(await screen.findByText("Changed to Task block")).toBeInTheDocument();
    expect(screen.queryByRole("listbox", { name: "Item type" })).toBeNull();
    expect(chip).toHaveFocus();
  });

  it("offers Undo on the type-changed toast, naming the step the change recorded", async () => {
    const setItemType = vi.fn(async () => ({ item_id: "dw", date: "2026-10-13", unlinked_todos: 0, filed_date: null, undo_step: 41 }));
    const undoStep = vi.fn(async (step: number) => ({ id: step, label: "Change type" }));
    setup({ overrides: { setItemType, undoStep, slashCommands: async () => COMMANDS } });
    await openItem(/^Deep work/);
    await shows("Deep work");
    await userEvent.click(screen.getByRole("button", { name: "Type: Event" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Task block/ }));
    const toast = (await screen.findByText("Changed to Task block")).closest(".toast") as HTMLElement;
    await userEvent.click(within(toast).getByRole("button", { name: /^Undo:/ }));
    expect(await screen.findByText("Undid: Change type")).toBeInTheDocument();
    expect(undoStep).toHaveBeenCalledExactlyOnceWith(41);
  });

  it("does nothing when the current type is picked again, or the picker is dismissed", async () => {
    const setItemType = vi.fn(async () => ({ item_id: "dw", date: "2026-10-13", unlinked_todos: 0, filed_date: null, undo_step: null }));
    setup({ overrides: { setItemType, slashCommands: async () => COMMANDS } });
    await openItem(/^Deep work/);
    await shows("Deep work");
    await userEvent.click(screen.getByRole("button", { name: "Type: Event" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Event/ }));
    await userEvent.click(screen.getByRole("button", { name: "Type: Event" }));
    await screen.findByRole("listbox", { name: "Item type" });
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("listbox", { name: "Item type" })).toBeNull();
    expect(screen.getByRole("button", { name: "Type: Event" })).toHaveFocus();
    expect(setItemType).not.toHaveBeenCalled();
  });

  it("converts with the scope chosen for a series", async () => {
    const setItemType = vi.fn(async () => ({ item_id: "gym", date: "2026-10-13", unlinked_todos: 0, filed_date: null, undo_step: null }));
    setup({ overrides: { setItemType, slashCommands: async () => COMMANDS } });
    await openItem(/^Gym/);
    await shows("Gym");
    await userEvent.click(scopeRadio("This and later"));
    await userEvent.click(screen.getByRole("button", { name: "Type: Event" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Task block/ }));
    await waitFor(() => expect(setItemType).toHaveBeenCalledWith("gym", "2026-10-13", "future", "core/block"));
  });

  it("shows the chip for a plugin type, which can be converted to an event", async () => {
    const setItemType = vi.fn(async () => ({ item_id: "run", date: "2026-10-15", unlinked_todos: 0, filed_date: null, undo_step: null }));
    setup({
      items: [DW, makeItem("run", { type_id: "running/run", date: "2026-10-15" })],
      occurrences: [deepWork, makeOccurrence("run", "2026-10-15", [420, 470], { type_id: "running/run" })],
      overrides: { setItemType, slashCommands: async () => COMMANDS },
    });
    await openItem(/^run/);
    const aside = screen.getByRole("complementary", ASIDE);
    await waitFor(() => expect(within(aside).getByRole("heading", { level: 2 })).toHaveTextContent("Run"));
    await userEvent.click(within(aside).getByRole("button", { name: "Type: Run" }));
    const run = await screen.findByRole("option", { name: /^Run/ });
    expect(run).toHaveAttribute("aria-selected", "true");
    await userEvent.click(screen.getByRole("option", { name: /^Event/ }));
    await waitFor(() => expect(setItemType).toHaveBeenCalledWith("run", "2026-10-15", "this", "core/event"));
  });

  it("sends the start, and the end as a duration that wraps past midnight", async () => {
    const edit = vi.fn(async () => edited("dw"));
    setup({ overrides: { editOccurrence: edit } });
    await openItem(/^Deep work/);
    await shows("Deep work");
    commitField(field("Start"), "10:30");
    await waitFor(() => expect(edit).toHaveBeenCalledWith("dw", "2026-10-13", "this", { start_min: 630 }));
    commitField(field("End"), "11:15");
    await waitFor(() => expect(edit).toHaveBeenCalledWith("dw", "2026-10-13", "this", { dur_min: 135 }));
    // The stored start is still 9:00 in the fake, so an end of 08:00 wraps to the next day: 23h.
    commitField(field("End"), "08:00");
    await waitFor(() => expect(edit).toHaveBeenCalledWith("dw", "2026-10-13", "this", { dur_min: 1380 }));
  });

  it("ignores an emptied time field and puts the stored time back", async () => {
    const edit = vi.fn(async () => edited("dw"));
    setup({ overrides: { editOccurrence: edit } });
    await openItem(/^Deep work/);
    await shows("Deep work");
    commitField(field("Start"), "");
    await waitFor(() => expect(field("Start")).toHaveValue("09:00"));
    expect(edit).not.toHaveBeenCalled();
  });

  it("sends the chosen scope with a series edit", async () => {
    const edit = vi.fn(async () => edited("gym"));
    setup({ overrides: { editOccurrence: edit } });
    await openItem(/^Gym/);
    await shows("Gym");
    await userEvent.click(scopeRadio("This and later"));
    commitField(field("Start"), "07:00");
    await waitFor(() => expect(edit).toHaveBeenCalledWith("gym", "2026-10-13", "future", { start_min: 420 }));
    await userEvent.click(scopeRadio("All days"));
    commitField(field("Start"), "08:00");
    await waitFor(() => expect(edit).toHaveBeenCalledWith("gym", "2026-10-13", "all", { start_min: 480 }));
  });

  it("selects the item a This-day edit returns, with the banner for detached copies", async () => {
    const { editOccurrence } = setup();
    await openItem(/^Gym/);
    await shows("Gym");
    expect(screen.queryByText("Changed from its repeating series.")).toBeNull();
    await userEvent.clear(title());
    await userEvent.type(title(), "Gym (late){Enter}");
    await waitFor(() => expect(editOccurrence).toHaveBeenCalledWith("gym", "2026-10-13", "this", { title: "Gym (late)" }));
    await shows("Gym (late)");
    expect(screen.getByText("Changed from its repeating series.")).toBeInTheDocument();
    // The copy is a one-off: no scope selector any more.
    expect(screen.queryByRole("radiogroup", { name: "Changes apply to" })).toBeNull();
  });

  it("restores a detached copy into its series and shows the series occurrence", async () => {
    const restore = vi.fn(async () => ({ series_id: "gym", date: "2026-10-13" }));
    // The copy replaces the series occurrence on the grid.
    const copyOccurrence = makeOccurrence("gym-copy", "2026-10-13", [540, 600], {
      title: "Gym (late)",
      detached_from: { series_id: "gym", date: "2026-10-13" },
    });
    setup({ occurrences: [copyOccurrence], overrides: { restore } });
    await openItem(/^Gym \(late\)/);
    await shows("Gym (late)");
    await userEvent.click(screen.getByRole("button", { name: "Undo changes" }));
    await waitFor(() => expect(restore).toHaveBeenCalledWith("gym-copy"));
    await shows("Gym");
    expect(screen.getByRole("radiogroup", { name: "Changes apply to" })).toBeInTheDocument();
    expect(screen.queryByText("Changed from its repeating series.")).toBeNull();
  });
});

describe("date", () => {
  it("moves a one-off with one editOccurrence call carrying the new date, says nothing in a toast, and follows it to its new day", async () => {
    const move = vi.fn(async () => edited("dw", 7));
    const moved = makeItem("dw", { title: "Deep work", date: "2026-10-20", dur_min: 120 });
    let stored = DW;
    const { api } = setup({
      overrides: {
        editOccurrence: move,
        getItem: async (id) => (id === "dw" ? stored : null),
      },
    });
    await openItem(/^Deep work/);
    await shows("Deep work");
    move.mockImplementation(async () => {
      stored = moved;
      return edited("dw", 7);
    });
    commitField(field("Date"), "2026-10-20");
    await waitFor(() => expect(move).toHaveBeenCalledWith("dw", "2026-10-13", "this", {}, "2026-10-20"));
    // The view follows into the next week, and the panel shows the new day.
    await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("Oct 19 – 25, 2026"));
    expect(field("Date")).toHaveValue("2026-10-20");
    expect(api.occurrenceCalls.at(-1)?.from).toBe("2026-10-19");
    // One call, and the panel's own field stays silent even though the call recorded a step (D98, D104).
    expect(move).toHaveBeenCalledTimes(1);
    expect(document.querySelector(".toast")).toBeNull();
  });

  it("moves only this day of a series, detaching it, with one call and no toast", async () => {
    const move = vi.fn(async () => edited("gym-copy", 3));
    setup({ items: [DW, GYM, GYM_COPY_WED], overrides: { editOccurrence: move } });
    await openItem(/^Gym/);
    await shows("Gym");
    expect(field("Date")).toHaveValue("2026-10-13");
    commitField(field("Date"), "2026-10-14");
    await waitFor(() => expect(move).toHaveBeenCalledWith("gym", "2026-10-13", "this", {}, "2026-10-14"));
    await shows("Gym (late)");
    expect(move).toHaveBeenCalledTimes(1);
    expect(document.querySelector(".toast")).toBeNull();
  });

  it("moves the series start with scope All, and cannot move with This and later", async () => {
    const setStart = vi.fn(async () => undefined);
    setup({ overrides: { setSeriesStart: setStart } });
    await openItem(/^Gym/);
    await shows("Gym");
    await userEvent.click(scopeRadio("This and later"));
    expect(field("Date")).toBeDisabled();
    await userEvent.click(scopeRadio("All days"));
    expect(field("Repeats from")).toHaveValue("2026-10-06");
    commitField(field("Repeats from"), "2026-10-07");
    await waitFor(() => expect(setStart).toHaveBeenCalledWith("gym", "2026-10-07"));
  });
});

describe("repeat", () => {
  it("changes the rule and ends a series with Never", async () => {
    const setRecur = vi.fn(async () => undefined);
    setup({ overrides: { setRecur } });
    await openItem(/^Gym/);
    await shows("Gym");
    expect(field("Repeat")).toHaveValue("weekly");
    await userEvent.selectOptions(field("Repeat"), "weekdays");
    await waitFor(() => expect(setRecur).toHaveBeenCalledWith("gym", "2026-10-13", "weekdays"));
    await userEvent.selectOptions(field("Repeat"), "Never");
    await waitFor(() => expect(setRecur).toHaveBeenCalledWith("gym", "2026-10-13", null));
  });

  it("makes a one-off repeat", async () => {
    const setRecur = vi.fn(async () => undefined);
    setup({ overrides: { setRecur } });
    await openItem(/^Deep work/);
    await shows("Deep work");
    expect(screen.queryByLabelText("Ends")).toBeNull();
    await userEvent.selectOptions(field("Repeat"), "Every day");
    await waitFor(() => expect(setRecur).toHaveBeenCalledWith("dw", "2026-10-13", "daily"));
  });

  it("sets and clears the last day of a series", async () => {
    let stored = GYM;
    const setUntil = vi.fn(async (_id: string, until: string | null) => {
      stored = { ...GYM, until };
    });
    setup({ overrides: { setUntil, getItem: async () => stored } });
    await openItem(/^Gym/);
    await shows("Gym");
    expect(field("Ends")).toHaveValue("");
    commitField(field("Ends"), "2026-11-03");
    await waitFor(() => expect(setUntil).toHaveBeenCalledWith("gym", "2026-11-03"));
    await waitFor(() => expect(field("Ends")).toHaveValue("2026-11-03"));
    commitField(field("Ends"), "");
    await waitFor(() => expect(setUntil).toHaveBeenCalledWith("gym", null));
  });

  it("closes the panel when the series now ends before the selected day", async () => {
    const setUntil = vi.fn(async () => undefined);
    let stored = GYM;
    setup({ overrides: { setUntil, getItem: async () => stored } });
    await openItem(/^Gym/);
    await shows("Gym");
    setUntil.mockImplementation(async () => {
      stored = { ...GYM, until: "2026-10-07" };
    });
    commitField(field("Ends"), "2026-10-07");
    await waitFor(() => expect(panel()).toBeNull());
  });
});

describe("actions", () => {
  it("offers Skip for a series only, and closes after skipping", async () => {
    const skip = vi.fn(async () => undefined);
    setup({ overrides: { skip } });
    await openItem(/^Deep work/);
    await shows("Deep work");
    expect(screen.queryByRole("button", { name: "Skip this day" })).toBeNull();
    await openItem(/^Gym/);
    await shows("Gym");
    await userEvent.click(screen.getByRole("button", { name: "Skip this day" }));
    await waitFor(() => expect(skip).toHaveBeenCalledWith("gym", "2026-10-13"));
    await waitFor(() => expect(panel()).toBeNull());
  });

  it("duplicates to the next day by default, or to a chosen date, and shows the copy", async () => {
    const duplicate = vi.fn(async () => "gym-copy");
    setup({ items: [DW, GYM, GYM_COPY_WED], overrides: { duplicate } });
    await openItem(/^Deep work/);
    await shows("Deep work");
    expect(field("Duplicate to")).toHaveValue("2026-10-14");
    await userEvent.click(screen.getByRole("button", { name: "Duplicate" }));
    await waitFor(() => expect(duplicate).toHaveBeenCalledWith("dw", "2026-10-13", "2026-10-14"));
    await shows("Gym (late)");
    // The default follows the shown day (the copy, on the 14th).
    expect(field("Duplicate to")).toHaveValue("2026-10-15");
    fireEvent.input(field("Duplicate to"), { target: { value: "2026-10-16" } });
    await userEvent.click(screen.getByRole("button", { name: "Duplicate" }));
    await waitFor(() => expect(duplicate).toHaveBeenLastCalledWith("gym-copy", "2026-10-14", "2026-10-16"));
  });

  it("deletes a one-off at once", async () => {
    const deleteItem = vi.fn(async () => ({ undo_step: null }));
    setup({ overrides: { deleteItem } });
    await openItem(/^Deep work/);
    await shows("Deep work");
    await userEvent.click(screen.getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(deleteItem).toHaveBeenCalledWith("dw"));
    await waitFor(() => expect(panel()).toBeNull());
  });

  it("announces the deletion of a one-off from the Delete button with an Undo for the step it recorded (D98)", async () => {
    const deleteItem = vi.fn(async () => ({ undo_step: 7 }));
    const undoStep = vi.fn(async () => ({ id: 7, label: "Delete item" }));
    setup({ overrides: { deleteItem, undoStep } });
    await openItem(/^Deep work/);
    await shows("Deep work");
    await userEvent.click(screen.getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(deleteItem).toHaveBeenCalledWith("dw"));
    const message = await screen.findByText("Deleted Deep work");
    await userEvent.click(within(message.closest(".toast") as HTMLElement).getByRole("button", { name: /^Undo:/ }));
    await waitFor(() => expect(undoStep).toHaveBeenCalledWith(7));
  });

  it("announces the deletion of a series after its confirmation with an Undo (D98)", async () => {
    const deleteItem = vi.fn(async () => ({ undo_step: 8 }));
    const undoStep = vi.fn(async () => ({ id: 8, label: "Delete item" }));
    setup({ overrides: { deleteItem, undoStep } });
    await openItem(/^Gym/);
    await shows("Gym");
    await userEvent.click(screen.getByRole("button", { name: "Delete series" }));
    expect(screen.queryByText("Deleted Gym")).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Yes, delete series" }));
    const message = await screen.findByText("Deleted Gym");
    await userEvent.click(within(message.closest(".toast") as HTMLElement).getByRole("button", { name: /^Undo:/ }));
    await waitFor(() => expect(undoStep).toHaveBeenCalledWith(8));
  });

  it("keeps field edits silent although the edit recorded an undo step (D98)", async () => {
    const edit = vi.fn(async () => edited("dw", 9));
    setup({ overrides: { editOccurrence: edit } });
    await openItem(/^Deep work/);
    await shows("Deep work");
    commitField(field("Start"), "10:30");
    await waitFor(() => expect(edit).toHaveBeenCalledWith("dw", "2026-10-13", "this", { start_min: 630 }));
    await tick();
    expect(document.querySelector(".toast")).toBeNull();
  });

  it("keeps the footer outside the scrolling body, with Delete first and a Tab hint", async () => {
    setup();
    await openItem(/^Gym/);
    await shows("Gym");
    const aside = screen.getByRole("complementary", { name: "Item details" });
    const footer = aside.querySelector("footer.dp-foot");
    expect(footer?.parentElement).toBe(aside);
    expect(aside.querySelector(".dp-body")?.contains(footer)).toBe(false);
    const del = within(footer as HTMLElement).getByRole("button", { name: "Delete series" });
    expect(del).toHaveClass("btn-ghost");
    expect(footer?.firstElementChild).toBe(del);
    expect(within(footer as HTMLElement).getByText("Tab").tagName).toBe("KBD");
  });

  it("asks before deleting a series, and Keep it cancels", async () => {
    const deleteItem = vi.fn(async () => ({ undo_step: null }));
    setup({ overrides: { deleteItem } });
    await openItem(/^Gym/);
    await shows("Gym");
    await userEvent.click(screen.getByRole("button", { name: "Delete series" }));
    expect(deleteItem).not.toHaveBeenCalled();
    const confirm = screen.getByRole("group", { name: "Confirm delete" });
    const keep = within(confirm).getByRole("button", { name: "Keep it" });
    expect(keep).toHaveFocus();
    await userEvent.click(keep);
    expect(screen.queryByRole("group", { name: "Confirm delete" })).toBeNull();
    expect(deleteItem).not.toHaveBeenCalled();

    await userEvent.click(screen.getByRole("button", { name: "Delete series" }));
    await userEvent.click(screen.getByRole("button", { name: "Yes, delete series" }));
    await waitFor(() => expect(deleteItem).toHaveBeenCalledWith("gym"));
    await waitFor(() => expect(panel()).toBeNull());
  });
});

describe("keyboard", () => {
  it("closes on Escape and gives focus back to the item", async () => {
    setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    await userEvent.keyboard("{Escape}");
    expect(panel()).toBeNull();
    expect(screen.getByRole("button", { name: /^Deep work/ })).toHaveFocus();
    expect(screen.getByRole("button", { name: /^Deep work/ })).not.toHaveAttribute("aria-current");
  });

  it("leaves a field on the first Escape and closes on the second", async () => {
    const edit = vi.fn(async () => edited("dw"));
    setup({ overrides: { editOccurrence: edit } });
    await openItem(/^Deep work/);
    await shows("Deep work");
    await userEvent.click(title());
    await userEvent.type(title(), "!");
    await userEvent.keyboard("{Escape}");
    expect(panel()).not.toBeNull();
    expect(title()).not.toHaveFocus();
    await waitFor(() => expect(edit).toHaveBeenCalledWith("dw", "2026-10-13", "this", { title: "Deep work!" }));
    await userEvent.keyboard("{Escape}");
    expect(panel()).toBeNull();
  });

  it("closes with the close button too", async () => {
    setup();
    await openItem(/^Deep work/);
    await userEvent.click(screen.getByRole("button", { name: "Close details" }));
    expect(panel()).toBeNull();
    expect(screen.getByRole("button", { name: /^Deep work/ })).toHaveFocus();
  });
});

describe("errors", () => {
  it("shows an api error inline, keeps the selection and puts the stored value back", async () => {
    const edit = vi.fn(async (): Promise<OccurrenceEdited> => {
      throw new ApiError("invalid", "title too long");
    });
    setup({ overrides: { editOccurrence: edit } });
    await openItem(/^Deep work/);
    await shows("Deep work");
    await userEvent.type(title(), "!{Enter}");
    const alert = await within(screen.getByRole("complementary", ASIDE)).findByRole("alert");
    expect(alert).toHaveTextContent("title too long");
    // The stored title is back at once (even with focus), so the field is not stuck on the rejected text.
    await waitFor(() => expect(title()).toHaveValue("Deep work"));
    expect(screen.getByRole("button", { name: /^Deep work/ })).toHaveAttribute("aria-current", "true");
    // The next action clears it.
    edit.mockImplementation(async () => edited("dw"));
    commitField(field("Start"), "10:00");
    await waitFor(() => expect(within(screen.getByRole("complementary", ASIDE)).queryByRole("alert")).toBeNull());
  });

  it("shows the error of a failed load of the item", async () => {
    setup({
      overrides: {
        getItem: async () => {
          throw new ApiError("internal", "database is locked");
        },
      },
    });
    await openItem(/^Deep work/);
    expect(await screen.findByRole("alert")).toHaveTextContent("database is locked");
  });
});
