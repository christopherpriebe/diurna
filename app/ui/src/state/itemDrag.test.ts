import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createRoot, createSignal } from "solid-js";
import { EDGE_MAX_STEP_PX } from "../lib/layout";
import type { GridDrop } from "./gridEdit";
import type { SlotSelection } from "../lib/itemDrag";
import { type DragSubject, TOUCH_HOLD_MS, createItemDrag } from "./itemDrag";

/** Pixels per hour. */
const H = 36;
const DATES = ["2026-10-12", "2026-10-13", "2026-10-14"];

/** A scroll container with three 100px columns (Mon to Wed) at client x 0..300, y 100..700, and a box in the middle one. */
function setup(
  options: { onDrop?: (drop: GridDrop) => Promise<unknown> | void; window?: { start: number; end: number; hourPx: number }; hourPx?: () => number } = {},
) {
  const scroller = document.createElement("div");
  let top = 0;
  Object.defineProperty(scroller, "scrollTop", {
    get: () => top,
    set: (v: number) => {
      top = Math.min(1000, Math.max(0, v));
    },
  });
  scroller.getBoundingClientRect = () => ({ top: 100, bottom: 700, left: 0, right: 300, width: 300, height: 600, x: 0, y: 100, toJSON: () => ({}) });
  DATES.forEach((date, i) => {
    const col = document.createElement("div");
    col.className = "wk-col";
    col.dataset.date = date;
    col.getBoundingClientRect = () => ({ top: 100, bottom: 1000, left: i * 100, right: i * 100 + 100, width: 100, height: 900, x: i * 100, y: 100, toJSON: () => ({}) });
    scroller.append(col);
  });
  const box = document.createElement("button");
  const handle = document.createElement("span");
  handle.className = "wk-resize";
  const topHandle = document.createElement("span");
  topHandle.className = "wk-resize-top";
  box.append(topHandle, handle);
  scroller.querySelectorAll(".wk-col")[1]?.append(box);
  document.body.append(scroller);

  const onDrop = vi.fn(options.onDrop ?? (() => undefined));
  const onCreate = vi.fn<(slot: SlotSelection) => void>();
  const dispose = { run: () => {} };
  const drag = createRoot((d) => {
    dispose.run = d;
    return createItemDrag({ scroller: () => scroller, hourPx: options.hourPx ?? (() => H), window: options.window && (() => options.window as never), onDrop, onCreate });
  });
  drag.guardTouch(scroller);
  const subject: DragSubject = {
    element: box,
    itemId: "dw",
    date: "2026-10-13",
    title: "Deep work",
    columnDate: "2026-10-13",
    plan: { start: 540, duration: 120 },
    top: 540 * (H / 60),
    height: 72,
    lane: { left: "4px", width: "92px" },
  };
  const event = (type: string, x: number, y: number, extra: PointerEventInit = {}) =>
    new PointerEvent(type, { pointerId: 1, clientX: x, clientY: y, button: 0, buttons: 1, bubbles: true, cancelable: true, ...extra });
  const press = (x: number, y: number, extra: PointerEventInit & { target?: Element } = {}) => {
    const { target, ...init } = extra;
    const e = event("pointerdown", x, y, init);
    (target ?? box).dispatchEvent(e);
    drag.press(e, subject);
  };
  /** Press the empty part of the middle column (Tue 13th) at `minute`, 0.6px per minute from its top at client y 100. */
  const pressSlot = (minute: number, extra: PointerEventInit = {}) => {
    const column = scroller.querySelectorAll<HTMLElement>(".wk-col")[1] as HTMLElement;
    const e = event("pointerdown", 150, 100 + (minute * H) / 60, extra);
    column.dispatchEvent(e);
    drag.pressSlot(e, { element: column, date: "2026-10-13", anchor: minute });
  };
  /** Client y of a minute of the middle column. */
  const yOf = (minute: number) => 100 + (minute * H) / 60;
  const move = (x: number, y: number) => window.dispatchEvent(event("pointermove", x, y));
  const release = (x: number, y: number) => window.dispatchEvent(event("pointerup", x, y));
  return { drag, onDrop, onCreate, pressSlot, yOf, press, move, release, scroller, box, handle, topHandle, subject, event, dispose: dispose.run };
}

