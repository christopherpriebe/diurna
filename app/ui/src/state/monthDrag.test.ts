import { createRoot } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { GridDrop } from "./gridEdit";
import { type MonthDragSubject, TOUCH_HOLD_MS, createMonthDrag } from "./monthDrag";

const DATES = ["2026-10-12", "2026-10-13", "2026-10-14"];

/** A month grid of three 100 x 100 cells (Mon to Wed) at client x 0..300, y 0..100, and a chip in the middle one. */
function setup(options: { onDrop?: (drop: GridDrop) => Promise<unknown> | void } = {}) {
  const grid = document.createElement("div");
  DATES.forEach((date, i) => {
    const cell = document.createElement("div");
    cell.className = "mo-cell";
    cell.dataset.date = date;
    cell.getBoundingClientRect = () => ({ top: 0, bottom: 100, left: i * 100, right: i * 100 + 100, width: 100, height: 100, x: i * 100, y: 0, toJSON: () => ({}) });
    grid.append(cell);
  });
  const chip = document.createElement("button");
  grid.querySelectorAll(".mo-cell")[1]?.append(chip);
  document.body.append(grid);

  const onDrop = vi.fn(options.onDrop ?? (() => undefined));
  const dispose = { run: () => {} };
  const drag = createRoot((d) => {
    dispose.run = d;
    return createMonthDrag({ grid: () => grid, onDrop });
  });
  drag.guardTouch(grid);
  const subject: MonthDragSubject = { element: chip, itemId: "gym", date: "2026-10-13", title: "Gym", plan: { start: 960, duration: 60 } };
  const event = (type: string, x: number, y: number, extra: PointerEventInit = {}) =>
    new PointerEvent(type, { pointerId: 1, clientX: x, clientY: y, button: 0, buttons: 1, bubbles: true, cancelable: true, ...extra });
  const press = (x: number, y: number, extra: PointerEventInit = {}) => {
    const e = event("pointerdown", x, y, extra);
    chip.dispatchEvent(e);
    drag.press(e, subject);
  };
  const move = (x: number, y: number) => window.dispatchEvent(event("pointermove", x, y));
  const release = (x: number, y: number) => window.dispatchEvent(event("pointerup", x, y));
  return { drag, onDrop, press, move, release, grid, chip, event, dispose: dispose.run };
}

