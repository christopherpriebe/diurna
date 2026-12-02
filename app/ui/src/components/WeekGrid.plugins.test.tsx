import { fireEvent, render, screen, within } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import type { Attachment, DayWarning, ItemOccupancy, Occurrence, Proposal, Warning } from "../lib/api";
import { weekDays } from "../lib/dates";
import { makeOccurrence as occ } from "../test/fixtures";
import type { PluginView } from "../state/plugins";
import { WeekGrid } from "./WeekGrid";

const DAYS = weekDays("2026-10-12");
const NOW = new Date(2026, 9, 14, 14, 20, 0);
const SLEEP = "core-sleep/night";

const night = (id: string, date: string, planned: [number, number], actual?: [number, number]): Occurrence =>
  occ(id, date, planned, {
    type_id: SLEEP,
    title: "Sleep",
    actual: actual ? { start: actual[0], end: actual[1] } : null,
  });

const part = (label: string, start: number, end: number, stale = false): Attachment => ({
  plugin: "core-overhead",
  extension: "core-overhead/steps",
  label,
  span: { start, end },
  stale,
});

const entry = (
  itemId: string,
  date: string,
  planned: [number, number],
  occupied: [number, number],
  attachments: Attachment[],
): ItemOccupancy => ({
  context_id: `${itemId}@${date}`,
  item_id: itemId,
  occurrence_date: null,
  proposal: null,
  date,
  planned: { start: planned[0], end: planned[1] },
  actual: null,
  occupied: { start: occupied[0], end: occupied[1] },
  attachments,
});

const standing = (date: string, planned: [number, number]): Proposal => ({
  plugin: "core-sleep",
  key: `sleep:${date}`,
  context_id: `proposal:core-sleep:sleep:${date}`,
  type_id: SLEEP,
  title: "Sleep",
  date,
  planned: { start: planned[0], end: planned[1] },
  plan: [],
  reason: "Your usual bedtime",
  mode: "standing",
  stale: false,
});

function view(entries: ItemOccupancy[] = [], warnings: Warning[] = [], proposals: Proposal[] = [], dayWarnings: DayWarning[] = []): PluginView {
  const map = new Map(entries.map((e) => [`${e.item_id}@${e.date}`, e] as const));
  return {
    state: () => {
      throw new Error("not used by the grid");
    },
    occupancy: () => map,
    proposals: () => proposals,
    ghosts: () => new Map(),
    applyResult: () => {},
    refresh: async () => {},
    staleGhosts: () => 0,
    isBackground: (typeId) => typeId === SLEEP,
    warnings: (itemId) => warnings.filter((w) => w.item_id === itemId),
    dayWarnings: (day) => dayWarnings.filter((w) => w.day === day),
    pluginWarnings: () => [],
  };
}

function renderGrid(occurrences: Occurrence[], plugins?: PluginView, selectedKey?: string, onSelect: (id: string, date: string) => void = () => {}) {
  return render(() => (
    <WeekGrid
      selectedKey={selectedKey}
      days={DAYS}
      selected="2026-10-14"
      onSelectDay={() => {}}
      occurrences={occurrences}
      clock={() => NOW}
      onSelect={onSelect}
      plugins={plugins}
    />
  ));
}

const column = (name: string) => screen.getByRole("group", { name });

