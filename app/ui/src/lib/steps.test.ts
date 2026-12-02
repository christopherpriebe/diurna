import { describe, expect, it } from "vitest";
import { presetsProblem } from "./presets";
import { addStep, changeStep, moveStepUp, parseMinutes, removeStep, segmentsOf, stepsProblem } from "./steps";

describe("step lists", () => {
  const steps = [
    { label: "A", minutes: 5 },
    { label: "B", minutes: 10 },
  ];

  it("adds, removes, moves and changes steps without touching the original", () => {
    expect(addStep(steps)).toHaveLength(3);
    expect(removeStep(steps, 0)).toEqual([{ label: "B", minutes: 10 }]);
    expect(moveStepUp(steps, 1).map((s) => s.label)).toEqual(["B", "A"]);
    expect(moveStepUp(steps, 0)).toEqual(steps);
    expect(changeStep(steps, 1, { minutes: 15 })[1]).toEqual({ label: "B", minutes: 15 });
    expect(steps[1]?.minutes).toBe(10);
  });

  it("reads whole minutes", () => {
    expect(parseMinutes(" 15 ")).toBe(15);
    for (const bad of ["", "-5", "1.5", "ten", "12345"]) expect(parseMinutes(bad), bad).toBeNull();
  });

  it("finds the steps of a plan field", () => {
    const data = [{ plugin: "core-overhead", plan: [{ key: "before", value: { segments: steps } }], actual: [] }];
    expect(segmentsOf(data, "core-overhead", "before")).toEqual(steps);
    expect(segmentsOf(data, "core-overhead", "after")).toEqual([]);
    expect(segmentsOf(data, "core-overhead", "before", "actual")).toEqual([]);
  });
});

describe("stepsProblem", () => {
  it("applies the limits of the SDK's segments check", () => {
    expect(stepsProblem([{ label: "a", minutes: 1440 }])).toBeNull();
    expect(stepsProblem([{ label: "a", minutes: 1441 }])).toBe("A step takes at most 1440 minutes.");
    expect(stepsProblem(Array.from({ length: 64 }, () => ({ label: "a", minutes: 1 })))).toBeNull();
    expect(stepsProblem(Array.from({ length: 65 }, () => ({ label: "a", minutes: 1 })))).toBe("A list takes at most 64 steps.");
    expect(stepsProblem([{ label: "é".repeat(2049), minutes: 1 }])).toMatch(/at most 4096 bytes/);
  });

  it("keeps a preset with an impossible step from being saved", () => {
    expect(presetsProblem([{ name: "x", before: [{ label: "a", minutes: 2000 }], after: [] }])).toBe(
      "A step takes at most 1440 minutes.",
    );
  });
});
