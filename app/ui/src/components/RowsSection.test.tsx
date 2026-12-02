import { render, screen } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { FieldDef, PluginData, Warning } from "../lib/api";
import type { FieldSlot } from "../lib/fieldSlots";
import type { FieldWrite } from "../state/detail";
import { ok } from "../test/rowFixtures";
import { RowsSection } from "./RowsSection";

const def: FieldDef = {
  key: "climbs",
  label: "Climbs",
  help: "One row per route.",
  phase: "both",
  kind: {
    rows: {
      columns: [
        { key: "grade", label: "Grade", kind: { text: { multiline: false } }, required: true },
        { key: "count", label: "Count", kind: { number: { unit: null, min: 1, max: 99, step: 1 } }, required: false },
      ],
      max_rows: null,
      unique: [],
    },
  },
};
const slot: FieldSlot = { plugin: "climbing", pluginName: "Climbing", def, extension: null };

function renderSection(data: PluginData[], extra: { locked?: string | null; warnings?: Warning[] } = {}) {
  const detail = { setPluginField: vi.fn(ok), clearPluginField: vi.fn(ok) };
  render(() => <RowsSection detail={detail} slot={slot} data={data} locked={extra.locked} warnings={extra.warnings} />);
  return detail;
}

const stored = (value: unknown): PluginData[] => [{ plugin: "climbing", plan: [{ key: "climbs", value: value as never }], actual: [] }];

describe("<RowsSection/>", () => {
  it("is a section named after the field and its plugin, with the help text and the table", () => {
    renderSection(stored({ rows: [{ grade: { text: "V4" } }] }));
    expect(screen.getByRole("region", { name: "Climbs" })).toBeInTheDocument();
    expect(screen.getByText("climbing")).toBeInTheDocument();
    expect(screen.getByText("One row per route.")).toBeInTheDocument();
    expect(screen.getByLabelText("Climbs row 1 Grade")).toHaveValue("V4");
  });

  it("writes the whole table in the plan phase, as one field value", async () => {
    const detail = renderSection(stored({ rows: [{ grade: { text: "V4" } }] }));
    await userEvent.click(screen.getByRole("button", { name: "Add row" }));
    await userEvent.type(screen.getByLabelText("Climbs row 2 Grade"), "V5{Enter}");
    expect(detail.setPluginField).toHaveBeenCalledTimes(1);
    expect(detail.setPluginField).toHaveBeenCalledWith("climbing", "climbs", "plan", { rows: [{ grade: { text: "V4" } }, { grade: { text: "V5" } }] });
  });

  it("clears the field when the table is emptied", async () => {
    const detail = renderSection(stored({ rows: [{ grade: { text: "V4" } }] }));
    await userEvent.click(screen.getByRole("button", { name: "Remove row 1" }));
    expect(detail.clearPluginField).toHaveBeenCalledWith("climbing", "climbs", "plan", "scope");
    expect(detail.setPluginField).not.toHaveBeenCalled();
  });

  it("uses the actual phase for a field that is only logged afterwards", async () => {
    const detail = { setPluginField: vi.fn(ok), clearPluginField: vi.fn(ok) };
    render(() => (
      <RowsSection
        detail={detail}
        slot={{ ...slot, def: { ...def, phase: "actual" } }}
        data={[{ plugin: "climbing", plan: [], actual: [{ key: "climbs", value: { rows: [{ grade: { text: "V4" } }] } }] }]}
      />
    ));
    await userEvent.click(screen.getByRole("button", { name: "Remove row 1" }));
    expect(detail.clearPluginField).toHaveBeenCalledWith("climbing", "climbs", "actual", "scope");
  });

  it("shows a stored text value read-only as an old format, and clears it on request", async () => {
    const detail = renderSection(stored({ text: "V4 x3\nV5 project" }));
    expect(screen.getByText("Old format")).toBeInTheDocument();
    expect(screen.getByText(/V4 x3/)).toBeInTheDocument();
    expect(screen.queryByRole("table")).toBeNull();
    expect(screen.queryByRole("button", { name: "Add row" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Clear Climbs" }));
    expect(detail.clearPluginField).toHaveBeenCalledWith("climbing", "climbs", "plan", "scope");
  });

  it("shows an empty table (with Add row) when nothing is stored", () => {
    renderSection([]);
    expect(screen.getByText("No rows yet.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Add row" })).toBeEnabled();
  });

  it("is locked with the reason shown", () => {
    renderSection(stored({ rows: [{ grade: { text: "V4" } }] }), { locked: "Choose This day or All days to edit plan fields." });
    expect(screen.getByLabelText("Climbs row 1 Grade")).toBeDisabled();
    expect(screen.getByText("Choose This day or All days to edit plan fields.")).toBeInTheDocument();
  });

  it("shows the warnings that point at its rows", () => {
    const warning: Warning = {
      plugin: "climbing",
      field: { key: "climbs", row: 0 },
      severity: "warn",
      message: "V99 is not a grade.",
      stale: false,
      context_id: "i",
      item_id: "i",
      occurrence_date: null,
      proposal: null,
    };
    renderSection(stored({ rows: [{ grade: { text: "V99" } }] }), { warnings: [warning] });
    expect(screen.getByText("V99 is not a grade.")).toBeInTheDocument();
  });

  it("passes the backend's problems to the table under their cells", async () => {
    const detail = { setPluginField: vi.fn(async () => ({ invalid: "x", problems: [{ row: 1, column: "grade", field: null, message: "No such grade." }] }) as FieldWrite), clearPluginField: vi.fn(ok) };
    render(() => <RowsSection detail={detail} slot={slot} data={stored({ rows: [{ grade: { text: "V4" } }] })} />);
    await userEvent.click(screen.getByRole("button", { name: "Add row" }));
    await userEvent.type(screen.getByLabelText("Climbs row 2 Grade"), "V99{Enter}");
    expect(await screen.findByText("No such grade.")).toBeInTheDocument();
  });
});
