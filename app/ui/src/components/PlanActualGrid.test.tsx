import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";
import type { FieldDef, FieldValue } from "../lib/api";
import type { FieldSlot } from "../lib/fieldSlots";
import { PlanActualGrid } from "./PlanActualGrid";

const effort: FieldDef = { key: "effort", label: "Effort", kind: { number: { unit: null, min: 1, max: 10, step: 1 } }, phase: "actual" };

/** The grid of a single `effort` field storing `value` in its actual phase. */
function renderEffort(value: FieldValue | null) {
  const slot: FieldSlot = { plugin: "running", pluginName: "Running", def: effort, extension: null };
  const data = value ? [{ plugin: "running", plan: [], actual: [{ key: "effort", value }] }] : [];
  return render(() => <PlanActualGrid plan={{ start: 540, end: 600 }} actual={null} running={false} fields={[slot]} data={data} />);
}

/** The cells of the effort row. */
const effortCells = () => document.querySelectorAll('[data-field="running/effort"] td');

describe("<PlanActualGrid/> field cells", () => {
  it("lets a scale take both columns", () => {
    renderEffort({ number: 7 });
    expect(screen.getByRole("radiogroup", { name: "Effort, actual" })).toBeInTheDocument();
    expect(effortCells()).toHaveLength(1);
    expect(effortCells()[0]).toHaveAttribute("colspan", "2");
  });

  it("gives a stored value off the scale a text input in its own column, like the control it gets", () => {
    renderEffort({ number: 6.5 });
    expect(screen.getByLabelText("Effort, actual")).toHaveValue("6.5");
    // The plan column holds the empty placeholder, the actual column the input.
    expect(effortCells()).toHaveLength(2);
    expect(effortCells()[1]).toHaveAttribute("colspan", "1");
  });
});