describe("<WeekGrid/> sleep", () => {
  const nights = [night("n-mon", "2026-10-12", [1410, 1860], [1430, 1845]), night("n-tue", "2026-10-13", [1440, 1920])];

  it("draws a night as a band in each column it runs through, not as a card", () => {
    renderGrid([night("n-mon", "2026-10-12", [1410, 1860]), night("n-tue", "2026-10-13", [1440, 1920])], view());
    const mon = column("Monday, October 12");
    const tue = column("Tuesday, October 13");
    const monBand = within(mon).getByTestId("sleep-band");
    expect(monBand).toHaveClass("wk-sleep--bed");
    expect(monBand).not.toHaveClass("wk-sleep--wake");
    expect(monBand).toHaveTextContent("bed 11:30pm");
    // Tuesday's column: the end of Monday's night (wake rule) and the start of its own (midnight bedtime).
    const bands = within(tue).getAllByTestId("sleep-band");
    expect(bands).toHaveLength(2);
    expect(bands[0]).toHaveClass("wk-sleep--wake");
    expect(bands[0]).toHaveTextContent("wake 7am");
    expect(bands[1]).toHaveClass("wk-sleep--bed");
    // The band is a button, named like an item; the tail in Tuesday's column is its continuation.
    expect(screen.getAllByRole("button", { name: /^Sleep, Mon/ })).toHaveLength(2);
    expect(document.querySelectorAll(".wk-item")).toHaveLength(0);
  });

  it("rules a logged night at what happened: bedtime and wake time on the dark fill, none on the plan", () => {
    renderGrid(nights, view());
    const mon = column("Monday, October 12");
    expect(within(mon).getByTestId("sleep-band")).not.toHaveClass("wk-sleep--bed");
    expect(within(mon).getByTestId("sleep-band")).not.toHaveTextContent("bed");
    const monLogged = within(mon).getByTestId("sleep-logged");
    expect(monLogged).toHaveClass("wk-sleep-logged--bed");
    expect(monLogged).toHaveTextContent("bed 11:50pm");
    const tueLogged = within(column("Tuesday, October 13")).getAllByTestId("sleep-logged")[0];
    expect(tueLogged).toHaveClass("wk-sleep-logged--wake");
    expect(tueLogged).toHaveTextContent("wake 6:45am");
    // The band's name says what was logged.
    expect(within(mon).getByTestId("sleep-band")).toHaveAccessibleName(/, actual 11:50pm–6:45am/);
  });

  it("draws no plan rule or label in a column of a logged night that its logged fill is not in", () => {
    // Planned 23:00 to 08:00, logged 02:00 to 10:00: Monday's column has the plan (23:00 on) but not the logged fill (it starts at 02:00 Tuesday).
    renderGrid([night("late", "2026-10-12", [1380, 1920], [1560, 2040])], view());
    const mon = column("Monday, October 12");
    expect(within(mon).getByTestId("sleep-band")).not.toHaveClass("wk-sleep--bed");
    expect(within(mon).getByTestId("sleep-band")).not.toHaveTextContent("bed");
    expect(within(mon).queryByTestId("sleep-logged")).toBeNull();
  });

  it("follows a night that was logged later than planned (11pm to 8am, logged 2am to 10am)", () => {
    renderGrid([night("late", "2026-10-12", [1380, 1920], [1560, 2040])], view());
    const logged = within(column("Tuesday, October 13")).getByTestId("sleep-logged");
    expect(logged).toHaveClass("wk-sleep-logged--bed", "wk-sleep-logged--wake");
    expect(logged).toHaveTextContent("wake 10am");
    // 2am to 10am at 36px per hour.
    expect(logged).toHaveStyle({ top: "72px", height: "288px" });
  });

  it("draws the logged night as a darker fill over the band", () => {
    renderGrid(nights, view());
    expect(within(column("Monday, October 12")).getByTestId("sleep-logged")).toBeInTheDocument();
    expect(within(column("Wednesday, October 14")).queryByTestId("sleep-logged")).toBeNull();
  });

  it("shows a late bedtime (start after midnight) at the bottom of the column it is filed under", () => {
    renderGrid([night("late", "2026-10-12", [1470, 1920])], view());
    const band = within(column("Monday, October 12")).getByTestId("sleep-band");
    expect(band).toHaveClass("wk-sleep--bed");
    expect(band).toHaveTextContent("bed 12:30am");
    // 1470 to the window's end at 1500: 30 minutes at 36px per hour.
    expect(band).toHaveStyle({ height: "18px" });
  });

  it("holds items against the logged night, not the plan: a morning after a late wake-up conflicts, the evening before it does not", () => {
    renderGrid(
      [
        night("late", "2026-10-12", [1380, 1920], [1560, 2040]),
        occ("morning", "2026-10-13", [480, 540], { title: "Morning call" }),
        occ("evening", "2026-10-12", [1410, 1470], { title: "Late call" }),
      ],
      view(),
    );
    expect(within(column("Tuesday, October 13")).getByTestId("sleep-conflict")).toHaveStyle({ top: "288px", height: "36px" });
    expect(within(column("Monday, October 12")).queryByTestId("sleep-conflict")).toBeNull();
  });

  it("falls back to plain cards when no plugin says the type is a background layer", () => {
    renderGrid(nights);
    expect(screen.queryAllByTestId("sleep-band")).toHaveLength(0);
    expect(document.querySelectorAll(".wk-item").length).toBeGreaterThan(0);
  });
});

