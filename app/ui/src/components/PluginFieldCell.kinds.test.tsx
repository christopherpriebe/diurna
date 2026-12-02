import { render, screen } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { FieldDef, FieldValue, Phase } from "../lib/api";
import { type FieldRow, fieldRow } from "../lib/fieldSlots";
import type { FieldWrite } from "../state/detail";
import { ok } from "../test/rowFixtures";
import { PluginFieldCell } from "./PluginFieldCell";

/** The row of `def` with `value` stored in `phase`. */
function rowOf(def: FieldDef, phase: Phase, value: FieldValue | null): FieldRow {
  const data = value ? [{ plugin: "p", plan: [], actual: [], [phase]: [{ key: def.key, value }] }] : [];
  return fieldRow({ plugin: "p", pluginName: "P", def, extension: null }, data as never);
}

function renderCell(row: FieldRow, phase: Phase, handlers: { onWrite?: typeof ok; onClear?: typeof ok } = {}) {
  return render(() => <PluginFieldCell row={row} phase={phase} wide onWrite={handlers.onWrite ?? ok} onClear={handlers.onClear ?? ok} />);
}

const days: FieldDef = { key: "days", label: "Run days", kind: { choices: ["mon", "tue", "wed", "thu"] }, phase: "plan" };
const bedtime: FieldDef = { key: "bed", label: "Bedtime", kind: "time", phase: "plan" };
const pace: FieldDef = { key: "pace", label: "Pace", kind: { duration: { unit: "/km", min: null, max: null, precision: "seconds" } }, phase: "both" };
const played: FieldDef = { key: "played", label: "Played", kind: { duration: { unit: null, min: null, max: null, precision: "minutes" } }, phase: "actual" };
const notes: FieldDef = { key: "notes", label: "Notes", kind: { text: { multiline: true } }, phase: "plan", placeholder: "Anything to remember", help: "Shown on the card." };
const stars: FieldDef = { key: "stars", label: "Stars", kind: { number: { unit: null, min: 1, max: 5, step: 1 } }, phase: "actual" };

