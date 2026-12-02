import { fireEvent, screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { ApiError, type Item, type Occurrence } from "./lib/api";
import { deferred, tick } from "./test/async";
import { DW, GYM, commitField, field, gymOccurrence, openItem, shows } from "./test/detailPanel";
import { deepWork, makeItem, makeOccurrence } from "./test/fixtures";
import { createLoggedApi } from "./test/loggedApi";
import { renderApp } from "./test/renderApp";

/** Tuesday 13 October 2026 at the given time, in epoch milliseconds. */
const tue = (h: number, m: number, s = 0) => new Date(2026, 9, 13, h, m, s).getTime();

interface SetupOptions {
  items?: Item[];
  occurrences?: Occurrence[];
  /** The instant the app and the fake backend read as now; defaults to Tue 13 Oct 10:00. */
  now?: { ms: number };
  overrides?: Parameters<typeof createLoggedApi>[0]["overrides"];
}

function setup(options: SetupOptions = {}) {
  const now = options.now ?? { ms: tue(10, 0) };
  const logged = createLoggedApi({
    items: options.items ?? [DW, GYM],
    occurrences: options.occurrences ?? [deepWork, gymOccurrence],
    nowMs: () => now.ms,
    overrides: options.overrides,
  });
  const rendered = renderApp({ api: logged.api, clock: () => new Date(now.ms) });
  return { ...rendered, ...logged, now };
}

/** The text of the plan and actual cells of the grid's Time row. */
const timeRow = () => {
  const row = within(screen.getByRole("table", { name: "Plan and actual" }))
    .getByRole("rowheader", { name: "Time" })
    .closest("tr");
  return Array.from(row?.querySelectorAll("td") ?? []).map((td) => td.textContent ?? "");
};

describe("plan and actual grid", () => {
  it("shows the planned range and no actual yet", async () => {
    setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    expect(timeRow()).toEqual(["9–11am", "Not logged"]);
    expect(screen.getByText("Planned 2h")).toBeInTheDocument();
    expect(screen.queryByRole("rowheader", { name: "Duration" })).toBeNull();
  });

  it("has Plan and Actual column headers, none of them an inline-block eyebrow", async () => {
    setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    const table = screen.getByRole("table", { name: "Plan and actual" });
    const heads = within(table).getAllByRole("columnheader");
    expect(heads.map((h) => h.textContent)).toEqual(["Plan", "Actual"]);
    for (const h of heads) expect(h).not.toHaveClass("eyebrow");
  });

  it("badges the header Logged only once there is an actual", async () => {
    const { actuals } = setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    const top = () => screen.getByRole("complementary", { name: "Item details" }).querySelector(".dp-top");
    expect(within(top() as HTMLElement).queryByText("Logged")).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Close details" }));
    actuals.set("dw@2026-10-13", { start: 550, end: 660 });
    await openItem(/^Deep work/);
    await waitFor(() => expect(within(top() as HTMLElement).getByText("Logged")).toHaveClass("badge-success"));
  });

  it("writes the actual range with the start's difference and sums up in words", async () => {
    const { actuals } = setup();
    actuals.set("dw@2026-10-13", { start: 550, end: 660 });
    await openItem(/^Deep work/);
    await waitFor(() => expect(timeRow()).toEqual(["9–11am", "9:10–11am+10m from the planned start"]));
    expect(screen.getByText("Actual 1h 50m. Started 10m late, ran 10m short.")).toBeInTheDocument();
    expect(field("Actual start")).toHaveValue("09:10");
    expect(field("Actual end")).toHaveValue("11:00");
  });

  it("calls a difference under three minutes on time", async () => {
    const { actuals } = setup();
    actuals.set("dw@2026-10-13", { start: 541, end: 661 });
    await openItem(/^Deep work/);
    expect(await screen.findByText("Actual 2h. Started on time, ran as planned.")).toBeInTheDocument();
  });
});

describe("typing an actual", () => {
  it("sends nothing until both times are there, and keeps the first meanwhile", async () => {
    const { calls } = setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    commitField(field("Actual start"), "09:10");
    await tick();
    expect(calls("setActual")).toEqual([]);
    expect(field("Actual start")).toHaveValue("09:10");
    commitField(field("Actual end"), "11:00");
    await waitFor(() => expect(calls("setActual")).toContainEqual(["dw", "2026-10-13", 550, 660]));
    await waitFor(() => expect(screen.getByText(/^Actual 1h 50m/)).toBeInTheDocument());
    expect(timeRow()[1]).toMatch(/^9:10–11am\+10m/);
  });

  it("sends the snapped start and wrapped end", async () => {
    const late = makeItem("late", { title: "Late", start_min: 1410, dur_min: 60 }); // 23:30 to 00:30
    const { calls } = setup({
      items: [late],
      occurrences: [makeOccurrence("late", "2026-10-13", [1410, 1470], { title: "Late" })],
    });
    await openItem(/^Late/);
    await shows("Late");
    commitField(field("Actual start"), "23:40");
    commitField(field("Actual end"), "00:20");
    await waitFor(() => expect(calls("setActual")).toContainEqual(["late", "2026-10-13", 1420, 1460]));
  });

  it("changing one field of a logged actual sends it with the other", async () => {
    const { calls, actuals } = setup();
    actuals.set("dw@2026-10-13", { start: 540, end: 660 });
    await openItem(/^Deep work/);
    await waitFor(() => expect(field("Actual end")).toHaveValue("11:00"));
    commitField(field("Actual end"), "11:30");
    await waitFor(() => expect(calls("setActual")).toContainEqual(["dw", "2026-10-13", 540, 690]));
  });

  it("clears the actual", async () => {
    const { actuals } = setup();
    actuals.set("dw@2026-10-13", { start: 550, end: 660 });
    await openItem(/^Deep work/);
    await userEvent.click(await screen.findByRole("button", { name: "Clear actual" }));
    await waitFor(() => expect(actuals.size).toBe(0));
    await waitFor(() => expect(timeRow()).toEqual(["9–11am", "Not logged"]));
    expect(field("Actual start")).toHaveValue("");
    expect(screen.queryByRole("button", { name: "Clear actual" })).toBeNull();
    expect(screen.getByText("Planned 2h")).toBeInTheDocument();
  });

  it("offers Clear actual only when there is one", async () => {
    setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    expect(screen.queryByRole("button", { name: "Clear actual" })).toBeNull();
  });

  it("shows a rejected actual inline and puts the stored times back", async () => {
    setup({
      overrides: {
        setActual: async () => {
          throw new ApiError("invalid", "the end must be after the start");
        },
      },
    });
    await openItem(/^Deep work/);
    await shows("Deep work");
    commitField(field("Actual start"), "09:10");
    commitField(field("Actual end"), "09:10");
    expect(await screen.findByRole("alert")).toHaveTextContent("the end must be after the start");
    await waitFor(() => expect(field("Actual start")).toHaveValue(""));
    expect(field("Actual end")).toHaveValue("");
  });

  it("titles the section with the day for a repeating item", async () => {
    setup();
    await openItem(/^Gym/);
    await shows("Gym");
    expect(screen.getByRole("heading", { name: "Actual on Tue, Oct 13" })).toBeInTheDocument();
    expect(screen.getByText("Use Start and Stop live, or type the times in afterward.")).toBeInTheDocument();
  });

  it("titles the section plainly for a one-off", async () => {
    setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    expect(screen.getByRole("heading", { name: "Actual" })).toBeInTheDocument();
  });
});

describe("drafts", () => {
  it("keeps a half-entered actual start through a note save", async () => {
    const { notes, actuals } = setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    commitField(field("Actual start"), "09:10");
    await tick();
    expect(field("Actual start")).toHaveValue("09:10");
    await userEvent.type(screen.getByRole("textbox", { name: "Notes" }), "Room 4");
    await userEvent.tab(); // saves the note, which reads the stored data again
    await waitFor(() => expect(notes.get("dw@")).toBe("Room 4"));
    await tick();
    expect(field("Actual start")).toHaveValue("09:10");
    expect(actuals.size).toBe(0);
  });
});

describe("Start now", () => {
  it("is offered for yesterday, today and tomorrow, not for a day further away", async () => {
    const friday = makeOccurrence("fri", "2026-10-16", [540, 600], { title: "Friday" });
    const wedKey = makeOccurrence("wed", "2026-10-14", [540, 600], { title: "Wednesday" });
    setup({
      items: [makeItem("fri", { title: "Friday", date: "2026-10-16" }), makeItem("wed", { title: "Wednesday", date: "2026-10-14" })],
      occurrences: [friday, wedKey],
      now: { ms: tue(10, 0) },
    });
    await openItem(/^Wednesday, Wed/);
    await shows("Wednesday");
    expect(screen.getByRole("button", { name: "Start now" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: /^Friday, Fri/ }));
    await shows("Friday");
    expect(screen.queryByRole("button", { name: "Start now" })).toBeNull();
  });
});

describe("focus after the buttons", () => {
  it("moves to Stop after Start now, and back to Start now after Stop", async () => {
    setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    screen.getByRole("button", { name: "Start now" }).focus();
    await userEvent.keyboard("{Enter}");
    const stop = await screen.findByRole("button", { name: "Stop" });
    await waitFor(() => expect(stop).toHaveFocus());
    await userEvent.keyboard("{Enter}");
    const start = await screen.findByRole("button", { name: "Start now" });
    await waitFor(() => expect(start).toHaveFocus());
  });

  it("moves from Clear actual to Start now", async () => {
    const { actuals } = setup();
    actuals.set("dw@2026-10-13", { start: 550, end: 660 });
    await openItem(/^Deep work/);
    const clear = await screen.findByRole("button", { name: "Clear actual" });
    clear.focus();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(screen.getByRole("button", { name: "Start now" })).toHaveFocus());
  });

  it("moves from Clear actual to Actual start when Start now is not offered", async () => {
    const far = makeItem("far", { title: "Far", date: "2026-10-16" });
    const { actuals } = setup({
      items: [far],
      occurrences: [makeOccurrence("far", "2026-10-16", [540, 600], { title: "Far" })],
    });
    actuals.set("far@2026-10-16", { start: 550, end: 600 });
    await openItem(/^Far/);
    const clear = await screen.findByRole("button", { name: "Clear actual" });
    clear.focus();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(field("Actual start")).toHaveFocus());
  });

  it("leaves focus alone when the user moved on while the action ran", async () => {
    const hold = deferred<null>();
    setup({ overrides: { startTimer: () => hold.promise } });
    await openItem(/^Deep work/);
    await shows("Deep work");
    await userEvent.click(screen.getByRole("button", { name: "Start now" }));
    field("Actual start").focus();
    hold.resolve(null);
    await tick();
    expect(field("Actual start")).toHaveFocus();
  });
});