describe("<WeekGrid/> standing sleep proposals", () => {
  it("draws a standing night like a plan: a band with the bed rule that can be selected", () => {
    const onSelect = vi.fn();
    renderGrid([], view([], [], [standing("2026-10-14", [1410, 1860])]), undefined, onSelect);
    const band = within(column("Wednesday, October 14")).getByTestId("sleep-band");
    expect(band).toHaveAttribute("data-proposal", "true");
    expect(band).toHaveClass("wk-sleep--bed");
    expect(band).toHaveTextContent("bed 11:30pm");
    expect(band).toHaveAccessibleName("Sleep, Wed 11:30pm–7am (Thu), proposed");
    expect(within(column("Thursday, October 15")).getByTestId("sleep-band")).toHaveClass("wk-sleep--wake");
    fireEvent.click(band);
    expect(onSelect).toHaveBeenCalledWith("proposal:core-sleep:sleep:2026-10-14", "2026-10-14");
  });

  it("holds items against it for conflicts", () => {
    renderGrid(
      [occ("late", "2026-10-14", [1380, 1470], { title: "Late call" })],
      view([], [], [standing("2026-10-14", [1410, 1860])]),
    );
    expect(within(column("Wednesday, October 14")).getByTestId("sleep-conflict")).toHaveStyle({ top: "846px", height: "36px" });
    // The tail past midnight is drawn in Thursday's column too; the first box is the head, in the item's own column.
    expect(screen.getAllByRole("button", { name: /^Late call,/ })[0]).toHaveTextContent("Cuts sleep 1h");
  });

  it("is not drawn when a stored night already covers its date", () => {
    renderGrid(
      [night("real", "2026-10-14", [1425, 1850])],
      view([], [], [standing("2026-10-14", [1410, 1860]), standing("2026-10-15", [1410, 1860])]),
    );
    // The real night on Wednesday; only Thursday's proposal is drawn.
    expect(within(column("Wednesday, October 14")).getAllByTestId("sleep-band")).toHaveLength(1);
    expect(within(column("Wednesday, October 14")).getByTestId("sleep-band")).not.toHaveAttribute("data-proposal");
    expect(within(column("Thursday, October 15")).getAllByTestId("sleep-band").filter((b) => b.dataset.proposal)).toHaveLength(1);
  });

  it("does not draw a ghost night, and draws a standing proposal of another type like a plan", () => {
    renderGrid([], view([], [], [{ ...standing("2026-10-14", [1410, 1860]), mode: "ghost" }, { ...standing("2026-10-14", [600, 700]), type_id: "core/event", title: "Planned" }]));
    expect(screen.queryAllByTestId("sleep-band")).toHaveLength(0);
    expect(screen.getByRole("button", { name: /^Planned,/ })).toHaveClass("wk-item");
  });
});

