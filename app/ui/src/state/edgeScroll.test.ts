import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { EDGE_MAX_STEP_PX } from "../lib/layout";
import { createEdgeAutoScroll } from "./edgeScroll";

/** A scroll container at client y 100..700 whose `scrollTop` is clamped to 0..max like a real one. */
function scroller(max = 1000) {
  const el = document.createElement("div");
  let top = 0;
  Object.defineProperty(el, "scrollTop", {
    get: () => top,
    set: (v: number) => {
      top = Math.min(max, Math.max(0, v));
    },
  });
  el.getBoundingClientRect = () => ({ top: 100, bottom: 700, left: 0, right: 100, width: 100, height: 600, x: 0, y: 100, toJSON: () => ({}) });
  return el;
}

describe("createEdgeAutoScroll", () => {
  let frames: FrameRequestCallback[];
  const runFrame = () => frames.shift()?.(0);
  beforeEach(() => {
    frames = [];
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => frames.push(cb));
    vi.stubGlobal("cancelAnimationFrame", () => {
      frames = [];
    });
  });
  afterEach(() => vi.unstubAllGlobals());

  it("drag_near_edge_autoscrolls: scrolls down each frame while the pointer is at the bottom edge", () => {
    const el = scroller();
    const moved = vi.fn();
    const drag = createEdgeAutoScroll(el, moved);
    drag.update(700);
    runFrame();
    expect(el.scrollTop).toBe(EDGE_MAX_STEP_PX);
    runFrame();
    expect(el.scrollTop).toBe(2 * EDGE_MAX_STEP_PX);
    expect(moved).toHaveBeenCalledWith(EDGE_MAX_STEP_PX);
    drag.stop();
    expect(frames).toEqual([]);
  });

  it("scrolls up near the top edge, and stops by itself at the top of the grid", () => {
    const el = scroller();
    el.scrollTop = 20;
    const drag = createEdgeAutoScroll(el);
    drag.update(100);
    runFrame();
    expect(el.scrollTop).toBe(2);
    runFrame();
    expect(el.scrollTop).toBe(0);
    runFrame(); // nothing moved: the loop ends
    expect(frames).toEqual([]);
  });

  it("does not scroll while the pointer is in the middle, and picks up again when it returns to the edge", () => {
    const el = scroller();
    const drag = createEdgeAutoScroll(el);
    drag.update(400);
    runFrame();
    expect(el.scrollTop).toBe(0);
    expect(frames).toEqual([]);
    drag.update(690);
    runFrame();
    expect(el.scrollTop).toBeGreaterThan(0);
  });

  it("stops scrolling when the pointer leaves the zone mid-way", () => {
    const el = scroller();
    const drag = createEdgeAutoScroll(el);
    drag.update(700);
    runFrame();
    drag.update(400);
    runFrame();
    const at = el.scrollTop;
    expect(frames).toEqual([]);
    expect(at).toBe(EDGE_MAX_STEP_PX);
  });
});
