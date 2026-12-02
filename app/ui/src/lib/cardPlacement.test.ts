import { describe, expect, it } from "vitest";
import { cardPosition } from "./cardPlacement";

describe("cardPosition", () => {
  const view = { width: 1440, height: 900 };
  const card = { width: 304, height: 280 };

  it("puts the card left of the box, a little above it", () => {
    const at = cardPosition({ left: 900, top: 300, right: 1000, bottom: 360 }, card, view);
    expect(at).toEqual({ left: 900 - 12 - 304, top: 266 });
  });

  it("goes to the right when there is no room on the left", () => {
    expect(cardPosition({ left: 100, top: 300, right: 200, bottom: 360 }, card, view).left).toBe(212);
  });

  it("stays inside the window", () => {
    const at = cardPosition({ left: 100, top: 880, right: 1430, bottom: 890 }, card, view);
    expect(at.top).toBe(900 - 280 - 8);
    expect(at.left).toBe(1440 - 304 - 8);
    expect(cardPosition({ left: 900, top: 5, right: 1000, bottom: 60 }, card, view).top).toBe(8);
  });
});