describe("createItemDrag", () => {
  let rig: ReturnType<typeof setup>;
  afterEach(() => {
    rig.dispose();
    document.body.replaceChildren();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("click_threshold: a press that moves less than 4px is a click and starts nothing", () => {
    rig = setup();
    rig.press(150, 400);
    rig.move(152, 402);
    expect(rig.drag.active()).toBeNull();
    rig.release(152, 402);
    expect(rig.onDrop).not.toHaveBeenCalled();
    expect(rig.drag.consumeClick()).toBe(false);
  });

  it("starts at 4px and shows where the box would land, with its day", () => {
    rig = setup();
    rig.press(150, 400);
    rig.move(150, 400 + 9);
    const view = rig.drag.active();
    expect(view?.kind).toBe("move");
    expect(view?.outcome).toMatchObject({ start: 555, duration: 120, dateShift: 0, changed: true });
    expect(view?.top).toBe(rig.subject.top + 9);
    expect(view?.height).toBe(72);
    expect(view?.targetDate).toBe("2026-10-13");
    expect(rig.onDrop).not.toHaveBeenCalled(); // nothing is sent while the pointer is down
  });

  it("moves into another column: the day changes with the column under the pointer", () => {
    rig = setup();
    rig.press(150, 400);
    rig.move(250, 400);
    expect(rig.drag.active()).toMatchObject({ targetDate: "2026-10-14", newDate: "2026-10-14" });
    expect(rig.drag.active()?.outcome).toMatchObject({ start: 540, dateShift: 1, changed: true });
    rig.move(50, 400);
    expect(rig.drag.active()).toMatchObject({ targetDate: "2026-10-12", newDate: "2026-10-12" });
    expect(rig.drag.active()?.outcome.dateShift).toBe(-1);
  });

  it("drops once, on release, with what changed, and swallows the click that follows", async () => {
    rig = setup();
    rig.press(150, 400);
    rig.move(150, 418);
    rig.release(150, 418);
    expect(rig.onDrop).toHaveBeenCalledOnce();
    expect(rig.onDrop).toHaveBeenCalledWith({
      itemId: "dw",
      date: "2026-10-13",
      title: "Deep work",
      kind: "move",
      plan: { start: 540, duration: 120 },
      outcome: { start: 570, duration: 120, dateShift: 0, changed: true },
    });
    expect(rig.drag.consumeClick()).toBe(true);
    expect(rig.drag.consumeClick()).toBe(false);
  });

  it("keeps the preview until the drop has been dealt with", async () => {
    let finish: () => void = () => {};
    rig = setup({ onDrop: () => new Promise<void>((resolve) => (finish = resolve)) });
    rig.press(150, 400);
    rig.move(150, 418);
    rig.release(150, 418);
    expect(rig.drag.active()?.settling).toBe(true);
    finish();
    await Promise.resolve();
    await Promise.resolve();
    expect(rig.drag.active()).toBeNull();
  });

  it("does nothing on a drop at the original place", () => {
    rig = setup();
    rig.press(150, 400);
    rig.move(150, 430);
    rig.move(151, 401);
    rig.release(151, 401);
    expect(rig.onDrop).not.toHaveBeenCalled();
    expect(rig.drag.active()).toBeNull();
    expect(rig.drag.consumeClick()).toBe(true); // it was a drag, so its click is not a selection
  });

  it("resizes when the handle is pressed: the same start and day, a new end", () => {
    rig = setup();
    rig.press(150, 400, { target: rig.handle });
    rig.move(250, 418); // the column under the pointer does not matter
    const view = rig.drag.active();
    expect(view?.kind).toBe("resize");
    expect(view?.targetDate).toBe("2026-10-13");
    expect(view?.outcome).toMatchObject({ start: 540, duration: 150, dateShift: 0 });
    expect(view?.top).toBe(rig.subject.top);
    expect(view?.height).toBe(72 + 18);
    rig.release(250, 418);
    expect(rig.onDrop.mock.calls[0]?.[0]).toMatchObject({ kind: "resize", outcome: { duration: 150 } });
  });

  it("keeps a resize at 15 minutes and the preview box at least as tall as a box can be", () => {
    rig = setup();
    rig.press(150, 400, { target: rig.handle });
    rig.move(150, -2000);
    expect(rig.drag.active()?.outcome.duration).toBe(15);
    expect(rig.drag.active()?.height).toBeGreaterThanOrEqual(14);
  });

  describe("resizing from the top edge", () => {
    it("moves the start and keeps the end: a new start and length, the same day, the bottom of the box where it was", () => {
      rig = setup();
      rig.press(150, 400, { target: rig.topHandle });
      rig.move(250, 400 - 18); // the column under the pointer does not matter
      const view = rig.drag.active();
      expect(view?.kind).toBe("resize-start");
      expect(view?.targetDate).toBe("2026-10-13");
      expect(view?.newDate).toBe("2026-10-13");
      expect(view?.outcome).toMatchObject({ start: 510, duration: 150, dateShift: 0, changed: true });
      expect(view?.top).toBe(rig.subject.top - 18);
      expect(view?.height).toBe(72 + 18);
      expect((view?.top ?? 0) + (view?.height ?? 0)).toBe(rig.subject.top + rig.subject.height);
      expect(rig.onDrop).not.toHaveBeenCalled();
      rig.release(250, 400 - 18);
      expect(rig.onDrop).toHaveBeenCalledOnce();
      expect(rig.onDrop.mock.calls[0]?.[0]).toEqual({
        itemId: "dw",
        date: "2026-10-13",
        title: "Deep work",
        kind: "resize-start",
        plan: { start: 540, duration: 120 },
        outcome: { start: 510, duration: 150, dateShift: 0, changed: true },
      });
      expect(rig.drag.consumeClick()).toBe(true);
    });

    it("shortens from the top, keeping the preview's bottom edge fixed", () => {
      rig = setup();
      rig.press(150, 400, { target: rig.topHandle });
      rig.move(150, 400 + 18);
      expect(rig.drag.active()?.outcome).toMatchObject({ start: 570, duration: 90 });
      expect(rig.drag.active()?.top).toBe(rig.subject.top + 18);
      expect(rig.drag.active()?.height).toBe(72 - 18);
    });

    it("stops at 15 minutes and keeps the preview box as tall as a box can be, still ending where the item ends", () => {
      rig = setup();
      rig.press(150, 400, { target: rig.topHandle });
      rig.move(150, 400 + 2000);
      const view = rig.drag.active();
      expect(view?.outcome).toMatchObject({ start: 645, duration: 15 });
      expect(view?.height).toBeGreaterThanOrEqual(14);
      expect((view?.top ?? 0) + (view?.height ?? 0)).toBe(rig.subject.top + rig.subject.height);
    });

    it("keeps the start inside the drawn hours and at midnight", () => {
      rig = setup({ window: { start: 360, end: 1320, hourPx: H } });
      rig.press(150, 400, { target: rig.topHandle });
      rig.move(150, 400 - 40 * H);
      expect(rig.drag.active()?.outcome).toMatchObject({ start: 360, duration: 300 });
      rig.release(150, 400 - 40 * H);
      expect(rig.onDrop.mock.calls[0]?.[0].outcome).toMatchObject({ start: 360, duration: 300 });
    });

    it("does nothing on a drop back at the original start", () => {
      rig = setup();
      rig.press(150, 400, { target: rig.topHandle });
      rig.move(150, 430);
      rig.move(151, 401);
      rig.release(151, 401);
      expect(rig.onDrop).not.toHaveBeenCalled();
      expect(rig.drag.active()).toBeNull();
      expect(rig.drag.consumeClick()).toBe(true);
    });

    it("escape cancels it: nothing is dropped, the app's own Escape does not hear it, the release's click is swallowed", () => {
      rig = setup();
      rig.press(150, 400, { target: rig.topHandle });
      rig.move(150, 370);
      const escape = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
      const reached = vi.fn();
      document.addEventListener("keydown", reached);
      document.body.dispatchEvent(escape);
      document.removeEventListener("keydown", reached);
      expect(rig.drag.active()).toBeNull();
      expect(reached).not.toHaveBeenCalled();
      rig.release(150, 370);
      expect(rig.onDrop).not.toHaveBeenCalled();
      expect(rig.drag.consumeClick()).toBe(true);
    });

    it("takes every other key while it is on, so no shortcut acts under the pointer", () => {
      rig = setup();
      rig.press(150, 400, { target: rig.topHandle });
      rig.move(150, 370);
      for (const key of ["=", "ArrowRight", "Delete", "s"]) {
        const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true });
        const reached = vi.fn();
        document.addEventListener("keydown", reached);
        document.body.dispatchEvent(event);
        document.removeEventListener("keydown", reached);
        expect(reached, key).not.toHaveBeenCalled();
        expect(event.defaultPrevented).toBe(true);
      }
      expect(rig.drag.active()?.kind).toBe("resize-start");
    });

    it("follows the scroll: the grid scrolling under a held pointer moves the start with it", () => {
      rig = setup();
      rig.press(150, 400, { target: rig.topHandle });
      rig.move(150, 420);
      rig.scroller.scrollTop = 36; // an hour
      rig.move(150, 420);
      expect(rig.drag.active()?.outcome).toMatchObject({ start: 630, duration: 30 }); // 20px of pointer and 36px of scroll: 93 minutes, snapped
    });

    it("is cancelled by a change of zoom, like the other drags", () => {
      const [hourPx, setHourPx] = createSignal(H);
      rig = setup({ hourPx });
      rig.press(150, 400, { target: rig.topHandle });
      rig.move(150, 370);
      setHourPx(48);
      expect(rig.drag.active()).toBeNull();
      rig.release(150, 370);
      expect(rig.onDrop).not.toHaveBeenCalled();
    });

    it("picks the box up by a finger held still on the top handle, and then it drags", () => {
      vi.useFakeTimers();
      rig = setup();
      rig.press(150, 400, { target: rig.topHandle, pointerType: "touch" });
      vi.advanceTimersByTime(TOUCH_HOLD_MS);
      rig.move(150, 400 - 18);
      expect(rig.drag.active()?.outcome).toMatchObject({ start: 510, duration: 150 });
      rig.release(150, 400 - 18);
      expect(rig.onDrop.mock.calls[0]?.[0]).toMatchObject({ kind: "resize-start" });
    });
  });

  it("escape_cancels: the preview goes, nothing is dropped, and the release's click is swallowed", () => {
    rig = setup();
    rig.press(150, 400);
    rig.move(150, 430);
    const escape = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
    const reached = vi.fn();
    document.addEventListener("keydown", reached);
    document.body.dispatchEvent(escape);
    document.removeEventListener("keydown", reached);
    expect(rig.drag.active()).toBeNull();
    expect(escape.defaultPrevented).toBe(true);
    expect(reached).not.toHaveBeenCalled(); // the app's own Escape (close the panel) does not hear it
    rig.move(150, 500); // further movement does not bring it back
    expect(rig.drag.active()).toBeNull();
    rig.release(150, 500);
    expect(rig.onDrop).not.toHaveBeenCalled();
    expect(rig.drag.consumeClick()).toBe(true);
  });

  describe("keys while a drag is on", () => {
    /** Send `key` to the page the way the app's own listener would hear it, and say whether that listener did. */
    const send = (key: string) => {
      const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true });
      const reached = vi.fn();
      document.addEventListener("keydown", reached);
      document.body.dispatchEvent(event);
      document.removeEventListener("keydown", reached);
      return { event, heard: reached.mock.calls.length > 0 };
    };

    it.each(["=", "-", "0", "ArrowRight", "ArrowLeft", "Delete", "Backspace", "s", "w", "z"])("stops %s before the app's shortcuts and prevents its default", (key) => {
      rig = setup();
      rig.press(150, 400);
      rig.move(150, 430);
      const { event, heard } = send(key);
      expect(heard).toBe(false);
      expect(event.defaultPrevented).toBe(true);
      expect(rig.drag.active()).not.toBeNull(); // it is not a cancel
    });

    it("stops the keys of a drag on an empty slot too", () => {
      rig = setup();
      rig.pressSlot(547);
      rig.move(150, rig.yOf(547) + 36);
      expect(send("ArrowRight").heard).toBe(false);
      expect(rig.drag.creating()).not.toBeNull();
    });

    it("keeps stopping them after Escape, until the pointer is released (Escape itself no longer reaches the app)", () => {
      rig = setup();
      rig.press(150, 400);
      rig.move(150, 430);
      expect(send("Escape").heard).toBe(false);
      expect(rig.drag.active()).toBeNull();
      expect(send("Delete").heard).toBe(false);
      expect(send("Escape").heard).toBe(false); // it must not close the panel behind a cancelled drag
      rig.release(150, 430);
      expect(send("Delete").heard).toBe(true);
    });

    it("leaves the keys alone while the press is not a drag yet, and after the drop", () => {
      rig = setup();
      rig.press(150, 400);
      expect(send("ArrowRight").heard).toBe(true);
      rig.move(150, 430);
      rig.release(150, 430);
      expect(send("ArrowRight").heard).toBe(true);
    });
  });

  it("cancels the drag when the grid's zoom changes under the pointer, and the release does not drop", () => {
    const [hourPx, setHourPx] = createSignal(H);
    rig = setup({ hourPx });
    rig.press(150, 400);
    rig.move(150, 430);
    expect(rig.drag.active()).not.toBeNull();
    setHourPx(48);
    expect(rig.drag.active()).toBeNull();
    rig.move(150, 500);
    expect(rig.drag.active()).toBeNull();
    rig.release(150, 500);
    expect(rig.onDrop).not.toHaveBeenCalled();
    expect(rig.drag.consumeClick()).toBe(true);
  });

  it("keeps a move inside the drawn hours: past the top or the bottom it stops at the first hour and the last quarter", () => {
    rig = setup({ window: { start: 360, end: 1320, hourPx: H } });
    rig.press(150, 400);
    rig.move(150, 400 - 40 * H);
    expect(rig.drag.active()?.outcome.start).toBe(360);
    rig.move(150, 400 + 40 * H);
    expect(rig.drag.active()?.outcome.start).toBe(1305);
    expect(rig.drag.active()?.top).toBe(1305 * (H / 60));
  });

  it("keeps a resize's end inside the drawn hours", () => {
    rig = setup({ window: { start: 360, end: 1320, hourPx: H } });
    rig.press(150, 400, { target: rig.handle });
    rig.move(150, 400 + 40 * H);
    expect(rig.drag.active()?.outcome).toMatchObject({ start: 540, duration: 1320 - 540 });
  });

  it("a sideways-only drag keeps the start of an item that is off the quarter hours", () => {
    rig = setup();
    rig.subject.plan = { start: 550, duration: 60 };
    rig.press(150, 400);
    rig.move(250, 402); // another day, 3.3 minutes down
    expect(rig.drag.active()?.outcome).toMatchObject({ start: 550, dateShift: 1, changed: true });
  });

  it("does not take the escape of a press that is not a drag yet", () => {
    rig = setup();
    rig.press(150, 400);
    const escape = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
    document.body.dispatchEvent(escape);
    expect(escape.defaultPrevented).toBe(false);
  });

  it("only listens to the pointer that pressed, and to the primary button", () => {
    rig = setup();
    rig.press(150, 400, { button: 2 });
    rig.move(150, 430);
    expect(rig.drag.active()).toBeNull();
    rig.press(150, 400);
    window.dispatchEvent(rig.event("pointermove", 150, 460, { pointerId: 2 }));
    expect(rig.drag.active()).toBeNull();
  });

  it("a cancelled pointer ends the drag without a drop", () => {
    rig = setup();
    rig.press(150, 400);
    rig.move(150, 430);
    window.dispatchEvent(rig.event("pointercancel", 150, 430));
    expect(rig.drag.active()).toBeNull();
    rig.release(150, 430);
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
      rig.press(150, 400);
      rig.move(150, 430);
      expect(rig.drag.active()).not.toBeNull();
      window.dispatchEvent(rig.event("pointermove", 150, 460, { buttons: 0 }));
      expect(rig.drag.active()).toBeNull();
      expect(heard("ArrowRight")).toBe(true);
      rig.move(150, 500);
      expect(rig.drag.active()).toBeNull();
      rig.release(150, 500);
      expect(rig.onDrop).not.toHaveBeenCalled();
    });

    it("a move with no button held does not start a drag that has not begun", () => {
      rig = setup();
      rig.press(150, 400);
      window.dispatchEvent(rig.event("pointermove", 150, 460, { buttons: 0 }));
      expect(rig.drag.active()).toBeNull();
      expect(heard("ArrowRight")).toBe(true);
    });

    it("ends the selection of a range the same way", () => {
      rig = setup();
      rig.pressSlot(540);
      rig.move(150, rig.yOf(600));
      expect(rig.drag.creating()).not.toBeNull();
      window.dispatchEvent(rig.event("pointermove", 150, rig.yOf(660), { buttons: 0 }));
      expect(rig.drag.creating()).toBeNull();
      expect(heard("ArrowRight")).toBe(true);
      rig.release(150, rig.yOf(660));
      expect(rig.onCreate).not.toHaveBeenCalled();
    });

    it("a move of a finger is not read by its buttons", () => {
      vi.useFakeTimers();
      rig = setup();
      rig.press(150, 400, { pointerType: "touch" });
      vi.advanceTimersByTime(TOUCH_HOLD_MS);
      window.dispatchEvent(rig.event("pointermove", 150, 460, { pointerType: "touch", buttons: 0 }));
      expect(rig.drag.active()).not.toBeNull();
    });

    it("the pointer capture lost ends the drag", () => {
      rig = setup();
      rig.press(150, 400);
      rig.move(150, 430);
      rig.box.dispatchEvent(rig.event("lostpointercapture", 150, 430));
      expect(rig.drag.active()).toBeNull();
      expect(heard("ArrowRight")).toBe(true);
      rig.release(150, 430);
      expect(rig.onDrop).not.toHaveBeenCalled();
    });

    it("the window losing focus ends the drag", () => {
      rig = setup();
      rig.press(150, 400);
      rig.move(150, 430);
      window.dispatchEvent(new Event("blur"));
      expect(rig.drag.active()).toBeNull();
      expect(heard("ArrowRight")).toBe(true);
      rig.release(150, 430);
      expect(rig.onDrop).not.toHaveBeenCalled();
    });
  });

  it("a drop that is refused clears the preview and leaves no unhandled rejection", async () => {
    rig = setup({ onDrop: () => Promise.reject(new Error("refused")) });
    rig.press(150, 400);
    rig.move(150, 430);
    rig.release(150, 430);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(rig.drag.active()).toBeNull();
  });

  it("the component going away mid-drag takes the keys and the release back", () => {
    rig = setup();
    rig.press(150, 400);
    rig.move(150, 430);
    rig.dispose();
    const event = new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true, cancelable: true });
    const reached = vi.fn();
    document.addEventListener("keydown", reached);
    document.body.dispatchEvent(event);
    document.removeEventListener("keydown", reached);
    expect(reached).toHaveBeenCalled();
    expect(event.defaultPrevented).toBe(false);
    rig.release(150, 430);
    expect(rig.onDrop).not.toHaveBeenCalled();
  });

  it("follows the scroll: the grid scrolling under a held pointer moves the box with it", () => {
    rig = setup();
    rig.press(150, 400);
    rig.move(150, 420);
    rig.scroller.scrollTop = 36; // an hour
    rig.move(150, 420);
    expect(rig.drag.active()?.outcome.start).toBe(630); // 20px of pointer and 36px of scroll: 93 minutes, snapped
  });

  describe("edge auto-scroll", () => {
    let frames: FrameRequestCallback[];
    beforeEach(() => {
      frames = [];
      vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => frames.push(cb));
      vi.stubGlobal("cancelAnimationFrame", () => {
        frames = [];
      });
    });

    it("scrolls the grid while the pointer is held at its bottom edge, and the preview follows", () => {
      rig = setup();
      rig.press(150, 400);
      rig.move(150, 700);
      const before = rig.drag.active()?.outcome.start ?? 0;
      frames.shift()?.(0);
      expect(rig.scroller.scrollTop).toBe(EDGE_MAX_STEP_PX);
      expect(rig.drag.active()?.outcome.start).toBeGreaterThan(before);
    });

    it("stops scrolling when the pointer is released", () => {
      rig = setup();
      rig.press(150, 400);
      rig.move(150, 700);
      rig.release(150, 700);
      expect(frames).toEqual([]);
    });
  });

  describe("touch", () => {
    it("a finger that moves before the hold is a scroll and is left alone", () => {
      vi.useFakeTimers();
      rig = setup();
      rig.press(150, 400, { pointerType: "touch" });
      rig.move(150, 430);
      vi.advanceTimersByTime(TOUCH_HOLD_MS + 50);
      rig.move(150, 460);
      expect(rig.drag.active()).toBeNull();
    });

    it("a finger held still picks the box up, and then it drags", () => {
      vi.useFakeTimers();
      rig = setup();
      rig.press(150, 400, { pointerType: "touch" });
      expect(rig.drag.active()).toBeNull();
      vi.advanceTimersByTime(TOUCH_HOLD_MS);
      expect(rig.drag.active()).not.toBeNull();
      rig.move(150, 418);
      rig.release(150, 418);
      expect(rig.onDrop.mock.calls[0]?.[0]).toMatchObject({ outcome: { start: 570 } });
    });

    it("keeps the page from scrolling under a picked-up box", () => {
      vi.useFakeTimers();
      rig = setup();
      rig.press(150, 400, { pointerType: "touch" });
      const early = new Event("touchmove", { bubbles: true, cancelable: true });
      rig.box.dispatchEvent(early);
      expect(early.defaultPrevented).toBe(false);
      vi.advanceTimersByTime(TOUCH_HOLD_MS);
      const held = new Event("touchmove", { bubbles: true, cancelable: true });
      rig.box.dispatchEvent(held);
      expect(held.defaultPrevented).toBe(true);
    });

    it("holds the page with a listener on the scroll container that was there before the press (a browser decides at touchstart)", () => {
      vi.useFakeTimers();
      const added = vi.spyOn(HTMLElement.prototype, "addEventListener");
      rig = setup();
      const guard = added.mock.calls.filter(([type]) => type === "touchmove");
      expect(guard).toHaveLength(1);
      expect(guard[0]?.[2]).toMatchObject({ passive: false });
      expect(added.mock.contexts[added.mock.calls.findIndex(([type]) => type === "touchmove")]).toBe(rig.scroller);
      rig.press(150, 400, { pointerType: "touch" });
      vi.advanceTimersByTime(TOUCH_HOLD_MS);
      // The press added no touchmove listener of its own, on the window or anywhere else.
      expect(added.mock.calls.filter(([type]) => type === "touchmove")).toHaveLength(1);
      added.mockRestore();
    });

    it("lets a touchmove through when nothing is picked up, and for a mouse drag", () => {
      rig = setup();
      const idle = new Event("touchmove", { bubbles: true, cancelable: true });
      rig.box.dispatchEvent(idle);
      expect(idle.defaultPrevented).toBe(false);
      rig.press(150, 400); // a mouse
      rig.move(150, 430);
      const other = new Event("touchmove", { bubbles: true, cancelable: true });
      rig.box.dispatchEvent(other);
      expect(other.defaultPrevented).toBe(false);
    });

    it("stops holding the page when the grid goes away", () => {
      vi.useFakeTimers();
      rig = setup();
      rig.press(150, 400, { pointerType: "touch" });
      vi.advanceTimersByTime(TOUCH_HOLD_MS);
      rig.dispose();
      const held = new Event("touchmove", { bubbles: true, cancelable: true });
      rig.box.dispatchEvent(held);
      expect(held.defaultPrevented).toBe(false);
    });

    it("a release before the hold is a click", () => {
      vi.useFakeTimers();
      rig = setup();
      rig.press(150, 400, { pointerType: "touch" });
      rig.release(150, 400);
      vi.advanceTimersByTime(TOUCH_HOLD_MS * 2);
      expect(rig.drag.active()).toBeNull();
      expect(rig.drag.consumeClick()).toBe(false);
    });
  });
});

