/**
 * Logging a night that starts after midnight (M4-07, D52). The clock stands at
 * 02:00 on Tuesday 13 October: the night that is going on is the one dated
 * Monday 12, which the plugin plans as 23:00 to 07:00 and which is still
 * proposed (or stored) this morning.
 */
import { fireEvent, screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { QuickReading } from "./lib/api";
import { ASIDE, commitField, field } from "./test/detailPanel";
import { nightBand, renderNights, standingNight, storedNight, tuesday } from "./test/nights";
import { createFakeApi } from "./test/fakeApi";
import { edited } from "./test/fixtures";
import { COMMANDS } from "./test/slashFixtures";
import { renderApp } from "./test/renderApp";

const MON = "2026-10-12";
const TUE = "2026-10-13";

const card = () => screen.getByRole("dialog");
const panel = () => screen.getByRole("complementary", ASIDE);

/** Last night's and tonight's stored nights, both planned 23:00 to 07:00 (or from `start`). */
const bothNights = (start?: number) => [storedNight("n12", MON, start), storedNight("n13", TUE, start)];

/** The id of the band of a standing night. */
const ghost = (date: string) => `proposal:core-sleep:sleep:${date}`;

/** Open the standing night of `date` from its band, and type `start` and `end` into its card. */
const typeIntoGhost = async (date: string, start: string, end: string) => {
  await userEvent.click(await nightBand(ghost(date)));
  fireEvent.input(within(card()).getByLabelText("Actual start"), { target: { value: start } });
  fireEvent.input(within(card()).getByLabelText("Actual end"), { target: { value: end } });
};

/** Press Log actual on the open card. */
const logGhost = () => userEvent.click(within(card()).getByRole("button", { name: "Log actual" }));

/** Open tonight's night (dated Tuesday) from its band. */
const openTonight = async () => {
  await userEvent.click(await nightBand("n13"));
  await screen.findByRole("complementary", ASIDE);
};

describe("actual_after_midnight_logs_last_night", () => {
  it("logs a start typed after midnight on tonight's stored night to last night's", async () => {
    const { calls } = renderNights({ stored: bothNights() });
    await openTonight();
    commitField(field("Actual start"), "02:00");
    expect(await screen.findByText("Logs to the night of Mon 12")).toBeInTheDocument();
    commitField(field("Actual end"), "09:30");
    await waitFor(() => expect(calls("setActual")).toEqual([["n12", MON, 1560, 2010]]));
    // The panel follows: it is on last night now, which says so and shows the start on the day it falls on.
    await waitFor(() => expect(within(panel()).getByText("Night of Mon 12")).toBeInTheDocument());
    expect(field("Actual start")).toHaveValue("02:00");
    expect(within(panel()).getAllByText("(Tue)").length).toBeGreaterThan(0);
  });

  it("keeps tonight's night when last night is already logged", async () => {
    const { calls, actuals } = renderNights({ stored: bothNights() });
    actuals.set(`n12@${MON}`, { start: 1400, end: 1860 });
    await openTonight();
    commitField(field("Actual start"), "02:00");
    commitField(field("Actual end"), "09:30");
    await waitFor(() => expect(calls("setActual")).toEqual([["n13", TUE, 1560, 2010]]));
    expect(screen.queryByText(/Logs to the night of/)).toBeNull();
  });

  it("keeps tonight's night for an evening start", async () => {
    const { calls } = renderNights({ stored: bothNights() });
    await openTonight();
    commitField(field("Actual start"), "23:30");
    commitField(field("Actual end"), "07:00");
    await waitFor(() => expect(calls("setActual")).toEqual([["n13", TUE, 1410, 1860]]));
  });

  it("logs on the night of the day it was opened from when that night is not tonight's", async () => {
    const { calls } = renderNights({
      stored: bothNights(),
      now: new Date(2026, 9, 14, 9, 0).getTime(),
    });
    await userEvent.click(await nightBand("n13"));
    await screen.findByRole("complementary", ASIDE);
    // It is Wednesday morning: Tuesday's night began last evening, and 02:00 was today.
    commitField(field("Actual start"), "02:00");
    commitField(field("Actual end"), "09:30");
    await waitFor(() => expect(calls("setActual")).toEqual([["n13", TUE, 1560, 2010]]));
  });

  it("logs a ghost night's start typed after midnight to last night's ghost", async () => {
    const { acceptProposal } = renderNights({ proposals: [standingNight(MON), standingNight(TUE)] });
    await userEvent.click(await nightBand(ghost(TUE)));
    expect(card()).toHaveTextContent("Night of Tue 13");
    fireEvent.input(within(card()).getByLabelText("Actual start"), { target: { value: "02:00" } });
    fireEvent.input(within(card()).getByLabelText("Actual end"), { target: { value: "09:30" } });
    expect(within(card()).getByText("Logs to the night of Mon 12")).toBeInTheDocument();
    await logGhost();
    await waitFor(() => expect(acceptProposal).toHaveBeenCalledWith("core-sleep", `sleep:${MON}`, { start: 1560, end: 2010 }));
  });

  it("logs a ghost night's evening start on that night", async () => {
    const { acceptProposal } = renderNights({ proposals: [standingNight(MON), standingNight(TUE)] });
    await typeIntoGhost(TUE, "23:30", "07:00");
    expect(within(card()).queryByText(/Logs to the night of/)).toBeNull();
    await logGhost();
    await waitFor(() => expect(acceptProposal).toHaveBeenCalledWith("core-sleep", `sleep:${TUE}`, { start: 1410, end: 1860 }));
  });

  it("logs a stored night's early start to last night's ghost", async () => {
    const { acceptProposal, calls } = renderNights({
      stored: [storedNight("n13", TUE)],
      proposals: [standingNight(MON)],
    });
    await openTonight();
    commitField(field("Actual start"), "02:00");
    commitField(field("Actual end"), "09:30");
    await waitFor(() => expect(acceptProposal).toHaveBeenCalledWith("core-sleep", `sleep:${MON}`, { start: 1560, end: 2010 }));
    expect(calls("setActual")).toEqual([]);
  });

  it("logs a ghost night's early start to last night's stored night", async () => {
    const { calls, acceptProposal } = renderNights({
      stored: [storedNight("n12", MON)],
      proposals: [standingNight(TUE)],
    });
    await typeIntoGhost(TUE, "02:00", "09:30");
    await logGhost();
    await waitFor(() => expect(calls("setActual")).toEqual([["n12", MON, 1560, 2010]]));
    expect(acceptProposal).not.toHaveBeenCalled();
  });
});

describe("editing and the cases the rule must leave alone", () => {
  it("edits tonight's own logged night in place, with no hint and no second actual on last night", async () => {
    const { calls, actuals } = renderNights({ stored: bothNights() });
    actuals.set(`n13@${TUE}`, { start: 1560, end: 2010 });
    await openTonight();
    await waitFor(() => expect(field("Actual start")).toHaveValue("02:00"));
    expect(screen.queryByText(/Logs to the night of/)).toBeNull();
    commitField(field("Actual end"), "10:00");
    await waitFor(() => expect(calls("setActual")).toEqual([["n13", TUE, 1560, 2040]]));
  });

  it("makes no call for Start now on tonight's night while last night's timer runs, and offers last night instead", async () => {
    const n12 = storedNight("n12", MON);
    const n13 = storedNight("n13", TUE);
    const running = { ...n12.item, running: { date: MON, since_ms: new Date(2026, 9, 12, 23, 30).getTime() } };
    const { calls } = renderNights({
      stored: [n12, n13],
      overrides: {
        runningItem: async () => running,
        getItem: async (id: string) => (id === "n12" ? running : id === "n13" ? n13.item : null),
      },
    });
    await openTonight();
    expect(within(panel()).queryByRole("button", { name: "Start now" })).toBeNull();
    expect(within(panel()).getByText("Last night is being timed since 11:30pm")).toBeInTheDocument();
    await userEvent.click(within(panel()).getByRole("button", { name: "Show last night" }));
    await waitFor(() => expect(within(panel()).getByText("Night of Mon 12")).toBeInTheDocument());
    expect(within(panel()).getByText(/Running since 11:30pm/)).toBeInTheDocument();
    expect(within(panel()).getByRole("button", { name: "Stop" })).toBeInTheDocument();
    expect(calls("startTimer")).toEqual([]);
    expect(calls("stopTimer")).toEqual([]);
  });

  it("says that a logged start on tonight's night is after now, and how to move it", async () => {
    const { actuals } = renderNights({ stored: bothNights() });
    actuals.set(`n13@${TUE}`, { start: 1560, end: 2010 });
    await openTonight();
    expect(await screen.findByText("This is 2am Wed, after now. Clear it to log it on last night.")).toBeInTheDocument();
  });

  it("does not, once last night is logged", async () => {
    const { actuals } = renderNights({ stored: bothNights() });
    actuals.set(`n13@${TUE}`, { start: 1560, end: 2010 });
    actuals.set(`n12@${MON}`, { start: 1400, end: 1860 });
    await openTonight();
    await waitFor(() => expect(field("Actual start")).toHaveValue("02:00"));
    expect(screen.queryByText(/after now/)).toBeNull();
  });

  it("names the day the start would really be on when last night is logged and the plan is at 23:00", async () => {
    const { actuals } = renderNights({ stored: bothNights() });
    actuals.set(`n12@${MON}`, { start: 1400, end: 1860 });
    await openTonight();
    commitField(field("Actual start"), "11:30");
    expect(await screen.findByText("Last night is logged; this would be 11:30am Tue")).toBeInTheDocument();
  });

  it("puts a typed morning start on the morning after last night's date, whatever the plan", async () => {
    const { calls } = renderNights({ stored: bothNights(1320) });
    await openTonight();
    commitField(field("Actual start"), "11:30");
    commitField(field("Actual end"), "12:30");
    await waitFor(() => expect(calls("setActual")).toEqual([["n12", MON, 2130, 2190]]));
  });

  it("does the same for a ghost", async () => {
    const { acceptProposal } = renderNights({ proposals: [standingNight(MON, 1320), standingNight(TUE, 1320)] });
    await typeIntoGhost(TUE, "11:30", "12:30");
    await logGhost();
    await waitFor(() => expect(acceptProposal).toHaveBeenCalledWith("core-sleep", `sleep:${MON}`, { start: 2130, end: 2190 }));
  });

  it("says that last night is logged when an early start on tonight's night would be after now", async () => {
    const { actuals } = renderNights({ stored: bothNights() });
    actuals.set(`n12@${MON}`, { start: 1400, end: 1860 });
    await openTonight();
    expect(screen.getByTestId("night-note")).toBeEmptyDOMElement();
    commitField(field("Actual start"), "02:00");
    expect(await screen.findByText("Last night is logged; this would be 2am Wed")).toBeInTheDocument();
  });

  it("keeps the note's live region in place and changes only its text, on the card too", async () => {
    renderNights({ proposals: [standingNight(MON), standingNight(TUE)] });
    await userEvent.click(await nightBand(ghost(TUE)));
    const note = within(card()).getByTestId("night-note");
    expect(note).toHaveAttribute("role", "status");
    expect(note).toBeEmptyDOMElement();
    fireEvent.input(within(card()).getByLabelText("Actual start"), { target: { value: "02:00" } });
    expect(within(card()).getByTestId("night-note")).toBe(note);
    expect(note).toHaveTextContent("Logs to the night of Mon 12");
  });

  it("tells the user when last night's ghost cannot be accepted because another accept is in flight", async () => {
    let release: () => void = () => {};
    const slow = vi.fn(
      (plugin: string, key: string) =>
        new Promise<never>((_, reject) => {
          release = () => reject(new Error(`${plugin}/${key}`));
        }),
    );
    renderNights({
      stored: [storedNight("n13", TUE)],
      proposals: [standingNight(MON), standingNight("2026-10-14")],
      overrides: { acceptProposal: slow as never },
    });
    await typeIntoGhost("2026-10-14", "23:30", "07:00");
    await logGhost();
    await waitFor(() => expect(slow).toHaveBeenCalledTimes(1));
    await openTonight();
    commitField(field("Actual start"), "02:00");
    commitField(field("Actual end"), "09:30");
    expect(await screen.findByText(/Another proposal is still being saved/)).toBeInTheDocument();
    expect(slow).toHaveBeenCalledTimes(1);
    release();
  });
});

// D53: the grid draws from midnight, so last night's spill is a band on today's column and no longer behind an "↑ N earlier" marker (D52).
describe("day_view_shows_last_nights_spill_and_selects_it", () => {
  const dayView = async () => {
    await userEvent.click(await screen.findByRole("radio", { name: "Day" }));
  };

  it("draws a stored night that ended before 6:00 as a band on today's column, with no marker, and opens it", async () => {
    // Monday's night, 23:00 to 05:00: the Tuesday column starts at midnight (D53), so the band itself reaches it.
    renderNights({ stored: [storedNight("n12", MON, 1380, 360)] });
    await dayView();
    const band = await nightBand("n12");
    expect(band.closest(".wk-col")).toHaveAttribute("data-date", TUE);
    expect(band).toHaveAccessibleName("Sleep, Mon 11pm–5am (Tue), planned, continued");
    expect(screen.queryByTestId("edge-earlier")).toBeNull();
    await userEvent.click(band);
    await screen.findByRole("complementary", ASIDE);
    expect(field("Title")).toHaveValue("Sleep");
    expect(within(panel()).getByText("Night of Mon 12")).toBeInTheDocument();
    expect(within(panel()).getByRole("button", { name: "Start now" })).toBeInTheDocument();
  });

  it("draws last night's ghost the same way, and opens its card", async () => {
    renderNights({ proposals: [standingNight(MON, 1380, 360)] });
    await dayView();
    const band = await nightBand(ghost(MON));
    expect(band.closest(".wk-col")).toHaveAttribute("data-date", TUE);
    expect(screen.queryByTestId("edge-earlier")).toBeNull();
    await userEvent.click(band);
    expect(card()).toHaveTextContent("Night of Mon 12");
    expect(within(card()).getByRole("button", { name: "Log actual" })).toBeInTheDocument();
  });

  it("logs last night's spill from its band on today's column", async () => {
    const { calls } = renderNights({ stored: [storedNight("n12", MON, 1380, 360)] });
    await dayView();
    await userEvent.click(await nightBand("n12"));
    await screen.findByRole("complementary", ASIDE);
    commitField(field("Actual start"), "23:30");
    commitField(field("Actual end"), "05:30");
    await waitFor(() => expect(calls("setActual")).toEqual([["n12", MON, 1410, 1770]]));
  });

  it("draws the tail of last night in today's column and selects it from there", async () => {
    renderNights({ stored: [storedNight("n12", MON)] });
    await dayView();
    const band = await nightBand("n12");
    expect(band.closest(".wk-col")).toHaveAttribute("data-date", TUE);
    await userEvent.click(band);
    await screen.findByRole("complementary", ASIDE);
    expect(within(panel()).getByText("Night of Mon 12")).toBeInTheDocument();
  });

  it("names the day a night's end falls on in its accessible name", async () => {
    renderNights({ stored: [storedNight("n12", MON)] });
    await dayView();
    expect(await nightBand("n12")).toHaveAccessibleName("Sleep, Mon 11pm–7am (Tue), planned, continued");
  });
});

describe("quick_add_sleep_after_midnight_files_previous_night", () => {
  const filed: QuickReading = {
    type_id: "core-sleep/night",
    title: "Sleep",
    date: MON,
    start_min: 1560,
    dur_min: 480,
  };

  it("shows the filed night with the day its times fall on, and previews it on today's column", async () => {
    const api = createFakeApi({
      overrides: { parseReadings: async () => [filed], quickAdd: async () => ({ id: "n12", warnings: [], undo_step: null }), slashCommands: async () => COMMANDS },
    });
    renderApp({ api, clock: () => new Date(tuesday(2)) });
    await userEvent.click(await screen.findByRole("radio", { name: "Day" }));
    await userEvent.type(screen.getByRole("combobox", { name: "Quick add" }), "/sleep 2am");
    await waitFor(() => expect(document.querySelector(".cmdline-summary")).toHaveTextContent("Sleep ▾ · Mon 12 · 2–10am (Tue)"));
    const preview = await waitFor(() => {
      const box = document.querySelector<HTMLElement>('[data-testid="quick-preview"]');
      expect(box).not.toBeNull();
      return box as HTMLElement;
    });
    expect(preview.closest(".wk-col")).toHaveAttribute("data-date", TUE);
  });

  it("adds it under the previous date and stays on the day the user is looking at", async () => {
    const quickAdd = vi.fn(async () => ({ id: "n12", warnings: [], undo_step: null }));
    const night = storedNight("n12", MON, 1560, 480);
    const api = createFakeApi({
      items: [night.item],
      occurrences: [night.occurrence],
      overrides: { parseReadings: async () => [filed], quickAdd },
    });
    renderApp({ api, clock: () => new Date(tuesday(2)) });
    await userEvent.click(await screen.findByRole("radio", { name: "Day" }));
    await userEvent.type(screen.getByRole("combobox", { name: "Quick add" }), "/sleep 2am{Enter}");
    await waitFor(() => expect(quickAdd).toHaveBeenCalledWith(filed));
    await screen.findByRole("complementary", ASIDE);
    // Tuesday still shows: the night's tail is on it.
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent(/Oct 13/);
  });
});

describe("timer_started_after_midnight_on_last_night", () => {
  it("starts the timer on last night when Start now is pressed on tonight's night", async () => {
    const { calls, now } = renderNights({ stored: bothNights() });
    await openTonight();
    await userEvent.click(within(panel()).getByRole("button", { name: "Start now" }));
    await waitFor(() => expect(calls("startTimer")).toEqual([["n12", MON]]));
    await waitFor(() => expect(within(panel()).getByText("Night of Mon 12")).toBeInTheDocument());
    expect(within(panel()).getByText(/Running since 2am \(Tue\)/)).toBeInTheDocument();
    now.ms = tuesday(6, 30);
    await userEvent.click(within(panel()).getByRole("button", { name: "Stop" }));
    await waitFor(() => expect(calls("stopTimer")).toEqual([["n12"]]));
  });

  it("times last night from the small hours when it is opened itself", async () => {
    const { calls, actuals, now } = renderNights({ stored: bothNights() });
    await userEvent.click(await nightBand("n12"));
    await screen.findByRole("complementary", ASIDE);
    await userEvent.click(within(panel()).getByRole("button", { name: "Start now" }));
    await waitFor(() => expect(calls("startTimer")).toEqual([["n12", MON]]));
    now.ms = tuesday(6, 30);
    await userEvent.click(within(panel()).getByRole("button", { name: "Stop" }));
    await waitFor(() => expect(actuals.get(`n12@${MON}`)).toEqual({ start: 1560, end: 1830 }));
  });

  it("keeps the timer on tonight's night when last night is logged", async () => {
    const { calls, actuals } = renderNights({ stored: bothNights() });
    actuals.set(`n12@${MON}`, { start: 1400, end: 1860 });
    await openTonight();
    await userEvent.click(within(panel()).getByRole("button", { name: "Start now" }));
    await waitFor(() => expect(calls("startTimer")).toEqual([["n13", TUE]]));
  });
});

describe("entering the real night by hand (planned 11pm to 8am, went to bed at 2am, up at 10am)", () => {
  const MORNING = tuesday(10, 30);
  /** A change with no blur: the field keeps focus, as when the last field has just been filled in. */
  const fill = (name: string, value: string) => {
    field(name).focus();
    fireEvent.input(field(name), { target: { value } });
    fireEvent.change(field(name), { target: { value } });
  };

  it("logs a stored night without the fields being left and draws the logged box and wake rule", async () => {
    const { calls } = renderNights({ stored: [storedNight("n12", MON, 1380, 540)], now: MORNING });
    await userEvent.click(await nightBand("n12"));
    await screen.findByRole("complementary", ASIDE);
    fill("Actual start", "02:00");
    fill("Actual end", "10:00");
    await waitFor(() => expect(calls("setActual")).toEqual([["n12", MON, 1560, 2040]]), { timeout: 3000 });
    // Drawn: the darker "what happened" box in Tuesday's column, with the wake rule and label at 10am.
    const logged = await within(screen.getByRole("group", { name: "Tuesday, October 13" })).findByTestId("sleep-logged");
    expect(logged).toHaveClass("wk-sleep-logged--wake");
    expect(logged).toHaveTextContent("wake 10am");
    expect(within(panel()).getByText(/Actual 8h/)).toBeInTheDocument();
  });

  it("logs a standing night by itself when both times are in", async () => {
    const { acceptProposal } = renderNights({ proposals: [standingNight(MON, 1380, 540)], now: MORNING });
    await userEvent.click(await nightBand(ghost(MON)));
    fireEvent.input(within(card()).getByLabelText("Actual start"), { target: { value: "02:00" } });
    fireEvent.input(within(card()).getByLabelText("Actual end"), { target: { value: "10:00" } });
    await waitFor(() => expect(acceptProposal).toHaveBeenCalledWith("core-sleep", `sleep:${MON}`, { start: 1560, end: 2040 }), { timeout: 3000 });
    expect(acceptProposal).toHaveBeenCalledTimes(1);
  });
});

describe("editing the start of a night", () => {
  it("reads a bedtime typed before noon as after midnight, like the proposal card (D26)", async () => {
    const edit = vi.fn(async () => edited("n12"));
    renderNights({ stored: [storedNight("n12", MON)], overrides: { editOccurrence: edit } });
    await userEvent.click(await nightBand("n12"));
    await screen.findByRole("complementary", ASIDE);
    commitField(field("Start"), "00:00");
    await waitFor(() => expect(edit).toHaveBeenCalledWith("n12", MON, "this", { start_min: 1440 }));
    commitField(field("Start"), "01:30");
    await waitFor(() => expect(edit).toHaveBeenCalledWith("n12", MON, "this", { start_min: 1530 }));
    // An evening time stays where it is.
    commitField(field("Start"), "22:30");
    await waitFor(() => expect(edit).toHaveBeenCalledWith("n12", MON, "this", { start_min: 1350 }));
  });

  it("keeps a Weekdays night stored at 0:30 in its own frame, for this day and for this and later", async () => {
    // D52: a Weekdays night keeps its date and its early-morning start; 0:30 to 0:45 must not move it, or the series, by a day.
    const edit = vi.fn(async () => edited("wk"));
    const weekday = storedNight("wk", MON, 30);
    renderNights({ stored: [{ ...weekday, item: { ...weekday.item, recur: "weekdays" } }], overrides: { editOccurrence: edit } });
    await userEvent.click(await nightBand("wk"));
    await screen.findByRole("complementary", ASIDE);
    commitField(field("Start"), "00:45");
    await waitFor(() => expect(edit).toHaveBeenCalledWith("wk", MON, "this", { start_min: 45 }));
    await userEvent.click(screen.getByRole("radio", { name: "This and later" }));
    commitField(field("Start"), "00:50");
    await waitFor(() => expect(edit).toHaveBeenCalledWith("wk", MON, "future", { start_min: 50 }));
  });

  it("keeps a night stored 0..480 in the morning frame", async () => {
    const edit = vi.fn(async () => edited("n12"));
    renderNights({ stored: [storedNight("n12", MON, 0)], overrides: { editOccurrence: edit } });
    await userEvent.click(await nightBand("n12"));
    await screen.findByRole("complementary", ASIDE);
    commitField(field("Start"), "00:45");
    await waitFor(() => expect(edit).toHaveBeenCalledWith("n12", MON, "this", { start_min: 45 }));
  });
});
