import { describe, expect, it } from "vitest";
import { clipSpan } from "./clip";
import { layoutColumn } from "./column";
import { textLayout, TEXT_BLOCK_PX } from "./text";
import { DEFAULT_WINDOW } from "./window";
import { occ } from "../../test/layoutFixtures";

const H = DEFAULT_WINDOW.hourPx; // 36

describe("textLayout", () => {
  const win = DEFAULT_WINDOW;
  const box = (a: number, b: number) => clipSpan({ start: a, end: b }, win);

  it("sits at the top for a plan with no actual", () => {
    expect(textLayout(box(540, 660), null, win)).toEqual({ short: false, compact: false, inverted: false, padTop: 4 });
  });

  it("flags short boxes (under 34px, i.e. under 57 minutes)", () => {
    expect(textLayout(box(540, 570), null, win).short).toBe(true);
    expect(textLayout(box(540, 600), null, win).short).toBe(false);
  });

  it("sits on the fill when the actual covers the plan from the start", () => {
    expect(textLayout(box(540, 660), box(540, 650), win)).toEqual({ short: false, compact: false, inverted: true, padTop: 4 });
  });

  it("moves below a late start", () => {
    const t = textLayout(box(540, 660), box(560, 660), win);
    expect(t.inverted).toBe(true);
    expect(t.padTop).toBeCloseTo((20 * H) / 60 + 3);
  });

  it("goes under a fill that is too small to carry it", () => {
    const t = textLayout(box(540, 660), box(540, 560), win); // 12px of fill
    expect(t.inverted).toBe(false);
    expect(t.padTop).toBeCloseTo((20 * H) / 60 + 3);
  });

  it("falls back to the top when a late, overrunning actual leaves no room for the text", () => {
    // Plan 9:00-11:00, actual 10:40-12:00: the fill under the plan is only 12px.
    const t = textLayout(box(540, 660), box(640, 720), win);
    expect(t).toEqual({ short: false, compact: false, inverted: false, padTop: 4 });
  });

  it("falls back to the top when the actual starts too far down to carry two lines", () => {
    const t = textLayout(box(540, 660), box(620, 700), win);
    expect(t).toEqual({ short: false, compact: false, inverted: false, padTop: 4 });
  });

  it("keeps the text below a small fill when it still fits in the box", () => {
    const t = textLayout(box(540, 660), box(540, 560), win);
    expect(t.padTop).toBeCloseTo(15);
    expect(t.padTop + TEXT_BLOCK_PX).toBeLessThanOrEqual(72);
  });

  it("keeps the text on the fill when the fill covers the title row but the block does not fit below a late start", () => {
    // Plan 9:00-10:00 (36px), actual 9:10-10:00: fill covers 6-36px.
    const t = textLayout(box(540, 600), box(550, 600), win);
    expect(t.inverted).toBe(true);
    expect(t.padTop).toBeCloseTo(6);
  });

  it("keeps the text inverted when the fill covers the title row but not the whole block", () => {
    // Plan 9:00-10:00, actual 9:00-9:40: fill covers 0-24px; the title row fits on it at 6px.
    const t = textLayout(box(540, 600), box(540, 580), win);
    expect(t.inverted).toBe(true);
    expect(t.padTop).toBeGreaterThanOrEqual(4);
    expect(t.padTop).toBeLessThanOrEqual(6);
  });

  /**
   * Everything below reads the boxes the way the component draws them: from
   * `layoutColumn`'s plan and actual (`top`, `height`), the actual at its exact
   * height. The text stretch (two lines, or one row when `compact`) must fit in
   * the plan box and lie fully on the ink fill (inverted) or fully off it.
   */
  describe("against the drawn geometry", () => {
    const eps = 0.001;
    const TITLE_ROW_PX = 15;
    const MON_ = "2026-10-12";

    /** Lay out one occurrence and read back what is drawn. */
    function drawn(planStart: number, planEnd: number, as: number, ae: number) {
      const o = occ("x", MON_, [planStart, planEnd], [as, ae]);
      const item = layoutColumn(MON_, [o]).items[0];
      const plan = item?.plan;
      const actual = item?.actual;
      if (!item || !plan || !actual) throw new Error("expected a plan and an actual");
      const edge = (y: number) => Math.max(0, Math.min(y - plan.top, plan.height));
      const fillTop = edge(actual.top);
      const fillBottom = edge(actual.top + actual.height);
      const t = item.text;
      const height = t.compact ? TITLE_ROW_PX : TEXT_BLOCK_PX;
      /** Pixels of a stretch at `pad` that are on the fill. */
      const on = (pad: number, h: number) =>
        Math.max(0, Math.min(pad + h, fillBottom) - Math.max(pad, fillTop));
      const clear = (pad: number, h: number) =>
        pad + h <= plan.height + eps && (on(pad, h) < eps || on(pad, h) > h - eps);
      const design =
        fillBottom - fillTop >= TEXT_BLOCK_PX ? (fillTop > 0 ? fillTop + 3 : 4) : Math.max(4, fillBottom + 3);
      let clearAnywhere = false; // some single-row position is clear, found by scanning every half pixel
      for (let pad = 4; pad + TITLE_ROW_PX <= plan.height + eps; pad += 0.5) {
        if (clear(pad, TITLE_ROW_PX)) clearAnywhere = true;
      }
      return { plan, actual, t, height, fillTop, fillBottom, on, clear, design, clearAnywhere };
    }

    const label = (ps: number, pe: number, as: number, ae: number) =>
      `plan ${ps}-${pe}, actual ${as}-${ae}`;

    /** The invariants for one case; returns whether a clear position existed. */
    function verify(ps: number, pe: number, as: number, ae: number): boolean {
      const d = drawn(ps, pe, as, ae);
      const name = `${label(ps, pe, as, ae)}: ${JSON.stringify(d.t)}`;
      if (d.t.short || d.fillBottom - d.fillTop <= eps) return false;
      // The text fits in the plan box.
      expect(d.t.padTop + d.height, `fits (${name})`).toBeLessThanOrEqual(d.plan.height + eps);
      if (d.clearAnywhere) {
        // Fully on the fill (inverted) or fully off it (not inverted), the whole stretch.
        const onPx = d.on(d.t.padTop, d.height);
        const inverted = onPx > d.height - eps;
        expect(inverted || onPx < eps, `on or off the fill (${name})`).toBe(true);
        expect(d.t.inverted, `inverted iff on (${name})`).toBe(inverted);
        // Two lines are used whenever a clear two-line position exists.
        let twoLines = false;
        for (let pad = 4; pad + TEXT_BLOCK_PX <= d.plan.height + eps; pad += 0.5) {
          if (d.clear(pad, TEXT_BLOCK_PX)) twoLines = true;
        }
        expect(d.t.compact, `compact only when no clear two-line position exists (${name})`).toBe(
          !twoLines,
        );
        // The design's position wins when it is clear.
        if (d.clear(d.design, TEXT_BLOCK_PX)) {
          expect(d.t.padTop, `design position (${name})`).toBeCloseTo(d.design);
        }
      }
      return d.clearAnywhere;
    }

    it("reviewer probes: tiny fills in a 2-hour and a 1-hour plan", () => {
      // The fill is drawn at its exact height (3px, 6px, 1.2px, 3px), not stretched to 14px.
      expect(drawn(540, 660, 540, 545).actual.height).toBeCloseTo(3);
      expect(drawn(540, 660, 560, 562).actual.height).toBeCloseTo(1.2);
      for (const [ps, pe, as, ae] of [
        [540, 660, 540, 545],
        [540, 660, 540, 550],
        [540, 660, 560, 562],
        [540, 600, 555, 560],
      ] as const) {
        expect(verify(ps, pe, as, ae), label(ps, pe, as, ae)).toBe(true);
      }
      // 9:00-11:00 with 9:00-9:05 logged: 3px of fill at the top, the design puts the text below it.
      expect(drawn(540, 660, 540, 545).t).toEqual({ short: false, compact: false, inverted: false, padTop: 6 });
      // 9:00-10:00 with 9:15-9:20: the fill sits at 9-12px, the one-hour box has no room for two lines around it.
      const t = drawn(540, 600, 555, 560).t;
      expect(t.compact).toBe(true);
      expect(t.inverted).toBe(false);
    });

    it("earlier examples", () => {
      for (const [ps, pe, as, ae] of [
        [540, 600, 550, 600], // 9:10-10:00
        [540, 600, 540, 580], // 9:00-9:40
        [540, 600, 540, 560], // 9:00-9:20
      ] as const) {
        expect(verify(ps, pe, as, ae), label(ps, pe, as, ae)).toBe(true);
      }
      expect(drawn(540, 600, 550, 600).t).toMatchObject({ compact: false, inverted: true });
      expect(drawn(540, 600, 540, 580).t).toMatchObject({ inverted: true });
      expect(drawn(540, 600, 540, 560).t).toMatchObject({ compact: true, inverted: false });
    });

    it("holds for plans of 57 to 120 minutes against many actuals, 5-minute ones included", () => {
      let cases = 0;
      let clearCases = 0;
      for (const len of [57, 58, 60, 62, 65, 68, 70, 80, 90, 120]) {
        for (let s = -10; s <= len + 20; s += 5) {
          for (const dur of [5, 10, 15, 20, 25, 30, 40, 50, 60, 90, 130]) {
            if (verify(540, 540 + len, 540 + s, 540 + s + dur)) clearCases += 1;
            cases += 1;
          }
        }
      }
      expect(cases).toBeGreaterThan(500);
      expect(clearCases).toBeGreaterThan(300);
    });

    it("keeps the unavoidable straddle small when no position is clear", () => {
      let worst = 0;
      for (const len of [57, 58, 60, 62, 65, 68, 70, 80, 90, 120]) {
        for (let s = -10; s <= len + 20; s += 5) {
          for (const dur of [5, 10, 15, 20, 25, 30, 40, 50, 60, 90, 130]) {
            const d = drawn(540, 540 + len, 540 + s, 540 + s + dur);
            if (d.t.short || d.clearAnywhere || d.fillBottom - d.fillTop <= eps) continue;
            const on = d.on(d.t.padTop, TITLE_ROW_PX);
            worst = Math.max(worst, Math.min(on, TITLE_ROW_PX - on));
          }
        }
      }
      expect(worst).toBeLessThanOrEqual(7.5);
    });
  });

  it("inverts a short box only when the actual matches the plan within 6 minutes", () => {
    expect(textLayout(box(540, 570), box(543, 572), win).inverted).toBe(true);
    expect(textLayout(box(540, 570), box(550, 575), win).inverted).toBe(false);
  });

  it("inverts text on an actual-only box", () => {
    expect(textLayout(null, box(540, 660), win).inverted).toBe(true);
  });
});