describe("createMonthDrag", () => {
  let rig: ReturnType<typeof setup>;
  afterEach(() => {
    rig.dispose();
    document.body.replaceChildren();
    vi.useRealTimers();
  });

  it("a press that moves less than 4px is a click and starts nothing", () => {
    rig = setup();
    rig.press(150, 50);
    rig.move(152, 52);
    expect(rig.drag.dragging()).toBeNull();
    expect(rig.drag.target()).toBeNull();
    rig.release(152, 52);
    expect(rig.onDrop).not.toHaveBeenCalled();
    expect(rig.drag.consumeClick()).toBe(false);
  });

  it("past 4px it is a drag: the cell under the pointer is the target", () => {
    rig = setup();
    rig.press(150, 50);
    rig.move(250, 50);
    expect(rig.drag.dragging()).toMatchObject({ key: "gym@2026-10-13", title: "Gym", plan: { start: 960, duration: 60 } });
    expect(rig.drag.target()).toBe("2026-10-14");
    rig.move(50, 50);
    expect(rig.drag.target()).toBe("2026-10-12");
    rig.move(160, 60); // back on its own cell: nothing to land on
    expect(rig.drag.target()).toBeNull();
    rig.move(250, 50);
    rig.move(450, 50); // outside every cell
    expect(rig.drag.target()).toBeNull();
    expect(rig.onDrop).not.toHaveBeenCalled(); // nothing is sent while the pointer is down
  });

  it("drops once, on release over another cell, with the days between and the start kept, and swallows the click", () => {
    rig = setup();
    rig.press(150, 50);
    rig.move(250, 50);
    rig.release(250, 50);
    expect(rig.onDrop).toHaveBeenCalledOnce();
    expect(rig.onDrop).toHaveBeenCalledWith({
      itemId: "gym",
      date: "2026-10-13",
      title: "Gym",
      kind: "move",
      plan: { start: 960, duration: 60 },
      outcome: { start: 960, duration: 60, dateShift: 1, changed: true },
    });
    expect(rig.drag.consumeClick()).toBe(true);
    expect(rig.drag.consumeClick()).toBe(false);
  });

  it("keeps the preview until the drop has been dealt with", async () => {
    let finish: () => void = () => {};
    rig = setup({ onDrop: () => new Promise<void>((resolve) => (finish = resolve)) });
    rig.press(150, 50);
    rig.move(250, 50);
    rig.release(250, 50);
    expect(rig.drag.dragging()).not.toBeNull();
    expect(rig.drag.target()).toBe("2026-10-14");
    finish();
    await Promise.resolve();
    await Promise.resolve();
    expect(rig.drag.dragging()).toBeNull();
    expect(rig.drag.target()).toBeNull();
  });

  it("does nothing, and says nothing, when released on its own cell or outside every cell, but still swallows the click", () => {
    rig = setup();
    rig.press(150, 50);
    rig.move(250, 50);
    rig.release(160, 60);
    expect(rig.onDrop).not.toHaveBeenCalled();
    expect(rig.drag.dragging()).toBeNull();
    expect(rig.drag.consumeClick()).toBe(true);

    rig.press(150, 50);
    rig.move(250, 50);
    rig.release(500, 500);
    expect(rig.onDrop).not.toHaveBeenCalled();
    expect(rig.drag.dragging()).toBeNull();
    expect(rig.drag.consumeClick()).toBe(true);
  });

  it("escape cancels: the preview goes, nothing is dropped, the app's own Escape does not hear it, the release's click is swallowed", () => {
    rig = setup();
    rig.press(150, 50);
    rig.move(250, 50);
    const escape = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
    const reached = vi.fn();
    document.addEventListener("keydown", reached);
    document.body.dispatchEvent(escape);
    document.removeEventListener("keydown", reached);
    expect(rig.drag.dragging()).toBeNull();
    expect(rig.drag.target()).toBeNull();
    expect(escape.defaultPrevented).toBe(true);
    expect(reached).not.toHaveBeenCalled();
    rig.move(50, 50); // moving on does not bring it back
    expect(rig.drag.dragging()).toBeNull();
    rig.release(50, 50);
    expect(rig.onDrop).not.toHaveBeenCalled();
    expect(rig.drag.consumeClick()).toBe(true);
  });

  describe("keys", () => {
    /** Send `key` to the page the way the app's own listener would hear it, and say whether that listener did. */
    const send = (key: string) => {
      const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true });
      const reached = vi.fn();
      document.addEventListener("keydown", reached);
      document.body.dispatchEvent(event);
      document.removeEventListener("keydown", reached);
      return { heard: reached.mock.calls.length > 0, prevented: event.defaultPrevented };
    };

    it("are all stopped while a drag is on, and after Escape until the release", () => {
      rig = setup();
      rig.press(150, 50);
      rig.move(250, 50);
      for (const key of ["ArrowRight", "Delete", "="]) expect(send(key)).toEqual({ heard: false, prevented: true });
      send("Escape");
      expect(send("ArrowLeft")).toEqual({ heard: false, prevented: true });
      rig.release(250, 50);
      expect(send("ArrowLeft")).toEqual({ heard: true, prevented: false });
    });

    it("are left alone while the press is not yet a drag", () => {
      rig = setup();
      rig.press(150, 50);
      expect(send("ArrowRight")).toEqual({ heard: true, prevented: false });
      rig.release(150, 50);
    });
  });

  it("a cancelled pointer ends the drag without a drop", () => {
    rig = setup();
    rig.press(150, 50);
    rig.move(250, 50);
    window.dispatchEvent(rig.event("pointercancel", 250, 50));
    expect(rig.drag.dragging()).toBeNull();
    rig.release(250, 50);
    expect(rig.onDrop).not.toHaveBeenCalled();
  });

  describe("a release that never arrives", () => {
    /** Send `key` to the page and say whether the app's own listener heard it. */
    const heard = (key: string) => {
      const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true });
      const reached = vi.fn();
      document.addEventListener("keydown", reached);
      document.body.dispatchEvent(event);
      document.removeEventListener("keydown", reached);
      return reached.mock.calls.length > 0;
    };

    it("a move with no button held ends the drag: the preview goes, nothing is dropped, keys are free again", () => {
      rig = setup();
      rig.press(150, 50);
      rig.move(250, 50);
      expect(rig.drag.dragging()).not.toBeNull();
      window.dispatchEvent(rig.event("pointermove", 250, 50, { buttons: 0 }));
      expect(rig.drag.dragging()).toBeNull();
      expect(rig.drag.target()).toBeNull();
      expect(heard("ArrowRight")).toBe(true);
      rig.move(50, 50);
      expect(rig.drag.dragging()).toBeNull(); // moving on does not start another drag
      rig.release(50, 50);
      expect(rig.onDrop).not.toHaveBeenCalled();
    });

    it("a move with no button held does not start a drag that has not begun", () => {
      rig = setup();
      rig.press(150, 50);
      window.dispatchEvent(rig.event("pointermove", 250, 50, { buttons: 0 }));
      expect(rig.drag.dragging()).toBeNull();
      expect(heard("ArrowRight")).toBe(true);
    });

    it("a move of a finger is not read by its buttons", () => {
      vi.useFakeTimers();
      rig = setup();
      rig.press(150, 50, { pointerType: "touch" });
      vi.advanceTimersByTime(TOUCH_HOLD_MS);
      window.dispatchEvent(rig.event("pointermove", 250, 50, { pointerType: "touch", buttons: 0 }));
      expect(rig.drag.dragging()).not.toBeNull();
      expect(rig.drag.target()).toBe("2026-10-14");
    });

    it("the pointer capture lost ends the drag", () => {
      rig = setup();
      rig.press(150, 50);
      rig.move(250, 50);
      rig.chip.dispatchEvent(rig.event("lostpointercapture", 250, 50));
      expect(rig.drag.dragging()).toBeNull();
      expect(heard("ArrowRight")).toBe(true);
      rig.release(250, 50);
      expect(rig.onDrop).not.toHaveBeenCalled();
    });

    it("the window losing focus ends the drag", () => {
      rig = setup();
      rig.press(150, 50);
      rig.move(250, 50);
      window.dispatchEvent(new Event("blur"));
      expect(rig.drag.dragging()).toBeNull();
      expect(rig.drag.target()).toBeNull();
      expect(heard("ArrowRight")).toBe(true);
      rig.release(250, 50);
      expect(rig.onDrop).not.toHaveBeenCalled();
    });
  });

  it("a drop that is refused clears the preview and leaves no unhandled rejection", async () => {
    rig = setup({ onDrop: () => Promise.reject(new Error("refused")) });
    rig.press(150, 50);
    rig.move(250, 50);
    rig.release(250, 50);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(rig.drag.dragging()).toBeNull();
    expect(rig.drag.target()).toBeNull();
  });

  it("the component going away mid-drag takes the keys and the release back", () => {
    rig = setup();
    rig.press(150, 50);
    rig.move(250, 50);
    rig.dispose();
    const event = new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true, cancelable: true });
    const reached = vi.fn();
    document.addEventListener("keydown", reached);
    document.body.dispatchEvent(event);
    document.removeEventListener("keydown", reached);
    expect(reached).toHaveBeenCalled();
    expect(event.defaultPrevented).toBe(false);
    rig.release(250, 50);
    expect(rig.onDrop).not.toHaveBeenCalled();
  });

  it("only listens to the primary button and to the pointer that pressed", () => {
    rig = setup();
    rig.press(150, 50, { button: 2 });
    rig.move(250, 50);
    expect(rig.drag.dragging()).toBeNull();
    rig.press(150, 50);
    window.dispatchEvent(rig.event("pointermove", 250, 50, { pointerId: 2 }));
    expect(rig.drag.dragging()).toBeNull();
    rig.release(150, 50);
  });

  describe("touch", () => {
    it("a finger that moves before the hold is a scroll and is left alone", () => {
      vi.useFakeTimers();
      rig = setup();
      rig.press(150, 50, { pointerType: "touch" });
      rig.move(150, 80);
      vi.advanceTimersByTime(TOUCH_HOLD_MS + 50);
      rig.move(250, 80);
      expect(rig.drag.dragging()).toBeNull();
    });

    it("picks up nothing before the hold, and picks the chip up after it", () => {
      vi.useFakeTimers();
      rig = setup();
      rig.press(150, 50, { pointerType: "touch" });
      vi.advanceTimersByTime(TOUCH_HOLD_MS - 1);
      expect(rig.drag.dragging()).toBeNull();
      vi.advanceTimersByTime(1);
      expect(rig.drag.dragging()).not.toBeNull();
      rig.move(250, 50);
      rig.release(250, 50);
      expect(rig.onDrop.mock.calls[0]?.[0]).toMatchObject({ outcome: { dateShift: 1 } });
    });

    it("keeps the page from scrolling under a picked-up chip, and only then", () => {
      vi.useFakeTimers();
      const added = vi.spyOn(HTMLElement.prototype, "addEventListener");
      rig = setup();
      const guard = added.mock.calls.filter(([type]) => type === "touchmove");
      expect(guard).toHaveLength(1);
      expect(guard[0]?.[2]).toMatchObject({ passive: false });
      added.mockRestore();
      rig.press(150, 50, { pointerType: "touch" });
      const early = new Event("touchmove", { bubbles: true, cancelable: true });
      rig.chip.dispatchEvent(early);
      expect(early.defaultPrevented).toBe(false);
      vi.advanceTimersByTime(TOUCH_HOLD_MS);
      const held = new Event("touchmove", { bubbles: true, cancelable: true });
      rig.chip.dispatchEvent(held);
      expect(held.defaultPrevented).toBe(true);
      rig.release(150, 50);
      const after = new Event("touchmove", { bubbles: true, cancelable: true });
      rig.chip.dispatchEvent(after);
      expect(after.defaultPrevented).toBe(false);
    });

    it("does not open the browser's context menu on the long press", () => {
      vi.useFakeTimers();
      rig = setup();
      rig.press(150, 50, { pointerType: "touch" });
      const menu = new Event("contextmenu", { bubbles: true, cancelable: true });
      window.dispatchEvent(menu);
      expect(menu.defaultPrevented).toBe(true);
    });
  });
});
