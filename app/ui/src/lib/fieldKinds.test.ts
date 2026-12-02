import { describe, expect, it } from "vitest";
import type { CellKind, FieldDef, FieldKind } from "./api";
import { choiceOf, choicesChosen, fieldControl, flagOf, kindHolds, kindName, multiChoicesOf, scaleOf, toggleChoice } from "./fieldKinds";
import { formatValue, parseFieldInput, valueProblem } from "./fieldInput";

describe("choiceOf and flagOf", () => {
  it("read the option or flag a value holds, and nothing from another kind or no value", () => {
    expect(choiceOf({ choice: "Sunday" })).toBe("Sunday");
    expect(choiceOf({ flag: true })).toBe("");
    expect(choiceOf(null)).toBe("");
    expect(flagOf({ flag: true })).toBe(true);
    expect(flagOf({ flag: false })).toBe(false);
    expect(flagOf({ choice: "Sunday" })).toBe(false);
    expect(flagOf(null)).toBe(false);
  });
});

describe("which control a field gets", () => {
  const effort: FieldDef["kind"] = { number: { unit: null, min: 1, max: 10, step: 1 } };
  it("gives a small choice a segmented control and a long one a select", () => {
    expect(fieldControl({ choice: ["easy", "tempo", "long"] }, true)).toBe("segmented");
    expect(fieldControl({ choice: ["on", "off"] }, false)).toBe("segmented");
    expect(fieldControl({ choice: ["easy", "tempo", "long", "race"] }, true)).toBe("segmented");
    expect(fieldControl({ choice: ["a", "b", "c", "d", "e"] }, true)).toBe("select");
    expect(fieldControl({ choice: ["very easy run", "tempo"] }, true)).toBe("select");
    expect(fieldControl({ choice: ["easy", "tempo", "long"] }, false)).toBe("select");
    expect(fieldControl({ choice: ["easy", "tempo"] }, false)).toBe("select");
    expect(fieldControl({ choice: ["poor", "ok", "good"] }, false)).toBe("select");
    expect(fieldControl({ choice: ["only"] }, true)).toBe("select");
  });

  it("gives a bounded small-range integer a scale and any other number a text input", () => {
    expect(fieldControl(effort, true)).toBe("scale");
    expect(fieldControl({ number: { unit: null, min: 0, max: 4, step: 1 } }, false)).toBe("scale");
    expect(fieldControl(effort, false)).toBe("input");
    expect(fieldControl({ number: { unit: null, min: 1, max: 11, step: 1 } }, true)).toBe("input");
    expect(fieldControl({ number: { unit: "km", min: 0, max: null } }, true)).toBe("input");
    expect(fieldControl({ number: { unit: null, min: 0.5, max: 5, step: 1 } }, true)).toBe("input");
    expect(fieldControl({ number: { unit: null, min: 5, max: 1, step: 1 } }, true)).toBe("input");
  });

  it("keeps a text input for a number without a step or a stored value that is not a step", () => {
    expect(fieldControl({ number: { unit: "h", min: 1, max: 8 } }, true)).toBe("input");
    expect(fieldControl(effort, true, { number: 6 })).toBe("scale");
    expect(fieldControl(effort, true, { number: 6.5 })).toBe("input");
    expect(fieldControl(effort, true, { number: 11 })).toBe("input");
    expect(scaleOf({ number: { unit: "h", min: 1, max: 8 } })).toEqual([]);
    // A unit alone does not matter: with a step it is a scale.
    expect(fieldControl({ number: { unit: "h", min: 1, max: 8, step: 1 } }, true)).toBe("scale");
  });

  it("keeps the other kinds as they are", () => {
    expect(fieldControl("flag", true)).toBe("flag");
    expect(fieldControl({ duration: { unit: null, min: null, max: null } }, true)).toBe("input");
    expect(fieldControl({ text: { multiline: false } }, true)).toBe("input");
    expect(fieldControl("day", true)).toBe("input");
  });

  it("lists the steps of a scale", () => {
    expect(scaleOf(effort)).toEqual([1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
    expect(scaleOf({ duration: { unit: null, min: null, max: null } })).toEqual([]);
  });
});

describe("kinds of contract 0.2", () => {
  const def = (kind: FieldDef["kind"]): FieldDef => ({ key: "k", label: "K", kind, phase: "both" });

  it("names a kind from its string or its object form", () => {
    expect(kindName("flag")).toBe("flag");
    expect(kindName({ text: { multiline: false } })).toBe("text");
    expect(kindName({ duration: { unit: "/km", min: null, max: null, precision: "seconds" } })).toBe("duration");
    expect(kindName({ choices: ["a"] })).toBe("choices");
  });

  it("reads typed input for the object forms of text and duration", () => {
    const text = def({ text: { multiline: true } });
    expect(parseFieldInput(text, "hello")).toEqual({ ok: true, value: { text: "hello" } });
    const pace = def({ duration: { unit: "/km", min: null, max: null, precision: "seconds" } });
    expect(parseFieldInput(pace, "5:40")).toEqual({ ok: true, value: { duration: 340 } });
  });
});

const fieldOf = (kind: FieldKind, label = "K"): FieldDef => ({ key: "k", label, kind, phase: "both" });

describe("choices as chips", () => {
  const days: FieldKind = { choices: ["mon", "tue", "wed", "thu"] };

  it("reads the options and the chosen ones", () => {
    expect(multiChoicesOf(days)).toEqual(["mon", "tue", "wed", "thu"]);
    expect(multiChoicesOf({ choice: ["a"] })).toEqual([]);
    expect(choicesChosen({ choices: ["tue"] })).toEqual(["tue"]);
    expect(choicesChosen({ choice: "tue" })).toEqual([]);
    expect(choicesChosen(null)).toEqual([]);
  });

  it("toggles an option and keeps the declared order", () => {
    expect(toggleChoice(["mon", "tue", "wed", "thu"], ["wed"], "mon")).toEqual(["mon", "wed"]);
    expect(toggleChoice(["mon", "tue", "wed", "thu"], ["mon", "wed"], "wed")).toEqual(["mon"]);
    expect(toggleChoice(["mon", "tue", "wed", "thu"], [], "thu")).toEqual(["thu"]);
  });

  it("has a chips control and checks a value against the options", () => {
    expect(fieldControl(days, true)).toBe("chips");
    expect(fieldControl(days, false)).toBe("chips");
    const field = fieldOf(days, "Days");
    expect(valueProblem(field, { choices: ["mon", "fri"] })).toBe("Days must be some of mon, tue, wed, thu.");
    expect(valueProblem(field, { choices: ["mon", "mon"] })).toBe("Days lists mon twice.");
    expect(valueProblem(field, { choices: [] })).toBeNull();
    expect(formatValue(days, { choices: ["tue", "thu"] })).toBe("tue, thu");
    expect(formatValue(days, { choices: [] })).toBe("None");
  });
});

describe("kindHolds", () => {
  it("is true when the value has the variant the declared kind stores", () => {
    const cases: [CellKind | FieldKind, Parameters<typeof kindHolds>[1], boolean][] = [
      [{ text: { multiline: false } }, { text: "x" }, true],
      [{ text: { multiline: true } }, { text: "x" }, true],
      [{ text: { multiline: false } }, { number: 1 }, false],
      [{ number: { unit: null, min: null, max: null } }, { number: 1 }, true],
      [{ duration: { unit: null, min: null, max: null } }, { number: 1 }, false],
      ["time", { duration: 5 }, false],
      ["time", { time: 5 }, true],
      [{ choices: ["a"] }, { choice: "a" }, false],
      [{ rows: { columns: [], max_rows: null, unique: [] } }, { text: "Sunday: shower 10" }, false],
      [{ rows: { columns: [], max_rows: null, unique: [] } }, { rows: [] }, true],
      ["segments", { segments: [] }, true],
    ];
    for (const [kind, value, expected] of cases) expect(kindHolds(kind, value), JSON.stringify([kind, value])).toBe(expected);
  });
});

describe("number scales", () => {
  it("renders a step of 1 over at most ten steps as a scale", () => {
    const scale: FieldKind = { number: { unit: null, min: 1, max: 5, step: 1 } };
    expect(scaleOf(scale)).toEqual([1, 2, 3, 4, 5]);
    expect(fieldControl(scale, true)).toBe("scale");
    // A unit does not stop an explicit step from being a scale.
    expect(scaleOf({ number: { unit: "x", min: 0, max: 3, step: 1 } })).toEqual([0, 1, 2, 3]);
    // Not a scale: another step, too many steps, open bounds.
    expect(scaleOf({ number: { unit: null, min: 1, max: 5, step: 2 } })).toEqual([]);
    expect(scaleOf({ number: { unit: null, min: 1, max: 12, step: 1 } })).toEqual([]);
    expect(scaleOf({ number: { unit: null, min: 1, max: null, step: 1 } })).toEqual([]);
  });

  it("gives a number with whole bounds and no step no scale", () => {
    const open = { number: { unit: null, min: 1, max: 10 } };
    expect(scaleOf(open)).toEqual([]);
    expect(scaleOf({ number: { unit: null, min: 1, max: 10, step: null } })).toEqual([]);
    expect(fieldControl(open, true)).toBe("input");
    expect(scaleOf({ number: { unit: null, min: 1, max: 10, step: 1 } })).toHaveLength(10);
  });
});