describe("timer", () => {
  it("starts on this occurrence, shows the running line and a striped fill, and stops into an actual", async () => {
    const { calls, now, running, actuals } = setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    now.ms = tue(9, 5);
    await userEvent.click(screen.getByRole("button", { name: "Start now" }));
    await waitFor(() => expect(calls("startTimer")).toContainEqual(["dw", "2026-10-13"]));
    expect(await screen.findByText(/Running since 9:05am/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Start now" })).toBeNull();
    expect(running()?.itemId).toBe("dw");
    await waitFor(() => expect(document.querySelector(".wk-fill--running")).not.toBeNull());
    expect(timeRow()[1]).toMatch(/^9:05am–now\+5m/);

    now.ms = tue(9, 30);
    await userEvent.click(screen.getByRole("button", { name: "Stop" }));
    await waitFor(() => expect(screen.queryByText(/Running since/)).toBeNull());
    expect(actuals.get("dw@2026-10-13")).toEqual({ start: 545, end: 570 });
    expect(field("Actual start")).toHaveValue("09:05");
    expect(field("Actual end")).toHaveValue("09:30");
    expect(document.querySelector(".wk-fill--running")).toBeNull();
    expect(document.querySelector(".wk-fill")).not.toBeNull();
    expect(screen.getByRole("button", { name: "Clear actual" })).toBeInTheDocument();
  });

  it("logging an actual by hand stops the timer on that occurrence", async () => {
    const { now, running } = setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    now.ms = tue(9, 5);
    await userEvent.click(screen.getByRole("button", { name: "Start now" }));
    await screen.findByText(/Running since/);
    commitField(field("Actual start"), "09:00");
    commitField(field("Actual end"), "09:20");
    await waitFor(() => expect(screen.queryByText(/Running since/)).toBeNull());
    expect(running()).toBeNull();
  });

  it("runs on one item only: starting another stops the first", async () => {
    const { now, running } = setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    now.ms = tue(9, 5);
    await userEvent.click(screen.getByRole("button", { name: "Start now" }));
    await screen.findByText(/Running since/);

    now.ms = tue(9, 40);
    await userEvent.click(screen.getByRole("button", { name: /^Gym/ }));
    await shows("Gym");
    expect(screen.queryByText(/Running since/)).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Start now" }));
    await screen.findByText(/Running since 9:40am/);
    expect(running()?.itemId).toBe("gym");
    await waitFor(() => expect(document.querySelectorAll(".wk-fill--running")).toHaveLength(1));

    await userEvent.click(screen.getByRole("button", { name: /^Deep work/ }));
    await shows("Deep work");
    expect(screen.queryByText(/Running since/)).toBeNull();
    expect(screen.getByRole("button", { name: "Start now" })).toBeInTheDocument();
    expect(field("Actual start")).toHaveValue("09:05");
  });

  it("shows a refused start inline", async () => {
    setup({
      overrides: {
        startTimer: async () => {
          throw new ApiError("not_an_occurrence", "no occurrence that day");
        },
      },
    });
    await openItem(/^Deep work/);
    await shows("Deep work");
    await userEvent.click(screen.getByRole("button", { name: "Start now" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("no occurrence that day");
    expect(screen.queryByText(/Running since/)).toBeNull();
  });
});

describe("a running timer follows the minute clock", () => {
  it("ages the elapsed time, the summary and the fill each minute", async () => {
    vi.useFakeTimers();
    try {
      const call = makeItem("call", { title: "Call", start_min: 840, dur_min: 60 });
      const now = { ms: new Date(2026, 9, 13, 14, 5, 0).getTime() };
      const logged = createLoggedApi({
        items: [call],
        occurrences: [makeOccurrence("call", "2026-10-13", [840, 900], { title: "Call" })],
        nowMs: () => now.ms,
      });
      logged.api.startTimer("call", "2026-10-13");
      renderApp({ api: logged.api, clock: () => new Date(now.ms) });
      const flush = () => vi.advanceTimersByTimeAsync(10);
      await flush();
      fireEvent.click(screen.getByRole("button", { name: /^Call/ }));
      await flush();
      expect(screen.getByText(/Running since 2:05pm/)).toHaveTextContent("Running since 2:05pm, 0m");
      expect(screen.getByText("Actual so far 1m")).toBeInTheDocument();
      const fill = () => document.querySelector<HTMLElement>(".wk-fill--running");
      expect(fill()).not.toBeNull();
      expect(parseFloat(fill()?.style.height ?? "")).toBeCloseTo(0.6);

      now.ms = new Date(2026, 9, 13, 14, 30, 0).getTime();
      await vi.advanceTimersByTimeAsync(25 * 60_000);
      expect(screen.getByText(/Running since 2:05pm/)).toHaveTextContent("Running since 2:05pm, 25m");
      expect(screen.getByText("Actual so far 25m")).toBeInTheDocument();
      expect(parseFloat(fill()?.style.height ?? "")).toBeCloseTo(15);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("notes", () => {
  it("has one note for a one-off", async () => {
    setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    const note = screen.getByRole("textbox", { name: "Notes" });
    expect(note).toHaveAttribute("placeholder", "Address, links, what you did…");
    expect(screen.queryByLabelText("This day")).toBeNull();
    expect(screen.queryByLabelText("Every day")).toBeNull();
  });

  it("has a day note and a series note for a repeating item", async () => {
    const { notes } = setup();
    notes.set("gym@", "Bring towel");
    notes.set("gym@2026-10-13", "Leg day");
    await openItem(/^Gym/);
    await shows("Gym");
    expect(screen.getByLabelText("This day")).toHaveAttribute("placeholder", "Only for Tue, Oct 13");
    expect(screen.getByLabelText("Every day")).toHaveAttribute("placeholder", "Shown on every repeat");
    await waitFor(() => expect(screen.getByLabelText("This day")).toHaveValue("Leg day"));
    expect(screen.getByLabelText("Every day")).toHaveValue("Bring towel");
  });

  it("saves a note when the field is left", async () => {
    const { calls, notes } = setup();
    await openItem(/^Deep work/);
    await shows("Deep work");
    const note = screen.getByRole("textbox", { name: "Notes" });
    await userEvent.type(note, "Room 4");
    expect(calls("setNote")).toEqual([]);
    await userEvent.tab();
    await waitFor(() => expect(calls("setNote")).toContainEqual(["dw", null, "Room 4"]));
    expect(notes.get("dw@")).toBe("Room 4");
    await userEvent.type(note, "{Enter}second line");
    expect(note).toHaveValue("Room 4\nsecond line");
    expect(calls("setNote")).toHaveLength(1); // Enter adds a line, it does not save
  });

  it("saves the day note and the series note separately", async () => {
    const { calls } = setup();
    await openItem(/^Gym/);
    await shows("Gym");
    await userEvent.type(screen.getByLabelText("This day"), "Leg day");
    await userEvent.type(screen.getByLabelText("Every day"), "Towel");
    await userEvent.tab();
    await waitFor(() => expect(calls("setNote")).toHaveLength(2));
    expect(calls("setNote")).toContainEqual(["gym", "2026-10-13", "Leg day"]);
    expect(calls("setNote")).toContainEqual(["gym", null, "Towel"]);
  });

  it("removes a note that was emptied", async () => {
    const { calls, notes } = setup();
    notes.set("dw@", "Room 4");
    await openItem(/^Deep work/);
    const note = screen.getByRole("textbox", { name: "Notes" });
    await waitFor(() => expect(note).toHaveValue("Room 4"));
    await userEvent.clear(note);
    await userEvent.tab();
    await waitFor(() => expect(calls("clearNote")).toContainEqual(["dw", null]));
    expect(notes.has("dw@")).toBe(false);
  });

  it("does not send a note that was not changed", async () => {
    const { calls, notes } = setup();
    notes.set("dw@", "Room 4");
    await openItem(/^Deep work/);
    const note = screen.getByRole("textbox", { name: "Notes" });
    await waitFor(() => expect(note).toHaveValue("Room 4"));
    await userEvent.click(note);
    await userEvent.tab();
    await tick();
    expect(calls("setNote")).toEqual([]);
  });

  it("never overwrites a note being typed when the stored notes are read again", async () => {
    const save = deferred<void>();
    const { notes } = setup({
      overrides: { setNote: async (id, date, body) => {
        await save.promise;
        notes.set(`${id}@${date ?? ""}`, body);
      } },
    });
    await openItem(/^Gym/);
    await shows("Gym");
    const day = screen.getByLabelText("This day") as HTMLTextAreaElement;
    const series = screen.getByLabelText("Every day") as HTMLTextAreaElement;
    await userEvent.type(day, "Leg day");
    await userEvent.click(series); // leaving the day note saves it, held in flight
    await userEvent.type(series, "Tow");
    notes.set("gym@", "changed elsewhere");
    save.resolve();
    await waitFor(() => expect(notes.get("gym@2026-10-13")).toBe("Leg day"));
    await tick();
    expect(series).toHaveFocus();
    expect(series).toHaveValue("Tow");
    expect(day).toHaveValue("Leg day");
  });

  it("shows a rejected note inline and puts the stored text back", async () => {
    setup({
      overrides: {
        setNote: async () => {
          throw new ApiError("internal", "disk full");
        },
      },
    });
    await openItem(/^Deep work/);
    await shows("Deep work");
    const note = screen.getByRole("textbox", { name: "Notes" });
    await userEvent.type(note, "Room 4");
    await userEvent.tab();
    expect(await screen.findByRole("alert")).toHaveTextContent("disk full");
    await waitFor(() => expect(note).toHaveValue(""));
  });
});

describe("a timer across midnight", () => {
  const night = makeItem("night", { title: "Night shift", start_min: 1350, dur_min: 60 }); // 22:30 to 23:30 on Tue
  const nightOccurrence = makeOccurrence("night", "2026-10-13", [1350, 1410], { title: "Night shift" });
  const wedAt = (h: number, m: number) => new Date(2026, 9, 14, h, m).getTime();

  it("keeps counting from yesterday evening", async () => {
    const now = { ms: tue(23, 0) };
    const logged = createLoggedApi({ items: [night], occurrences: [nightOccurrence], nowMs: () => now.ms });
    await logged.api.startTimer("night", "2026-10-13");
    now.ms = wedAt(1, 30);
    renderApp({ api: logged.api, clock: () => new Date(now.ms) });
    await openItem(/^Night shift/);
    expect(await screen.findByText(/Running since 11pm/)).toHaveTextContent("Running since 11pm, 2h 30m");
    expect(screen.getByText("Actual so far 2h 30m")).toBeInTheDocument();
    expect(timeRow()[1]).toMatch(/^11pm–now\+30m/);
    expect(document.querySelector(".wk-fill--running")).not.toBeNull();
  });

  it("offers Start now for yesterday's occurrence", async () => {
    const now = { ms: wedAt(1, 30) };
    const logged = createLoggedApi({ items: [night], occurrences: [nightOccurrence], nowMs: () => now.ms });
    renderApp({ api: logged.api, clock: () => new Date(now.ms) });
    await openItem(/^Night shift/);
    await shows("Night shift");
    expect(screen.getByRole("button", { name: "Start now" })).toBeInTheDocument();
  });
});
