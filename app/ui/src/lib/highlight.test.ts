import { describe, expect, it } from "vitest";
import { highlightSegments, scalarToUtf16 } from "./highlight";

describe("scalarToUtf16", () => {
  it("is the identity for text in the Basic Multilingual Plane", () => {
    expect(scalarToUtf16("héllo", 3)).toBe(3);
  });

  it("counts an astral character as one scalar and two code units", () => {
    expect(scalarToUtf16("a😀b", 1)).toBe(1);
    expect(scalarToUtf16("a😀b", 2)).toBe(3);
    expect(scalarToUtf16("a😀b", 3)).toBe(4);
  });

  it("clamps offsets outside the text", () => {
    expect(scalarToUtf16("a😀", 99)).toBe(3);
    expect(scalarToUtf16("abc", -2)).toBe(0);
  });
});

describe("highlightSegments", () => {
  it("splits into before, match and after", () => {
    expect(highlightSegments("Deep work", { start: 5, end: 9 })).toEqual([
      { text: "Deep ", match: false },
      { text: "work", match: true },
    ]);
    expect(highlightSegments("Deep work", { start: 2, end: 4 })).toEqual([
      { text: "De", match: false },
      { text: "ep", match: true },
      { text: " work", match: false },
    ]);
  });

  it("highlights after emoji with scalar offsets, not code-unit offsets", () => {
    // 🏃 is one scalar (two code units): "run" sits at scalar 2..5, code units 3..6.
    expect(highlightSegments("🏃 run 🏃", { start: 2, end: 5 })).toEqual([
      { text: "🏃 ", match: false },
      { text: "run", match: true },
      { text: " 🏃", match: false },
    ]);
  });

  it("can highlight an emoji itself without splitting its surrogate pair", () => {
    expect(highlightSegments("a🏃b", { start: 1, end: 2 })).toEqual([
      { text: "a", match: false },
      { text: "🏃", match: true },
      { text: "b", match: false },
    ]);
  });

  it("leaves the text plain without a usable range", () => {
    expect(highlightSegments("abc", null)).toEqual([{ text: "abc", match: false }]);
    expect(highlightSegments("abc", { start: 2, end: 2 })).toEqual([{ text: "abc", match: false }]);
    expect(highlightSegments("abc", { start: 3, end: 1 })).toEqual([{ text: "abc", match: false }]);
    expect(highlightSegments("", { start: 0, end: 1 })).toEqual([]);
  });

  it("clamps a range that runs past the end", () => {
    expect(highlightSegments("abc", { start: 1, end: 9 })).toEqual([
      { text: "a", match: false },
      { text: "bc", match: true },
    ]);
  });
});
