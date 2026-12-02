import { fireEvent, screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { presetsValue } from "./lib/presets";
import { tick } from "./test/async";
import { ApiError, type FieldDef } from "./lib/api";
import { commitField } from "./test/detailPanel";
import { makeItemType, makeOccurrence, makePlugin } from "./test/fixtures";
import { DAY, openRun, overheadPlugin, overheadSection as section, runningPlugin, setup, steps, weeklySeries } from "./test/pluginPanel";

const series = weeklySeries;
const chain = (...lists: [string, [string, number][]][]) => [
  { plugin: "core-overhead", plan: lists.map(([key, list]) => ({ key, value: steps(...list) })), actual: [] },
];

describe("a repeating item's overhead chain", () => {
  it("marks a day's own chain and Use series chain clears only the lists the day overrides", async () => {
    const { clear } = setup({
      ...series,
      data: chain(["before", [["Warm-up", 10]]], ["after", [["Shower", 15]]]),
      overrides: { [DAY]: chain(["before", [["Quick", 5]]]) },
    });
    const aside = await openRun(/^Weekly run/);
    expect(within(section(aside)).getByText(/This day has its own chain/)).toBeInTheDocument();
    await userEvent.click(within(section(aside)).getByRole("button", { name: "Use series chain" }));
    await waitFor(() => expect(clear).toHaveBeenCalledTimes(1));
    expect(clear).toHaveBeenCalledWith({ item_id: "run2", date: DAY, plugin: "core-overhead", key: "before", phase: "plan" });
    await waitFor(() => expect(within(section(aside)).getByLabelText("Before step 1 label")).toHaveValue("Warm-up"));
    expect(within(section(aside)).queryByText(/This day has its own chain/)).toBeNull();
  });

  it("clears both lists when the day overrides both", async () => {
    const { clear } = setup({
      ...series,
      data: chain(["before", [["Warm-up", 10]]], ["after", [["Shower", 15]]]),
      overrides: { [DAY]: chain(["before", [["Quick", 5]]], ["after", [["Rinse", 5]]]) },
    });
    const aside = await openRun(/^Weekly run/);
    await userEvent.click(within(section(aside)).getByRole("button", { name: "Use series chain" }));
    await waitFor(() => expect(clear).toHaveBeenCalledTimes(2));
    expect(clear).toHaveBeenNthCalledWith(1, { item_id: "run2", date: DAY, plugin: "core-overhead", key: "before", phase: "plan" });
    expect(clear).toHaveBeenNthCalledWith(2, { item_id: "run2", date: DAY, plugin: "core-overhead", key: "after", phase: "plan" });
  });

  it("has no marker when the day follows the series, and says All days will not change a day's own chain", async () => {
    const { write } = setup({
      ...series,
      data: chain(["before", [["Warm-up", 10]]]),
      overrides: { [DAY]: chain(["before", [["Quick", 5]]]) },
    });
    const aside = await openRun(/^Weekly run/);
    await userEvent.click(within(aside).getByRole("radio", { name: "All days" }));
    expect(within(section(aside)).getByText(/All days will not change it/)).toBeInTheDocument();
    await userEvent.click(within(section(aside)).getByRole("button", { name: "Add a step after" }));
    await waitFor(() => expect(write).toHaveBeenLastCalledWith({ item_id: "run2", date: null, plugin: "core-overhead", key: "after", phase: "plan" }, steps(["Step", 10])));
  });
});

describe("step lists of other plugins", () => {
  const list = (key: string, label: string, phase: FieldDef["phase"] = "plan"): FieldDef => ({ key, label, kind: "segments", phase });
  const travel = makePlugin("travel", "Travel", {
    provides: {
      item_types: [],
      extensions: [{ id: "travel/legs", applies_to: ["*"], fields: [list("before", "Legs out"), list("after", "Legs back")] }],
      collections: [], commands: [], settings: [],
    },
  });

  it("identifies the chain by plugin and extension, so another plugin's before and after are plain lists", async () => {
    const { write } = setup({
      plugins: [runningPlugin, overheadPlugin, travel],
      data: [
        { plugin: "travel", plan: [{ key: "before", value: steps(["Train", 30]) }], actual: [] },
        { plugin: "core-overhead", plan: [{ key: "before", value: steps(["Warm-up", 10]) }], actual: [] },
      ],
    });
    const aside = await openRun();
    // Exactly one Overhead section, owned by core-overhead, with its own step.
    const overhead = within(aside).getAllByRole("region", { name: /Overhead/ });
    expect(overhead).toHaveLength(1);
    expect(within(overhead[0] as HTMLElement).getByLabelText("Before step 1 label")).toHaveValue("Warm-up");
    // The other plugin's lists are sections of their own, with its id.
    const legs = within(aside).getByRole("region", { name: "Legs out" });
    expect(within(legs).getByText("travel")).toBeInTheDocument();
    expect(within(legs).getByLabelText("Legs out step 1 label")).toHaveValue("Train");
    commitField(within(legs).getByLabelText("Legs out step 1 minutes"), "45");
    await waitFor(() => expect(write).toHaveBeenLastCalledWith({ item_id: "run1", date: DAY, plugin: "travel", key: "before", phase: "plan" }, steps(["Train", 45])));
    expect(within(aside).getByRole("region", { name: "Legs back" })).toBeInTheDocument();
  });

  it("shows a plugin's step list even when the overhead plugin is absent", async () => {
    setup({ plugins: [runningPlugin, travel] });
    const aside = await openRun();
    expect(within(aside).queryByRole("region", { name: /Overhead/ })).toBeNull();
    expect(within(aside).getByRole("region", { name: "Legs out" })).toBeInTheDocument();
  });
});

describe("the chain around the item", () => {
  it("lists other plugins' attachments in time order, those inside the plan too", async () => {
    setup({
      attachments: [
        { plugin: "travel", label: "Walk home", start: 495, end: 510 },
        { plugin: "travel", label: "Drive", start: 420, end: 445 },
        { plugin: "travel", label: "Lap timer", start: 460, end: 470 },
      ],
    });
    const overhead = section(await openRun());
    await within(overhead).findByText("Drive");
    const order = Array.from(overhead.querySelectorAll(".oh-other")).map((el) => el.textContent?.split(" · ")[0]);
    expect(order).toEqual(["Drive", "Lap timer", "Walk home"]);
  });

  const night = (end: number) =>
    makeOccurrence("night1", "2026-10-12", [1410, end], { type_id: "core-sleep/night", title: "Sleep" });
  const sleep = makePlugin("core-sleep", "Sleep", {
    provides: {
      item_types: [makeItemType("core-sleep/night", { label: "Sleep", layer: "background" })],
      extensions: [],
      collections: [], commands: [], settings: [],
    },
  });

  it("says the occupied time is clear of sleep, or how much it cuts into it", async () => {
    setup({ plugins: [runningPlugin, overheadPlugin, sleep], occurrences: [night(1860)] });
    expect(within(section(await openRun())).getByText(/Occupied 7–8:50am, 1h 50m\. Clear of sleep\./)).toBeInTheDocument();
  });

  it("names the minutes that cut into sleep", async () => {
    setup({ plugins: [runningPlugin, overheadPlugin, sleep], occurrences: [night(1900)] });
    expect(within(section(await openRun())).getByText(/Cuts into sleep by 40m\./)).toBeInTheDocument();
  });

  it("says nothing about sleep without a sleep plugin or its nights", async () => {
    setup();
    const overhead = section(await openRun());
    expect(within(overhead).getByText(/Occupied 7–8:50am/)).not.toHaveTextContent(/sleep/);
  });
});

describe("presets", () => {
  const presets = presetsValue([{ name: "gym", before: [{ label: "Pack bag", minutes: 10 }], after: [{ label: "Shower", minutes: 20 }] }]);

  it("tells that undo reverts the two lists separately", async () => {
    setup({ presets });
    const overhead = section(await openRun());
    await userEvent.selectOptions(await within(overhead).findByRole("combobox", { name: "Apply preset" }), "gym");
    expect(await screen.findByText(/Applied preset "gym"\. Undo reverts the steps before and after separately\./)).toBeInTheDocument();
  });

  it("stops after a failed first write: no second write, no toast", async () => {
    const { write } = setup({
      presets,
      write: async () => {
        throw new ApiError("internal", "disk full");
      },
    });
    const overhead = section(await openRun());
    await userEvent.selectOptions(await within(overhead).findByRole("combobox", { name: "Apply preset" }), "gym");
    await waitFor(() => expect(screen.getByText("disk full")).toBeInTheDocument());
    expect(write).toHaveBeenCalledTimes(1);
    expect(screen.queryByText(/Applied preset/)).toBeNull();
  });

  it("stops after a refused first write and shows why", async () => {
    const { write } = setup({
      presets,
      write: async () => {
        throw new ApiError("invalid", "too many steps");
      },
    });
    const overhead = section(await openRun());
    await userEvent.selectOptions(await within(overhead).findByRole("combobox", { name: "Apply preset" }), "gym");
    expect(await within(overhead).findByText("too many steps")).toBeInTheDocument();
    expect(write).toHaveBeenCalledTimes(1);
  });

  it("saves on top of what is stored now, and nothing when the stored presets cannot be read", async () => {
    const settingsDown = { down: false };
    const read = setup({ presets, settingsDown });
    const overhead = section(await openRun());
    await within(overhead).findByRole("combobox", { name: "Apply preset" });
    settingsDown.down = true;
    await userEvent.type(within(overhead).getByRole("textbox", { name: "Preset name" }), "run");
    await userEvent.click(within(overhead).getByRole("button", { name: "Save as preset" }));
    expect(await within(overhead).findByText(/could not be read, so nothing was saved/)).toBeInTheDocument();
    expect(read.setting).not.toHaveBeenCalled();
  });
});

describe("limits", () => {
  it("refuses a step longer than a day, and a name longer than the limit, before sending", async () => {
    const { write } = setup();
    const overhead = section(await openRun());
    commitField(within(overhead).getByLabelText("Before step 1 minutes"), "1441");
    expect(await within(overhead).findByText("A step takes at most 1440 minutes.")).toBeInTheDocument();
    commitField(within(overhead).getByLabelText("Before step 1 label"), "x".repeat(4097));
    expect(await within(overhead).findByText(/at most 4096 bytes/)).toBeInTheDocument();
    expect(write).not.toHaveBeenCalled();
  });

  it("refuses a 65th step", async () => {
    const many = Array.from({ length: 64 }, (_, i): [string, number] => [`s${i}`, 1]);
    const { write } = setup({ data: chain(["before", many]) });
    const overhead = section(await openRun());
    await userEvent.click(within(overhead).getByRole("button", { name: "Add a step before" }));
    expect(await within(overhead).findByText("A list takes at most 64 steps.")).toBeInTheDocument();
    expect(write).not.toHaveBeenCalled();
  });
});

describe("focus", () => {
  it("stays where the user is when a commit is followed by Tab and the panel reads the fields again", async () => {
    const { write } = setup();
    const overhead = section(await openRun());
    const label = within(overhead).getByLabelText("Before step 1 label");
    await userEvent.click(label);
    await userEvent.clear(label);
    await userEvent.type(label, "Jog");
    await userEvent.tab();
    const minutes = within(overhead).getByLabelText("Before step 1 minutes");
    expect(minutes).toHaveFocus();
    await waitFor(() => expect(write).toHaveBeenCalledTimes(1));
    // The write is shown by reading the fields again; the row keeps its elements.
    await waitFor(() => expect(within(overhead).getByLabelText("Before step 1 label")).toHaveValue("Jog"));
    expect(within(overhead).getByLabelText("Before step 1 minutes")).toBe(minutes);
    expect(minutes).toHaveFocus();
  });

  it("is not taken by a plugins:update while typing in a step or a grid cell", async () => {
    const { emit } = setup();
    const aside = await openRun();
    const minutes = within(aside).getByLabelText("Before step 2 minutes") as HTMLInputElement;
    minutes.focus();
    fireEvent.input(minutes, { target: { value: "12" } });
    emit();
    await tick();
    expect(minutes).toHaveFocus();
    expect(minutes.value).toBe("12");

    const pace = within(aside).getByLabelText("Pace, actual") as HTMLInputElement;
    pace.focus();
    fireEvent.input(pace, { target: { value: "5:40" } });
    emit();
    await tick();
    expect(within(aside).getByLabelText("Pace, actual")).toBe(pace);
    expect(pace).toHaveFocus();
    expect(pace.value).toBe("5:40");
  });
});
