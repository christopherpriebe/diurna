import { describe, expect, it } from "vitest";
import { hourLabelHidden } from "./gutter";

describe("hourLabelHidden", () => {
  const view = { scrollTop: 100, height: 400 }; // shows 100..500

  it("keeps a label that is wholly in view", () => {
    expect(hourLabelHidden(300, view, null)).toBe(false);
    expect(hourLabelHidden(108, view, null)).toBe(false); // the box starts exactly at the top edge
  });

  it("keeps a label that is wholly out of view", () => {
    expect(hourLabelHidden(50, view, null)).toBe(false);
    expect(hourLabelHidden(600, view, null)).toBe(false);
  });

  it("drops a label that the top or the bottom edge cuts", () => {
    expect(hourLabelHidden(100, view, null)).toBe(true);
    expect(hourLabelHidden(105, view, null)).toBe(true);
    expect(hourLabelHidden(95, view, null)).toBe(true);
    expect(hourLabelHidden(500, view, null)).toBe(true);
  });

  it("cuts nothing when the viewport has no height yet", () => {
    expect(hourLabelHidden(0, { scrollTop: 0, height: 0 }, null)).toBe(false);
  });

  it("drops a label that the now chip would cover, and only that one", () => {
    expect(hourLabelHidden(300, view, 312)).toBe(true);
    expect(hourLabelHidden(300, view, 288)).toBe(true);
    expect(hourLabelHidden(300, view, 330)).toBe(false);
    expect(hourLabelHidden(300, view, 270)).toBe(false);
    expect(hourLabelHidden(300, view, null)).toBe(false);
  });
});