describe("<WeekGrid/> sleep band semantics", () => {
  const list = [night("n", "2026-10-12", [1410, 1860])];

  it("marks the selected night with aria-current", () => {
    renderGrid(list, view(), "n@2026-10-12");
    for (const band of screen.getAllByTestId("sleep-band")) expect(band).toHaveAttribute("aria-current", "true");
  });

  it("is one tab stop per night: the wake-side half is skipped", () => {
    renderGrid(list, view());
    const [bed] = within(column("Monday, October 12")).getAllByTestId("sleep-band");
    const [wake] = within(column("Tuesday, October 13")).getAllByTestId("sleep-band");
    expect(bed).not.toHaveAttribute("tabindex");
    expect(wake).toHaveAttribute("tabindex", "-1");
  });
});

describe("<WeekGrid/> sleep band tab stops with partial views", () => {
  it("keeps the tab stop of a night in the day view, where only its wake half is shown", () => {
    render(() => (
      <WeekGrid
        days={["2026-10-13"]}
        selected="2026-10-13"
        onSelectDay={() => {}}
        occurrences={[night("n", "2026-10-12", [1410, 1860])]}
        clock={() => NOW}
        onSelect={() => {}}
        plugins={view()}
      />
    ));
    expect(screen.getByTestId("sleep-band")).not.toHaveAttribute("tabindex");
  });

  it("keeps the tab stop of Monday's lookback night, whose bed half is not on screen", () => {
    renderGrid([night("sun", "2026-10-11", [1410, 1860])], view());
    expect(within(column("Monday, October 12")).getByTestId("sleep-band")).not.toHaveAttribute("tabindex");
  });

  it("gives the later columns' halves of a night tabindex -1 across the whole week", () => {
    renderGrid([night("a", "2026-10-13", [1440, 1920]), night("b", "2026-10-14", [1440, 1920])], view());
    const wed = within(column("Wednesday, October 14")).getAllByTestId("sleep-band");
    // Wednesday: the wake half of Tuesday's night (second half) and the bed half of its own.
    expect(wed.map((b) => b.getAttribute("tabindex"))).toEqual(["-1", null]);
  });
});