describe("createItemDrag: a drag on an empty slot selects a range (pressSlot)", () => {
  let rig: ReturnType<typeof setup>;
  afterEach(() => {
    rig.dispose();
    document.body.replaceChildren();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("a press that moves less than 4px is a click: nothing is selected and the click goes on to the column", () => {
    rig = setup();
    rig.pressSlot(547);
    rig.move(152, rig.yOf(547) + 2);
    expect(rig.drag.creating()).toBeNull();
    rig.release(152, rig.yOf(547) + 2);
    expect(rig.onCreate).not.toHaveBeenCalled();
    expect(rig.drag.consumeClick()).toBe(false);
  });

  it("from 4px on shows the range from the press's quarter hour to the pointer's, in the pressed column", () => {
    rig = setup();
    rig.pressSlot(547);
    rig.move(150, rig.yOf(547) + 9); // 15 minutes lower: 9:07 + 15 = 9:22, the quarter 9:15
    expect(rig.drag.creating()).toEqual({ date: "2026-10-13", start: 540, end: 555 });
    expect(rig.drag.active()).toBeNull(); // no item is being moved
    expect(rig.onCreate).not.toHaveBeenCalled(); // nothing is reported while the pointer is down
  });

  it("stays in the pressed day when the pointer moves over another column", () => {
    rig = setup();
    rig.pressSlot(547);
    rig.move(250, rig.yOf(547) + 36);
    expect(rig.drag.creating()).toMatchObject({ date: "2026-10-13", start: 540, end: 600 });
    rig.move(50, rig.yOf(547) + 36);
    expect(rig.drag.creating()).toMatchObject({ date: "2026-10-13", start: 540, end: 600 });
  });

  it("works upward: the start is the pointer's quarter", () => {
    rig = setup();
    rig.pressSlot(547);
    rig.move(150, rig.yOf(547) - 36);
    expect(rig.drag.creating()).toMatchObject({ start: 480, end: 540 });
  });

  it("reports the range once, on release, and swallows the click that follows", () => {
    rig = setup();
    rig.pressSlot(547);
    rig.move(150, rig.yOf(547) + 36);
    rig.release(150, rig.yOf(547) + 36);
    expect(rig.onCreate).toHaveBeenCalledOnce();
    expect(rig.onCreate).toHaveBeenCalledWith({ date: "2026-10-13", start: 540, end: 600 });
    expect(rig.drag.creating()).toBeNull(); // the app keeps the selection from here on
    expect(rig.drag.consumeClick()).toBe(true);
    expect(rig.drag.consumeClick()).toBe(false);
  });

  it("keeps the range within the drawn hours", () => {
    rig = setup({ window: { start: 360, end: 1500, hourPx: H } });
    rig.pressSlot(400);
    rig.move(150, rig.yOf(400) - 10 * H);
    expect(rig.drag.creating()).toMatchObject({ start: 360, end: 405 });
  });

  it("escape cancels: nothing is selected or reported, the app's own Escape does not hear it, and the click is swallowed", () => {
    rig = setup();
    rig.pressSlot(547);
    rig.move(150, rig.yOf(547) + 36);
    const escape = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
    const reached = vi.fn();
    document.addEventListener("keydown", reached);
    document.body.dispatchEvent(escape);
    document.removeEventListener("keydown", reached);
    expect(rig.drag.creating()).toBeNull();
    expect(escape.defaultPrevented).toBe(true);
    expect(reached).not.toHaveBeenCalled();
    rig.move(150, rig.yOf(547) + 90);
    expect(rig.drag.creating()).toBeNull();
    rig.release(150, rig.yOf(547) + 90);
    expect(rig.onCreate).not.toHaveBeenCalled();
    expect(rig.drag.consumeClick()).toBe(true);
  });

  it("a cancelled pointer ends it without a range", () => {
    rig = setup();
    rig.pressSlot(547);
    rig.move(150, rig.yOf(547) + 36);
    window.dispatchEvent(rig.event("pointercancel", 150, rig.yOf(547) + 36));
    expect(rig.drag.creating()).toBeNull();
    rig.release(150, rig.yOf(547) + 36);
    expect(rig.onCreate).not.toHaveBeenCalled();
  });

  it("follows the scroll: the grid moving under a held pointer lengthens the range", () => {
    rig = setup();
    rig.pressSlot(547);
    rig.move(150, rig.yOf(547) + 9);
    rig.scroller.scrollTop = 36; // an hour
    rig.move(150, rig.yOf(547) + 9);
    expect(rig.drag.creating()).toMatchObject({ start: 540, end: 615 });
  });

  it("only the primary button starts it, and only one gesture at a time", () => {
    rig = setup();
    rig.pressSlot(547, { button: 2 });
    rig.move(150, rig.yOf(547) + 36);
    expect(rig.drag.creating()).toBeNull();
    rig.pressSlot(547);
    rig.pressSlot(900); // a second press while one is on is ignored
    rig.move(150, rig.yOf(547) + 36);
    expect(rig.drag.creating()).toMatchObject({ start: 540 });
  });

  it("an item drag in progress is not interrupted by a press on a slot, and the other way round", async () => {
    rig = setup();
    rig.press(150, 400);
    rig.move(150, 430);
    rig.pressSlot(100);
    rig.release(150, 430);
    expect(rig.onCreate).not.toHaveBeenCalled();
    await Promise.resolve(); // the item drag settles
    await Promise.resolve();
    rig.pressSlot(547);
    rig.move(150, rig.yOf(547) + 36);
    rig.press(150, 400);
    rig.release(150, rig.yOf(547) + 36);
    expect(rig.onDrop).toHaveBeenCalledTimes(1); // only the first item drag's drop
    expect(rig.onCreate).toHaveBeenCalledOnce();
  });

  describe("touch", () => {
    it("a finger that moves before the hold is a scroll and is left alone", () => {
      vi.useFakeTimers();
      rig = setup();
      rig.pressSlot(547, { pointerType: "touch" });
      rig.move(150, rig.yOf(547) + 30);
      vi.advanceTimersByTime(TOUCH_HOLD_MS + 50);
      rig.move(150, rig.yOf(547) + 60);
      expect(rig.drag.creating()).toBeNull();
      rig.release(150, rig.yOf(547) + 60);
      expect(rig.onCreate).not.toHaveBeenCalled();
    });

    it("a finger held still starts the selection, and then it drags; the page does not scroll under it", () => {
      vi.useFakeTimers();
      rig = setup();
      rig.pressSlot(547, { pointerType: "touch" });
      expect(rig.drag.creating()).toBeNull();
      const early = new Event("touchmove", { bubbles: true, cancelable: true });
      rig.scroller.dispatchEvent(early);
      expect(early.defaultPrevented).toBe(false);
      vi.advanceTimersByTime(TOUCH_HOLD_MS);
      expect(rig.drag.creating()).toMatchObject({ start: 540, end: 555 });
      const held = new Event("touchmove", { bubbles: true, cancelable: true });
      rig.scroller.dispatchEvent(held);
      expect(held.defaultPrevented).toBe(true);
      rig.move(150, rig.yOf(547) + 36);
      rig.release(150, rig.yOf(547) + 36);
      expect(rig.onCreate).toHaveBeenCalledWith({ date: "2026-10-13", start: 540, end: 600 });
    });

    it("a release before the hold is a click", () => {
      vi.useFakeTimers();
      rig = setup();
      rig.pressSlot(547, { pointerType: "touch" });
      rig.release(150, rig.yOf(547));
      vi.advanceTimersByTime(TOUCH_HOLD_MS * 2);
      expect(rig.drag.creating()).toBeNull();
      expect(rig.drag.consumeClick()).toBe(false);
    });
  });
});

