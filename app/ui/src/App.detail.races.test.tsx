import { fireEvent, screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { ApiError, type Api, type Item, type Occurrence, type OccurrenceEdited } from "./lib/api";
import { deferred, tick } from "./test/async";
import {
  ASIDE,
  DW,
  GYM,
  commitField,
  field,
  gymOccurrence,
  openItem as open,
  renderQuickAddApp,
  shows,
  title,
} from "./test/detailPanel";
import { createFakeApi } from "./test/fakeApi";
import { deepWork, edited, makeItem, makeOccurrence } from "./test/fixtures";
import { renderApp } from "./test/renderApp";

/** Render with a mutable store behind `getItem`, so tests can script what an edit changed. */
function setup(overrides: Partial<Api> = {}, occurrences: Occurrence[] = [deepWork, gymOccurrence]) {
  const stored = new Map<string, Item>([DW, GYM].map((i) => [i.id, i]));
  const api = createFakeApi({
    occurrences,
    overrides: { getItem: async (id) => stored.get(id) ?? null, ...overrides },
  });
  return { ...renderApp({ api }), api, stored };
}

describe("edits queued for an item the user then leaves", () => {
  it("drops queued edits instead of applying them to the new selection", async () => {
    const first = deferred<OccurrenceEdited>();
    const edit = vi.fn(() => first.promise);
    setup({ editOccurrence: edit });
    await open(/^Deep work/);
    await shows("Deep work");
    commitField(field("Start"), "10:30"); // in flight
    commitField(field("End"), "12:00"); // queued behind it
    await open(/^Gym/);
    await shows("Gym");
    first.resolve(edited("dw"));
    await tick();
    expect(edit).toHaveBeenCalledTimes(1);
    expect(edit).toHaveBeenCalledWith("dw", "2026-10-13", "this", { start_min: 630 });
    expect(title()).toHaveValue("Gym");
  });

  it("still applies a queued edit when the user clicks the same item again", async () => {
    const first = deferred<OccurrenceEdited>();
    const edit = vi.fn().mockImplementationOnce(() => first.promise).mockResolvedValue(edited("dw"));
    setup({ editOccurrence: edit });
    await open(/^Deep work/);
    await shows("Deep work");
    commitField(field("Start"), "10:30");
    commitField(field("End"), "12:00");
    await userEvent.click(screen.getByRole("button", { name: /^Deep work/ }));
    first.resolve(edited("dw"));
    await waitFor(() => expect(edit).toHaveBeenCalledTimes(2));
  });

  it("computes the end from the start the earlier edit left behind", async () => {
    const first = deferred<OccurrenceEdited>();
    const edit = vi.fn().mockImplementationOnce(() => first.promise).mockResolvedValue(edited("dw"));
    const { stored } = setup({ editOccurrence: edit });
    await open(/^Deep work/);
    await shows("Deep work");
    commitField(field("Start"), "10:00");
    commitField(field("End"), "12:30");
    stored.set("dw", { ...DW, start_min: 600 });
    first.resolve(edited("dw"));
    // 10:00 to 12:30 is 150 minutes (from the old 9:00 start it would be 210).
    await waitFor(() => expect(edit).toHaveBeenLastCalledWith("dw", "2026-10-13", "this", { dur_min: 150 }));
  });

  it("lands a chained This-day edit on the copy the first one made", async () => {
    const edit = vi.fn().mockResolvedValueOnce(edited("gym-copy")).mockResolvedValue(edited("gym-copy"));
    const { stored } = setup({ editOccurrence: edit });
    stored.set("gym-copy", makeItem("gym-copy", { title: "Gym", detached_from: { series_id: "gym", date: "2026-10-13" } }));
    await open(/^Gym/);
    await shows("Gym");
    commitField(field("Start"), "10:00");
    commitField(field("End"), "11:00");
    await waitFor(() => expect(edit).toHaveBeenCalledTimes(2));
    expect(edit.mock.calls[0]?.[0]).toBe("gym");
    expect(edit.mock.calls[1]?.[0]).toBe("gym-copy");
  });
});

describe("results that arrive after the user moved on", () => {
  it("shows no error and keeps the new item loaded when the old edit fails late", async () => {
    const first = deferred<OccurrenceEdited>();
    const getItem = vi.fn(async (id: string) => (id === "dw" ? DW : id === "gym" ? GYM : null));
    setup({ editOccurrence: () => first.promise, getItem });
    await open(/^Deep work/);
    await shows("Deep work");
    commitField(field("Start"), "10:30");
    await open(/^Gym/);
    await shows("Gym");
    const loads = getItem.mock.calls.length;
    first.reject(new ApiError("invalid", "too late"));
    await tick();
    expect(within(screen.getByRole("complementary", ASIDE)).queryByRole("alert")).toBeNull();
    expect(title()).toHaveValue("Gym");
    expect(getItem.mock.calls.length).toBe(loads); // no reload of the old item
  });

  it("keeps the new selection when the old edit succeeds late, but reloads the range", async () => {
    const first = deferred<OccurrenceEdited>();
    const { api } = setup({ editOccurrence: () => first.promise });
    await open(/^Deep work/);
    await shows("Deep work");
    commitField(field("Start"), "10:30");
    await open(/^Gym/);
    await shows("Gym");
    const loads = api.occurrenceCalls.length;
    first.resolve(edited("dw-new"));
    await waitFor(() => expect(api.occurrenceCalls.length).toBeGreaterThan(loads));
    expect(title()).toHaveValue("Gym");
    expect(screen.getByRole("button", { name: /^Gym/ })).toHaveAttribute("aria-current", "true");
  });

  it("does not reset the scope chosen for the new selection when a late restore lands", async () => {
    const late = deferred<{ series_id: string; date: string }>();
    const copy = makeItem("copy", { title: "Copy", detached_from: { series_id: "gym", date: "2026-10-13" } });
    const copyOcc = makeOccurrence("copy", "2026-10-14", [540, 600], { title: "Copy" });
    const { stored } = setup({ restore: () => late.promise }, [copyOcc, gymOccurrence]);
    stored.set("copy", { ...copy, date: "2026-10-14" });
    await open(/^Copy/);
    await shows("Copy");
    await userEvent.click(screen.getByRole("button", { name: "Undo changes" }));
    await open(/^Gym/);
    await shows("Gym");
    await userEvent.click(screen.getByRole("radio", { name: "All days" }));
    late.resolve({ series_id: "gym", date: "2026-10-13" });
    await tick();
    expect(screen.getByRole("radio", { name: "All days" })).toBeChecked();
  });
});

describe("committing date and time fields", () => {
  it("does not commit on change while the field has focus, only on blur", async () => {
    const edit = vi.fn(async () => edited("dw"));
    setup({ editOccurrence: edit });
    await open(/^Deep work/);
    await shows("Deep work");
    field("Start").focus();
    fireEvent.change(field("Start"), { target: { value: "10:30" } });
    await tick();
    expect(edit).not.toHaveBeenCalled();
    field("Start").blur();
    await waitFor(() => expect(edit).toHaveBeenCalledWith("dw", "2026-10-13", "this", { start_min: 630 }));
  });

  it("commits a change that arrives without focus (a native picker), once", async () => {
    const edit = vi.fn(async () => edited("dw"));
    setup({ editOccurrence: edit });
    await open(/^Deep work/);
    await shows("Deep work");
    expect(field("Start")).not.toHaveFocus();
    fireEvent.change(field("Start"), { target: { value: "10:30" } });
    await waitFor(() => expect(edit).toHaveBeenCalledWith("dw", "2026-10-13", "this", { start_min: 630 }));
    fireEvent.blur(field("Start"));
    await tick();
    expect(edit).toHaveBeenCalledTimes(1);
  });

  it("puts the stored value back after Enter on a cleared field once it is left", async () => {
    const edit = vi.fn(async () => edited("dw"));
    setup({ editOccurrence: edit });
    await open(/^Deep work/);
    await shows("Deep work");
    field("Start").focus();
    fireEvent.change(field("Start"), { target: { value: "" } });
    await userEvent.keyboard("{Enter}");
    field("Start").blur();
    await waitFor(() => expect(field("Start")).toHaveValue("09:00"));
    expect(edit).not.toHaveBeenCalled();
  });

  it("commits on Enter once, even if a blur follows", async () => {
    const edit = vi.fn(async () => edited("dw"));
    setup({ editOccurrence: edit });
    await open(/^Deep work/);
    await shows("Deep work");
    field("End").focus();
    fireEvent.change(field("End"), { target: { value: "11:30" } });
    await userEvent.keyboard("{Enter}");
    fireEvent.blur(field("End"));
    await waitFor(() => expect(edit).toHaveBeenCalled());
    await tick();
    expect(edit).toHaveBeenCalledTimes(1);
    expect(edit).toHaveBeenCalledWith("dw", "2026-10-13", "this", { dur_min: 150 });
  });

  it("does not overwrite what is typed in a field when another edit's result lands", async () => {
    const first = deferred<OccurrenceEdited>();
    const edit = vi.fn(() => first.promise);
    const { stored } = setup({ editOccurrence: edit });
    await open(/^Deep work/);
    await shows("Deep work");
    field("Start").focus();
    commitField(field("Start"), "10:30"); // sent, held in flight
    field("End").focus();
    fireEvent.change(field("End"), { target: { value: "13:00" } });
    stored.set("dw", { ...DW, start_min: 630 }); // the refresh would show an end of 12:30
    first.resolve(edited("dw"));
    await waitFor(() => expect(field("Start")).toHaveValue("10:30"));
    expect(field("End")).toHaveValue("13:00");
  });

  it("does not overwrite a title being typed when another edit's result lands", async () => {
    const first = deferred<OccurrenceEdited>();
    const edit = vi.fn(() => first.promise);
    const { stored } = setup({ editOccurrence: edit });
    await open(/^Deep work/);
    await shows("Deep work");
    commitField(field("Start"), "10:30"); // in flight
    title().focus();
    await userEvent.type(title(), " notes");
    stored.set("dw", { ...DW, title: "Deep work (renamed elsewhere)", start_min: 630 });
    first.resolve(edited("dw"));
    await waitFor(() => expect(field("Start")).toHaveValue("10:30"));
    expect(title()).toHaveValue("Deep work notes");
    expect(edit).toHaveBeenCalledTimes(1); // typing alone sent nothing
  });

  it("shows the stored value in a focused field the user has not edited", async () => {
    const first = deferred<OccurrenceEdited>();
    const { stored } = setup({ editOccurrence: () => first.promise });
    await open(/^Deep work/);
    await shows("Deep work");
    commitField(field("Start"), "10:00"); // held in flight
    field("End").focus(); // tabbed to, not edited
    stored.set("dw", { ...DW, start_min: 600, dur_min: 120 }); // the end is now 12:00
    first.resolve(edited("dw"));
    await waitFor(() => expect(field("End")).toHaveValue("12:00"));
    expect(field("End")).toHaveFocus();
  });

  it("does not send a title that was only tabbed through while a refresh landed", async () => {
    const edit = vi.fn(async () => edited("dw"));
    const { stored } = setup({ editOccurrence: edit });
    await open(/^Deep work/);
    await shows("Deep work");
    title().focus();
    stored.set("dw", { ...DW, title: "Renamed" });
    commitField(field("Start"), "09:00"); // looks at the item again
    await tick();
    title().blur();
    await tick();
    expect(edit).not.toHaveBeenCalled();
  });

  it("leaves a field alone that was only tabbed through while a refresh landed", async () => {
    const edit = vi.fn(async () => edited("dw"));
    const { stored } = setup({ editOccurrence: edit });
    await open(/^Deep work/);
    await shows("Deep work");
    field("End").focus();
    stored.set("dw", { ...DW, dur_min: 180 }); // an edit elsewhere lands (end 12:00 now)
    commitField(field("Start"), "09:00"); // same value: nothing sent, but forces a look
    field("End").blur();
    await tick();
    expect(edit).not.toHaveBeenCalled();
  });

  it("raises no error when the user opens another item while a commit is in flight", async () => {
    const first = deferred<OccurrenceEdited>();
    setup({ editOccurrence: () => first.promise });
    await open(/^Deep work/);
    await shows("Deep work");
    field("Start").focus();
    fireEvent.change(field("Start"), { target: { value: "10:30" } });
    field("Start").blur(); // commit starts
    await open(/^Gym/);
    await shows("Gym");
    first.resolve(edited("dw"));
    await tick(); // an unhandled rejection from a stale read would fail the run
    expect(title()).toHaveValue("Gym");
  });
});

describe("focus", () => {
  it("keeps focus on the command line when quick-add opens the panel", async () => {
    renderQuickAddApp();
    const input = screen.getByRole("combobox", { name: "Quick add" });
    await userEvent.type(input, "deep work{Enter}");
    await shows("Deep work");
    expect(input).toHaveFocus();
  });

  it("moves focus to the calendar after Skip and after Delete", async () => {
    setup({ skip: async () => undefined, deleteItem: async () => ({ undo_step: null }) });
    await open(/^Gym/);
    await shows("Gym");
    await userEvent.click(screen.getByRole("button", { name: "Skip this day" }));
    await waitFor(() => expect(screen.queryByRole("complementary", ASIDE)).toBeNull());
    expect(screen.getByRole("main")).toHaveFocus();

    await open(/^Deep work/);
    await shows("Deep work");
    await userEvent.click(screen.getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(screen.queryByRole("complementary", ASIDE)).toBeNull());
    expect(screen.getByRole("main")).toHaveFocus();
  });

  it("names the focused heading with the item title", async () => {
    setup();
    await open(/^Deep work/);
    await shows("Deep work");
    const heading = within(screen.getByRole("complementary", ASIDE)).getByRole("heading", { level: 2 });
    expect(heading).toHaveAccessibleName("Event: Deep work");
    expect(heading).toHaveFocus();
  });

  it("cancels the delete confirmation on Escape without closing the panel", async () => {
    setup();
    await open(/^Gym/);
    await shows("Gym");
    await userEvent.click(screen.getByRole("button", { name: "Delete series" }));
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("group", { name: "Confirm delete" })).toBeNull();
    expect(screen.getByRole("complementary", ASIDE)).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("button", { name: "Delete series" })).toHaveFocus());
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("complementary", ASIDE)).toBeNull();
  });
});