describe("<WeekGrid/> overhead", () => {
  const gym = occ("gym", "2026-10-12", [1080, 1140], { title: "Gym" });
  const chain = [part("Pack bag", 1050, 1060), part("Commute", 1060, 1080), part("Shower", 1140, 1160), part("Commute", 1160, 1180)];

  it("hatches each attachment of the occupancy above and below the item", () => {
    renderGrid([gym], view([entry("gym", "2026-10-12", [1080, 1140], [1050, 1180], chain)]));
    const hatches = within(column("Monday, October 12")).getAllByTestId("overhead");
    expect(hatches).toHaveLength(4);
    // 1060..1080 is 20 minutes: 12px, tall enough for the label.
    expect(hatches[1]).toHaveStyle({ height: "12px" });
    const labels = within(column("Monday, October 12")).getAllByTestId("overhead-label");
    expect(labels.map((l) => l.textContent)).toEqual(["Commute 20m", "Shower 20m", "Commute 20m"]);
    // 10 minutes is 6px: too short for text, the title says it.
    expect(hatches[0]).toHaveAttribute("title", "Pack bag 10m");
  });

  it("puts the label on the part of the hatch the actual does not cover, and the tooltip on the full span", () => {
    // Planned 6 to 7pm, ran until 7:15pm: the 20 minute shower after it is covered for its first 15.
    const ran = occ("gym", "2026-10-12", [1080, 1140], { title: "Gym", actual: { start: 1085, end: 1155 } });
    renderGrid([ran], view([entry("gym", "2026-10-12", [1080, 1140], [1080, 1180], [part("Shower", 1140, 1180)])]));
    const hatch = within(column("Monday, October 12")).getByTestId("overhead");
    expect(hatch).toHaveAttribute("title", "Shower 40m");
    // 1155..1180 = 25 minutes = 15px visible: the label sits there, not at the hatch's top.
    expect(within(column("Monday, October 12")).getByTestId("overhead-label")).toHaveStyle({ top: "693px", height: "15px" });
  });

  it("leaves out the label when the actual leaves less than 11px of hatch", () => {
    const ran = occ("gym", "2026-10-12", [1080, 1140], { title: "Gym", actual: { start: 1080, end: 1170 } });
    renderGrid([ran], view([entry("gym", "2026-10-12", [1080, 1140], [1080, 1180], [part("Shower", 1140, 1180)])]));
    expect(screen.queryAllByTestId("overhead-label")).toHaveLength(0);
    expect(screen.getByTestId("overhead")).toBeInTheDocument();
  });

  it("moves the overhead with an item that was moved since the plugins computed it", () => {
    // The entry was computed for 6pm; the item now starts at 7pm.
    const moved = occ("gym", "2026-10-12", [1140, 1200], { title: "Gym" });
    renderGrid([moved], view([entry("gym", "2026-10-12", [1080, 1140], [1050, 1180], [part("Commute", 1050, 1080), part("Shower", 1140, 1180)])]));
    const [before, after] = within(column("Monday, October 12")).getAllByTestId("overhead");
    // 1110..1140 and 1200..1240.
    expect(before).toHaveStyle({ top: `${(1110 / 60) * 36}px`, height: "18px" });
    expect(after).toHaveStyle({ top: `${(1200 / 60) * 36}px`, height: "24px" });
  });

  it("marks a stale attachment", () => {
    renderGrid([gym], view([entry("gym", "2026-10-12", [1080, 1140], [1080, 1160], [part("Shower", 1140, 1160, true)])]));
    const hatch = within(column("Monday, October 12")).getByTestId("overhead");
    expect(hatch).toHaveClass("wk-ovh--stale");
    expect(hatch).toHaveAttribute("data-stale", "true");
  });

  it("draws no overhead from an item without an entry", () => {
    renderGrid([gym], view());
    expect(screen.queryAllByTestId("overhead")).toHaveLength(0);
  });

  it("lays two items side by side when the first one's overhead reaches the second", () => {
    const a = occ("a", "2026-10-12", [540, 600], { title: "A" });
    const b = occ("b", "2026-10-12", [615, 660], { title: "B" });
    renderGrid([a, b], view([entry("a", "2026-10-12", [540, 600], [540, 630], [part("Shower", 600, 630)])]));
    expect(screen.getByRole("button", { name: /^A,/ })).toHaveStyle({ width: "calc(50% - 8px)" });
    expect(screen.getByRole("button", { name: /^B,/ })).toHaveStyle({ width: "calc(50% - 8px)" });
  });
});

describe("<WeekGrid/> sleep conflicts", () => {
  const nights = [night("n-wed", "2026-10-14", [1410, 1860])];
  const concert = occ("concert", "2026-10-14", [1290, 1410], { title: "Concert" });

  it("hatches exactly the overlap of the occupied span with the night and marks the item", () => {
    renderGrid(
      [...nights, concert],
      view([entry("concert", "2026-10-14", [1290, 1410], [1290, 1450], [part("Commute", 1410, 1450)])]),
    );
    const hatch = within(column("Wednesday, October 14")).getByTestId("sleep-conflict");
    // 1410..1450 is 40 minutes at 36px/h: 24px, starting 23.5h below midnight => 846px.
    expect(hatch).toHaveStyle({ top: "846px", height: "24px" });
    const card = screen.getByRole("button", { name: /^Concert,/ });
    expect(card).toHaveClass("wk-item--conflict");
    expect(card).toHaveTextContent("Cuts sleep 40m");
  });

  it("puts the sleep line on its own row in a tall box and in place of the time in a short one", () => {
    renderGrid([...nights, occ("tall", "2026-10-14", [1290, 1440], { title: "Tall" })], view());
    const tall = screen.getByRole("button", { name: /^Tall,/ });
    expect(tall.querySelectorAll(".wk-sub")).toHaveLength(2);
    expect(tall.querySelectorAll(".wk-sub")[1]).toHaveTextContent("Cuts sleep 30m");
  });

  it("replaces the time of a short box with the sleep line, in the danger tone", () => {
    renderGrid([...nights, occ("flight", "2026-10-14", [1380, 1440], { title: "Flight" })], view());
    const card = screen.getByRole("button", { name: /^Flight,/ });
    expect(card.querySelectorAll(".wk-sub")).toHaveLength(1);
    expect(card.querySelector(".wk-sub")).toHaveTextContent("Cuts sleep 30m");
    expect(card.querySelector(".wk-sub")).toHaveClass("wk-sub--danger");
  });

  it("draws no hatch for an item clear of sleep", () => {
    renderGrid([...nights, occ("lunch", "2026-10-14", [750, 810])], view());
    expect(screen.queryAllByTestId("sleep-conflict")).toHaveLength(0);
    expect(screen.getByRole("button", { name: /^lunch,/ })).not.toHaveClass("wk-item--conflict");
  });

  it("carries the plugin's warning text on the item", () => {
    const warning: Warning = {
      plugin: "core-sleep",
      field: null,
      severity: "conflict",
      message: "Cuts into planned sleep by 40m, overhead included.",
      stale: false,
      context_id: "concert@2026-10-14",
      item_id: "concert",
      occurrence_date: null,
      proposal: null,
    };
    renderGrid([...nights, concert], view([], [warning]));
    expect(screen.getByRole("button", { name: /^Concert,/ })).toHaveAttribute("title", warning.message);
  });
});

