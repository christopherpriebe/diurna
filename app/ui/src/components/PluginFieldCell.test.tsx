import { render, screen } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { FieldDef, FieldValue, Phase } from "../lib/api";
import { type FieldRow, fieldRow } from "../lib/fieldSlots";
import type { FieldWrite } from "../state/detail";
import { PluginFieldCell } from "./PluginFieldCell";

const kind: FieldDef = { key: "kind", label: "Type", kind: { choice: ["easy", "tempo", "long"] }, phase: "plan" };
const effort: FieldDef = { key: "effort", label: "Effort", kind: { number: { unit: null, min: 1, max: 10, step: 1 } }, phase: "actual" };
const pace: FieldDef = { key: "pace", label: "Pace", kind: { duration: { unit: null, min: null, max: null } }, phase: "both" };
const flag: FieldDef = { key: "tired", label: "Tired", kind: "flag", phase: "both" };

/** The row of `def` with `value` stored in `phase`. */
function rowOf(def: FieldDef, phase: Phase, value: FieldValue | null): FieldRow {
  const data = value ? [{ plugin: "running", plan: [], actual: [], [phase]: [{ key: def.key, value }] }] : [];
  return fieldRow({ plugin: "running", pluginName: "Running", def, extension: null }, data as never);
}

function renderCell(row: FieldRow, phase: Phase, onWrite: (r: FieldRow, p: Phase, v: FieldValue) => Promise<FieldWrite>, wide = true) {
  return render(() => (
    <PluginFieldCell row={row} phase={phase} wide={wide} onWrite={onWrite} onClear={() => Promise.resolve({ ok: true } as FieldWrite)} />
  ));
}
const ok = () => Promise.resolve({ ok: true } as FieldWrite);