describe("moving the series start", () => {
  it("shows the first day the series really occurs on, not just the first the rule allows", async () => {
    // Thu 15 Oct is the series' first real day from Wed 14 Oct: the 14th is skipped or detached in the store.
    const thursday = makeOccurrence("gym", "2026-10-15", [540, 600], { title: "Gym", recurring: true });
    const setStart = vi.fn(async () => undefined);
    const { stored } = setup({ setSeriesStart: setStart }, [gymOccurrence, thursday]);
    await open(/^Gym, Tue/);
    await shows("Gym");
    await userEvent.click(screen.getByRole("radio", { name: "All days" }));
    stored.set("gym", { ...GYM, date: "2026-10-14", recur: "daily" });
    commitField(field("Repeats from"), "2026-10-14");
    await waitFor(() => expect(setStart).toHaveBeenCalledWith("gym", "2026-10-14"));
    await waitFor(() => expect(screen.getByText(/^Thursday, October 15/)).toBeInTheDocument());
  });
});

describe("settling after an action", () => {
  it("does not let a load started by a re-click overwrite the item a This-day edit selected", async () => {
    const edit = deferred<OccurrenceEdited>();
    const reload = deferred<Item>();
    const copy = makeItem("gym-copy", { title: "Gym copy", detached_from: { series_id: "gym", date: "2026-10-13" } });
    let gymLoads = 0;
    setup({
      editOccurrence: () => edit.promise,
      getItem: async (id) => {
        if (id === "gym-copy") return copy;
        gymLoads++;
        return gymLoads === 1 ? GYM : reload.promise; // the load of the re-click is held
      },
    });
    await open(/^Gym/);
    await shows("Gym");
    commitField(field("Start"), "10:00"); // edit in flight
    await userEvent.click(screen.getByRole("button", { name: /^Gym/ })); // same item: starts a load
    edit.resolve(edited("gym-copy"));
    await shows("Gym copy");
    reload.resolve(GYM); // arrives late with the series
    await tick();
    expect(title()).toHaveValue("Gym copy");
    expect(screen.getByText("Changed from its repeating series.")).toBeInTheDocument();
  });

  it("reloads the range and shows the error when the item read after a successful edit fails", async () => {
    const getItem = vi.fn(async (id: string) => {
      if (id === "gym-copy") throw new ApiError("internal", "read failed");
      return id === "gym" ? GYM : null;
    });
    const { api } = setup({ editOccurrence: async () => edited("gym-copy"), getItem });
    await open(/^Gym/);
    await shows("Gym");
    const loads = api.occurrenceCalls.length;
    commitField(field("Start"), "10:00");
    expect(await screen.findByRole("alert")).toHaveTextContent("read failed");
    expect(api.occurrenceCalls.length).toBeGreaterThan(loads);
    // The panel is on the copy the edit made, not the series; its item could not be read.
    expect(getItem).toHaveBeenLastCalledWith("gym-copy");
    expect(screen.queryByRole("textbox", { name: "Title" })).toBeNull();
  });

  it("finds a first occurrence more than 35 days after the series start", async () => {
    const far = makeOccurrence("gym", "2026-12-15", [540, 600], { title: "Gym", recurring: true });
    const { stored } = setup({ setSeriesStart: async () => undefined }, [gymOccurrence, far]);
    await open(/^Gym, Tue/);
    await shows("Gym");
    await userEvent.click(screen.getByRole("radio", { name: "All days" }));
    stored.set("gym", { ...GYM, date: "2026-10-14", recur: "daily" });
    commitField(field("Repeats from"), "2026-10-14");
    await waitFor(() => expect(screen.getByText(/^Tuesday, December 15/)).toBeInTheDocument());
  });

  it("stays on the loaded day when a new repeat rule lists no occurrence", async () => {
    // Weekly from Sat 10 Oct, shown on Sat 17 Oct; "Weekdays" has no such day and the range lists none.
    const saturday = makeOccurrence("sat", "2026-10-17", [540, 600], { title: "Sat", recurring: true });
    const series = makeItem("sat", { title: "Sat", date: "2026-10-10", recur: "weekly" });
    const { stored } = setup({ setRecur: async () => undefined }, [saturday]);
    stored.set("sat", series);
    await open(/^Sat, Sat/);
    await shows("Sat");
    stored.set("sat", { ...series, recur: "weekdays" });
    await userEvent.selectOptions(field("Repeat"), "weekdays");
    await waitFor(() => expect(screen.getByText("Saturday, October 17 · repeats weekdays")).toBeInTheDocument());
    expect(screen.getByRole("complementary", ASIDE)).toBeInTheDocument();
  });
});
