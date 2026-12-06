/**
 * The harness's colour helpers, which the contrast checks in `visual.e2e.ts`
 * rely on. They need no page, so these tests only use the file's imports.
 */
import type { Locator } from "playwright";
import { describe, expect, it } from "vitest";
import { backdropOf, contrastRatio, parseColor } from "./harness";

/** A locator whose element's chain of backgrounds, own first, is `layers`. */
function withBackgrounds(layers: string[]): Locator {
  return { evaluate: async () => layers } as unknown as Locator;
}

describe("parseColor", () => {
  it("reads rgb, rgba and color(srgb) in both syntaxes", () => {
    expect(parseColor("rgb(10, 20, 30)")).toEqual({ r: 10, g: 20, b: 30, a: 1 });
    expect(parseColor("rgba(10, 20, 30, 0.5)")).toEqual({ r: 10, g: 20, b: 30, a: 0.5 });
    expect(parseColor("rgb(10 20 30 / 50%)")).toEqual({ r: 10, g: 20, b: 30, a: 0.5 });
    expect(parseColor("color(srgb 1 0.5 0 / 0.25)")).toEqual({ r: 255, g: 127.5, b: 0, a: 0.25 });
    expect(parseColor("rgba(0, 0, 0, 0)").a).toBe(0);
    expect(parseColor("transparent").a).toBe(0);
  });

  it("throws on another colour space instead of guessing", () => {
    for (const color of ["color(display-p3 1 0 0)", "oklch(0.5 0.1 200)", "lab(50 20 30)", "hsl(10 20% 30%)", "#fff", "red", ""]) {
      expect(() => parseColor(color), color).toThrow(/cannot read the colour/);
    }
  });
});

describe("contrastRatio", () => {
  it("is 21 for black on white and 1 for the same colour", () => {
    expect(contrastRatio("rgb(0, 0, 0)", "rgb(255, 255, 255)")).toBeCloseTo(21, 5);
    expect(contrastRatio("rgb(9, 9, 9)", "rgb(9, 9, 9)")).toBeCloseTo(1, 5);
  });

  it("blends a semi-transparent colour over the other one", () => {
    // Half black over white is mid grey (127.5), 4.0:1 against white.
    const half = contrastRatio("rgba(0, 0, 0, 0.5)", "rgb(255, 255, 255)");
    expect(half).toBeCloseTo(contrastRatio("rgb(127.5, 127.5, 127.5)", "rgb(255, 255, 255)"), 5);
    expect(contrastRatio("rgb(255, 255, 255)", "rgba(0, 0, 0, 0.5)")).toBeCloseTo(half, 5);
  });

  it("refuses two semi-transparent colours and other colour spaces", () => {
    expect(() => contrastRatio("rgba(0, 0, 0, 0.5)", "rgba(255, 255, 255, 0.5)")).toThrow(/semi-transparent/);
    expect(() => contrastRatio("color(display-p3 1 1 1)", "rgb(0, 0, 0)")).toThrow(/cannot read the colour/);
  });
});

describe("backdropOf", () => {
  it("is the first opaque background, not a transparent one in front of it", async () => {
    expect(await backdropOf(withBackgrounds(["rgba(0, 0, 0, 0)", "rgb(10, 20, 30)", "rgb(1, 2, 3)"]))).toBe("rgb(10.00, 20.00, 30.00)");
  });

  it("blends semi-transparent backgrounds over the ones behind them, white at the bottom", async () => {
    // Half black over white, then half white over that: 127.5 -> 191.25.
    expect(await backdropOf(withBackgrounds(["rgba(255, 255, 255, 0.5)", "rgba(0, 0, 0, 0.5)"]))).toBe("rgb(191.25, 191.25, 191.25)");
    expect(await backdropOf(withBackgrounds(["rgba(0, 0, 0, 0.5)", "rgb(200, 100, 0)"]))).toBe("rgb(100.00, 50.00, 0.00)");
  });

  it("throws on a background in another colour space", async () => {
    await expect(backdropOf(withBackgrounds(["color(display-p3 1 0 0)"]))).rejects.toThrow(/cannot read the colour/);
  });
});