describe("<PluginFieldCell/> choices as chips", () => {
  it("shows every option as a chip and marks the chosen ones", () => {
    renderCell(rowOf(days, "plan", { choices: ["tue", "thu"] }), "plan");
    expect(screen.getByRole("group", { name: "Run days, plan" })).toBeInTheDocument();
    expect(screen.getAllByRole("button").map((b) => [b.textContent, b.getAttribute("aria-pressed")])).toEqual([
      ["mon", "false"],
      ["tue", "true"],
      ["wed", "false"],
      ["thu", "true"],
    ]);
  });

  it("writes the selection in declared order, whichever chip is clicked first", async () => {
    const onWrite = vi.fn(ok);
    renderCell(rowOf(days, "plan", { choices: ["wed"] }), "plan", { onWrite });
    await userEvent.click(screen.getByRole("button", { name: "mon" }));
    expect(onWrite).toHaveBeenLastCalledWith(expect.anything(), "plan", { choices: ["mon", "wed"] });
  });

  it("writes an empty selection when the last chip is switched off", async () => {
    const onWrite = vi.fn(ok);
    renderCell(rowOf(days, "plan", { choices: ["wed"] }), "plan", { onWrite });
    await userEvent.click(screen.getByRole("button", { name: "wed" }));
    expect(onWrite).toHaveBeenLastCalledWith(expect.anything(), "plan", { choices: [] });
  });

  it("puts the chips back and says why after a refusal", async () => {
    renderCell(rowOf(days, "plan", { choices: ["wed"] }), "plan", { onWrite: () => Promise.resolve({ invalid: "Not on Mondays." } as FieldWrite) });
    await userEvent.click(screen.getByRole("button", { name: "mon" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Not on Mondays.");
    expect(screen.getByRole("button", { name: "mon" })).toHaveAttribute("aria-pressed", "false");
  });
});

describe("<PluginFieldCell/> time of day", () => {
  it("shows the stored time as HH:MM, 24:00 for the end of the day", () => {
    renderCell(rowOf(bedtime, "plan", { time: 1440 }), "plan");
    expect(screen.getByRole("textbox", { name: "Bedtime, plan" })).toHaveValue("24:00");
  });

  it("writes a typed time as minutes from midnight, 24:00 included", async () => {
    const onWrite = vi.fn(ok);
    renderCell(rowOf(bedtime, "plan", null), "plan", { onWrite });
    const input = screen.getByRole("textbox", { name: "Bedtime, plan" });
    await userEvent.type(input, "23:30{Enter}");
    expect(onWrite).toHaveBeenLastCalledWith(expect.anything(), "plan", { time: 1410 });
    await userEvent.clear(input);
    await userEvent.type(input, "24:00{Enter}");
    expect(onWrite).toHaveBeenLastCalledWith(expect.anything(), "plan", { time: 1440 });
  });

  it("says what a time looks like instead of sending nonsense", async () => {
    const onWrite = vi.fn(ok);
    renderCell(rowOf(bedtime, "plan", null), "plan", { onWrite });
    await userEvent.type(screen.getByRole("textbox", { name: "Bedtime, plan" }), "later{Enter}");
    expect(await screen.findByRole("alert")).toHaveTextContent("Bedtime: use a time like 23:00.");
    expect(onWrite).not.toHaveBeenCalled();
  });
});

describe("<PluginFieldCell/> durations with a unit or minutes precision", () => {
  it("shows a pace as 5:40 with its unit beside it, and reads it back", async () => {
    const onWrite = vi.fn(ok);
    const { container } = renderCell(rowOf(pace, "plan", { duration: 340 }), "plan", { onWrite });
    expect(screen.getByRole("textbox", { name: "Pace, plan" })).toHaveValue("5:40");
    expect(container.querySelector(".pa-unit")).toHaveTextContent("/km");
    const input = screen.getByRole("textbox", { name: "Pace, plan" });
    await userEvent.clear(input);
    await userEvent.type(input, "5:32 /km{Enter}");
    expect(onWrite).toHaveBeenLastCalledWith(expect.anything(), "plan", { duration: 332 });
  });

  it("writes minutes precision as 45m and 1h 20m", async () => {
    const onWrite = vi.fn(ok);
    renderCell(rowOf(played, "actual", { duration: 4800 }), "actual", { onWrite });
    const input = screen.getByRole("textbox", { name: "Played, actual" });
    expect(input).toHaveValue("1h 20m");
    await userEvent.clear(input);
    await userEvent.type(input, "45m{Enter}");
    expect(onWrite).toHaveBeenLastCalledWith(expect.anything(), "actual", { duration: 2700 });
    await userEvent.clear(input);
    await userEvent.type(input, "90s{Enter}");
    expect(await screen.findByRole("alert")).toHaveTextContent("Played takes whole minutes, like 45m or 1h 20m.");
  });
});

describe("<PluginFieldCell/> text, placeholder and help", () => {
  it("gives multi-line text a text area with the manifest's placeholder, and keeps line breaks", async () => {
    const onWrite = vi.fn(ok);
    renderCell(rowOf(notes, "plan", null), "plan", { onWrite });
    const area = screen.getByRole("textbox", { name: "Notes, plan" });
    expect(area.tagName).toBe("TEXTAREA");
    expect(area).toHaveAttribute("placeholder", "Anything to remember");
    await userEvent.type(area, "one{Enter}two");
    await userEvent.tab();
    expect(onWrite).toHaveBeenLastCalledWith(expect.anything(), "plan", { text: "one\ntwo" });
  });

  it("shows the help text under the control and ties it to the control", () => {
    renderCell(rowOf(notes, "plan", null), "plan");
    const help = screen.getByText("Shown on the card.");
    expect(screen.getByRole("textbox", { name: "Notes, plan" })).toHaveAttribute("aria-describedby", expect.stringContaining(help.id));
  });
});

describe("<PluginFieldCell/> a scale from an explicit step", () => {
  it("renders step 1 over 1 to 5 as a scale", async () => {
    const onWrite = vi.fn(ok);
    renderCell(rowOf(stars, "actual", { number: 3 }), "actual", { onWrite });
    expect(screen.getAllByRole("radio").map((r) => r.textContent)).toEqual(["1", "2", "3", "4", "5"]);
    await userEvent.click(screen.getByRole("radio", { name: "5" }));
    expect(onWrite).toHaveBeenLastCalledWith(expect.anything(), "actual", { number: 5 });
  });

  it("refuses a value off the step before sending it", async () => {
    const half: FieldDef = { key: "h", label: "Hours", kind: { number: { unit: "h", min: 0, max: 12, step: 0.5 } }, phase: "plan" };
    const onWrite = vi.fn(ok);
    renderCell(rowOf(half, "plan", null), "plan", { onWrite });
    await userEvent.type(screen.getByRole("textbox", { name: "Hours, plan" }), "7.25{Enter}");
    expect(await screen.findByRole("alert")).toHaveTextContent("Hours must be a multiple of 0.5 h.");
    expect(onWrite).not.toHaveBeenCalled();
  });
});

describe("<PluginFieldCell/> a value in an old format", () => {
  it("shows a stored text of a time field read-only with the old-format tag and a Clear button", async () => {
    const onClear = vi.fn(ok);
    renderCell(rowOf(bedtime, "plan", { text: "22:00 (Sundays 23:00)" }), "plan", { onClear });
    expect(screen.getByText("Old format")).toBeInTheDocument();
    expect(screen.getByText("22:00 (Sundays 23:00)")).toBeInTheDocument();
    expect(screen.queryByRole("textbox")).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Clear Bedtime" }));
    expect(onClear).toHaveBeenCalledWith(expect.anything(), "plan", "scope");
  });

  it("shows the control again once the old value is gone", () => {
    renderCell(rowOf(bedtime, "plan", null), "plan");
    expect(screen.queryByText("Old format")).toBeNull();
    expect(screen.getByRole("textbox", { name: "Bedtime, plan" })).toBeInTheDocument();
  });
});
