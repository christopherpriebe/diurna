import { describe, expect, it } from "vitest";
import type { FieldDef } from "./api";
import { isWideSetting, settingHint } from "./settingsForm";

const def = (kind: FieldDef["kind"], key = "k"): FieldDef => ({ key, label: "K", kind, phase: "both" });

describe("settingHint", () => {
  it("writes the bounds of a number", () => {
    expect(settingHint(def({ number: { unit: "km", min: 1, max: 10 } }))).toBe("1–10 km");
    expect(settingHint(def({ number: { unit: null, min: 0, max: null } }))).toBe("at least 0");
    expect(settingHint(def({ number: { unit: "%", min: null, max: 50 } }))).toBe("at most 50 %");
  });

  it("has nothing to say about other kinds or unbounded numbers", () => {
    expect(settingHint(def({ number: { unit: null, min: null, max: null } }))).toBeNull();
    expect(settingHint(def({ duration: { unit: null, min: null, max: null } }))).toBeNull();
    expect(settingHint(def({ choice: ["a"] }))).toBeNull();
  });
});

describe("isWideSetting", () => {
  it("gives step lists and tables a full row", () => {
    expect(isWideSetting(def("segments"))).toBe(true);
    expect(isWideSetting(def({ rows: { columns: [], max_rows: null, unique: [] } }))).toBe(true);
    expect(isWideSetting(def({ text: { multiline: false } }, "presets"))).toBe(false);
    expect(isWideSetting(def("flag"))).toBe(false);
  });
});