describe("<PluginFieldCell/> choice as segmented control", () => {
  it("renders a small choice as a radio group with the stored option checked", () => {
    renderCell(rowOf(kind, "plan", { choice: "tempo" }), "plan", ok);
    expect(screen.getByRole("radiogroup", { name: "Type, plan" })).toBeInTheDocument();
    expect(screen.getAllByRole("radio").map((r) => r.textContent)).toEqual(["easy", "tempo", "long"]);
    expect(screen.getByRole("radio", { name: "tempo" })).toBeChecked();
    expect(screen.queryByRole("combobox")).toBeNull();
  });

  it("shows an unset choice with nothing checked and the first option in the tab order", async () => {
    renderCell(rowOf(kind, "plan", null), "plan", ok);
    expect(screen.queryByRole("radio", { checked: true })).toBeNull();
    await userEvent.tab();
    expect(screen.getByRole("radio", { name: "easy" })).toHaveFocus();
  });

  it("writes a clicked option as a choice and does not write the stored one again", async () => {
    const onWrite = vi.fn(ok);
    renderCell(rowOf(kind, "plan", { choice: "easy" }), "plan", onWrite);
    await userEvent.click(screen.getByRole("radio", { name: "easy" }));
    expect(onWrite).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("radio", { name: "long" }));
    expect(onWrite).toHaveBeenCalledWith(expect.anything(), "plan", { choice: "long" });
  });

  it("writes with the arrow keys", async () => {
    const onWrite = vi.fn(ok);
    renderCell(rowOf(kind, "plan", { choice: "easy" }), "plan", onWrite);
    await userEvent.tab();
    await userEvent.keyboard("{ArrowRight}");
    expect(onWrite).toHaveBeenLastCalledWith(expect.anything(), "plan", { choice: "tempo" });
  });

  it("keeps the stored option and says why after a refused write", async () => {
    const onWrite = vi.fn(() => Promise.resolve({ invalid: "Type is not allowed today." } as FieldWrite));
    renderCell(rowOf(kind, "plan", { choice: "easy" }), "plan", onWrite);
    await userEvent.click(screen.getByRole("radio", { name: "long" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Type is not allowed today.");
    expect(screen.getByRole("radio", { name: "easy" })).toBeChecked();
    expect(screen.getByRole("radio", { name: "long" })).not.toBeChecked();
  });

  it("keeps the stored option after a failed write", async () => {
    renderCell(rowOf(kind, "plan", { choice: "easy" }), "plan", () => Promise.resolve({ failed: true } as FieldWrite));
    await userEvent.click(screen.getByRole("radio", { name: "long" }));
    await vi.waitFor(() => expect(screen.getByRole("radio", { name: "easy" })).toBeChecked());
  });

  it("disables the options of a locked cell", () => {
    render(() => (
      <PluginFieldCell row={rowOf(kind, "plan", null)} phase="plan" wide locked="Past" onWrite={ok} onClear={ok} />
    ));
    for (const radio of screen.getAllByRole("radio")) expect(radio).toBeDisabled();
  });

  it("keeps a select for a choice with many options", () => {
    const many: FieldDef = { ...kind, kind: { choice: ["a", "b", "c", "d", "e", "f"] } };
    renderCell(rowOf(many, "plan", { choice: "b" }), "plan", ok);
    expect(screen.getByRole("combobox", { name: "Type, plan" })).toHaveValue("b");
  });

  it("uses a select in a narrow cell for more than three options", () => {
    const four: FieldDef = { ...kind, kind: { choice: ["easy", "tempo", "long", "race"] }, phase: "both" };
    renderCell(rowOf(four, "plan", null), "plan", ok, false);
    expect(screen.getByRole("combobox", { name: "Type, plan" })).toBeInTheDocument();
  });

  it("uses a select in a half-width cell for a choice of three short options", () => {
    const three: FieldDef = { ...kind, phase: "both" };
    renderCell(rowOf(three, "plan", { choice: "easy" }), "plan", ok, false);
    expect(screen.getByRole("combobox", { name: "Type, plan" })).toHaveValue("easy");
    expect(screen.queryByRole("radiogroup")).toBeNull();
  });

  it("gives each segment its label as a tooltip, in case it is cut short", () => {
    renderCell(rowOf(kind, "plan", null), "plan", ok);
    expect(screen.getByRole("radio", { name: "tempo" })).toHaveAttribute("title", "tempo");
  });

  it("clears the stored option with Delete or Backspace", async () => {
    const onClear = vi.fn(ok);
    render(() => <PluginFieldCell row={rowOf(kind, "plan", { choice: "tempo" })} phase="plan" wide onWrite={ok} onClear={onClear} />);
    expect(screen.getByRole("radiogroup")).toHaveAttribute("aria-keyshortcuts", "Delete Backspace");
    await userEvent.tab();
    await userEvent.keyboard("{Delete}");
    expect(onClear).toHaveBeenCalledWith(expect.anything(), "plan", "scope");
    await userEvent.keyboard("{Backspace}");
    expect(onClear).toHaveBeenCalledTimes(2);
  });

  it("clears nothing when nothing is stored", async () => {
    const onClear = vi.fn(ok);
    render(() => <PluginFieldCell row={rowOf(kind, "plan", null)} phase="plan" wide onWrite={ok} onClear={onClear} />);
    await userEvent.tab();
    await userEvent.keyboard("{Delete}");
    expect(onClear).not.toHaveBeenCalled();
  });

  it("says why a clear is blocked: the value is the series' and the scope is this day", async () => {
    const onClear = vi.fn(ok);
    const stored = [{ plugin: "running", plan: [{ key: "kind", value: { choice: "tempo" } }], actual: [] }];
    const row = fieldRow({ plugin: "running", pluginName: "Running", def: kind, extension: null }, stored as never, stored as never);
    render(() => <PluginFieldCell row={row} phase="plan" wide onWrite={ok} onClear={onClear} />);
    await userEvent.tab();
    await userEvent.keyboard("{Delete}");
    expect(await screen.findByRole("status")).toHaveTextContent("This is the series value; choose All days to clear it.");
    expect(onClear).not.toHaveBeenCalled();
    expect(screen.getByRole("radio", { name: "tempo" })).toBeChecked();
  });
});

describe("<PluginFieldCell/> bounded integer as a scale", () => {
  it("renders 1 to 10 as ten radios and marks the stored one", () => {
    renderCell(rowOf(effort, "actual", { number: 6 }), "actual", ok);
    expect(screen.getByRole("radiogroup", { name: "Effort, actual" })).toBeInTheDocument();
    expect(screen.getAllByRole("radio").map((r) => r.textContent)).toEqual(["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"]);
    expect(screen.getByRole("radio", { name: "6" })).toBeChecked();
    expect(screen.queryByRole("textbox")).toBeNull();
  });

  it("shows an unset scale with nothing checked and no outline", () => {
    const { container } = renderCell(rowOf(effort, "actual", null), "actual", ok);
    expect(screen.queryByRole("radio", { checked: true })).toBeNull();
    expect(container.querySelector(".pa-none")).not.toBeNull();
  });

  it("writes a clicked number and a number reached with the arrow keys", async () => {
    const onWrite = vi.fn(ok);
    renderCell(rowOf(effort, "actual", { number: 6 }), "actual", onWrite);
    await userEvent.tab();
    expect(screen.getByRole("radio", { name: "6" })).toHaveFocus();
    await userEvent.keyboard("{ArrowLeft}");
    expect(onWrite).toHaveBeenLastCalledWith(expect.anything(), "actual", { number: 5 });
    await userEvent.click(screen.getByRole("radio", { name: "9" }));
    expect(onWrite).toHaveBeenLastCalledWith(expect.anything(), "actual", { number: 9 });
  });

  it("keeps the stored number after a refusal and shows the message", async () => {
    renderCell(rowOf(effort, "actual", { number: 6 }), "actual", () => Promise.resolve({ invalid: "Effort is too high today." } as FieldWrite));
    await userEvent.click(screen.getByRole("radio", { name: "9" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Effort is too high today.");
    expect(screen.getByRole("radio", { name: "6" })).toBeChecked();
  });

  it("clears the stored step with Delete", async () => {
    const onClear = vi.fn(ok);
    render(() => <PluginFieldCell row={rowOf(effort, "actual", { number: 6 })} phase="actual" wide onWrite={ok} onClear={onClear} />);
    await userEvent.tab();
    await userEvent.keyboard("{Delete}");
    expect(onClear).toHaveBeenCalledWith(expect.anything(), "actual", "scope");
  });

  it("stops at the ends instead of wrapping", async () => {
    const onWrite = vi.fn(ok);
    renderCell(rowOf(effort, "actual", { number: 10 }), "actual", onWrite);
    await userEvent.tab();
    await userEvent.keyboard("{ArrowRight}");
    expect(onWrite).not.toHaveBeenCalled();
    expect(screen.getByRole("radio", { name: "10" })).toHaveFocus();
  });

  it("shows a stored value that is not a step in a text input, so it can be edited", async () => {
    const onWrite = vi.fn(ok);
    renderCell(rowOf(effort, "actual", { number: 6.5 }), "actual", onWrite);
    expect(screen.queryByRole("radiogroup")).toBeNull();
    expect(screen.getByRole("textbox", { name: "Effort, actual" })).toHaveValue("6.5");
  });

  it("keeps a text input for a number with a unit even when its bounds are whole", () => {
    const hours: FieldDef = { ...effort, kind: { number: { unit: "h", min: 1, max: 8 } } };
    renderCell(rowOf(hours, "actual", { number: 3 }), "actual", ok);
    expect(screen.getByRole("textbox", { name: "Effort, actual" })).toHaveValue("3");
  });

  it("keeps a text input for an unbounded or wide-range number", () => {
    const wide: FieldDef = { ...effort, kind: { number: { unit: "km", min: 0, max: null } } };
    renderCell(rowOf(wide, "actual", { number: 6.2 }), "actual", ok);
    expect(screen.getByRole("textbox", { name: "Effort, actual" })).toHaveValue("6.2");
    expect(screen.getByRole("textbox")).toHaveAttribute("inputmode", "decimal");
    expect(screen.getByText("km")).toBeInTheDocument();
  });
});

describe("<PluginFieldCell/> duration", () => {
  it("shows a duration under an hour as m:ss, with no unit suffix", () => {
    const { container } = renderCell(rowOf(pace, "plan", { duration: 340 }), "plan", ok);
    expect(screen.getByRole("textbox", { name: "Pace, plan" })).toHaveValue("5:40");
    expect(container.querySelector(".pa-unit")).toBeNull();
  });

  it("writes a typed duration in each accepted form", async () => {
    const onWrite = vi.fn(ok);
    renderCell(rowOf(pace, "plan", null), "plan", onWrite);
    const input = screen.getByRole("textbox", { name: "Pace, plan" });
    expect(input).toHaveValue("");
    await userEvent.type(input, "5:32{Enter}");
    expect(onWrite).toHaveBeenLastCalledWith(expect.anything(), "plan", { duration: 332 });
  });

  it("keeps a checkbox for a flag", () => {
    renderCell(rowOf(flag, "plan", { flag: true }), "plan", ok);
    expect(screen.getByRole("checkbox", { name: "Tired, plan" })).toBeChecked();
  });
});