describe("<WeekGrid/> day warnings", () => {
  it("renders a plugin's warning about a day in that day's header", () => {
    const warning: DayWarning = { plugin: "core-sleep", day: "2026-10-14", severity: "conflict", message: "Three short nights in a row.", stale: false };
    renderGrid([], view([], [], [], [warning]));
    const header = screen.getByRole("button", { name: /^Wed 14/ });
    expect(within(header).getByText(/Three short nights in a row\./)).toBeInTheDocument();
    expect(header).toHaveAccessibleDescription("core-sleep: Three short nights in a row. (conflict).");
    expect(screen.getByRole("button", { name: /^Tue 13/ })).toHaveAccessibleDescription("");
  });
});

describe("<WeekGrid/> selected night", () => {
  it("is scrolled into view like any item, in the column of its own date", () => {
    const [selected, setSelected] = createSignal<string | undefined>(undefined);
    const { container } = render(() => (
      <WeekGrid
        days={DAYS}
        selected="2026-10-14"
        onSelectDay={() => {}}
        occurrences={[night("n-wed", "2026-10-14", [1380, 1860])]}
        clock={() => NOW}
        onSelect={() => {}}
        selectedKey={selected()}
        plugins={view()}
      />
    ));
    const area = container.querySelector<HTMLElement>(".wk-scroll") as HTMLElement;
    Object.defineProperty(area, "clientHeight", { configurable: true, value: 400 });
    expect(area.scrollTop).toBe(426); // now
    setSelected("n-wed@2026-10-14"); // Wednesday's band: 828..900 (cut at 1:00), Thursday's spill is above it
    expect(area.scrollTop).toBe(900 + 24 - 400);
  });

  it("is left where it is when the continued copy at the top of the next column is on screen", () => {
    const [selected, setSelected] = createSignal<string | undefined>(undefined);
    const { container } = render(() => (
      <WeekGrid
        days={DAYS}
        selected="2026-10-14"
        onSelectDay={() => {}}
        occurrences={[night("n-wed", "2026-10-14", [1380, 1860])]}
        clock={() => NOW}
        onSelect={() => {}}
        selectedKey={selected()}
        plugins={view()}
      />
    ));
    const area = container.querySelector<HTMLElement>(".wk-scroll") as HTMLElement;
    Object.defineProperty(area, "clientHeight", { configurable: true, value: 400 });
    area.scrollTop = 0; // shows 0..400: Thursday's band (0..252) is in it, Wednesday's own (828..900) is not
    setSelected("n-wed@2026-10-14");
    expect(area.scrollTop).toBe(0);
  });
});
