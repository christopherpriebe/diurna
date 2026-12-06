/**
 * Dragging an item chip across the month view's cells (D123): press a chip and move it onto another day's cell to move
 * the item to that day, at the same time. The grid shows the preview while the pointer is down ({@link MonthDrag.dragging},
 * {@link MonthDrag.target}) and calls `onDrop` once, when it is released over another cell; Escape puts everything back.
 *
 * The gesture is {@link createItemDrag}'s (D101), in a small form: a press that moves less than
 * {@link DRAG_THRESHOLD_PX} is a click and the click after a drag is swallowed ({@link MonthDrag.consumeClick}); the
 * pointer is captured; a finger must rest {@link TOUCH_HOLD_MS} to pick a chip up, and the one non-passive `touchmove`
 * listener that keeps the page still is added once, when the grid mounts ({@link MonthDrag.guardTouch}); while a drag
 * is on (or cancelled and waiting for the release) every key is taken and Escape cancels; `pointercancel`, a lost pointer capture, the window losing focus and a move with no button held end it (the release may never arrive). No
 * auto-scroll: the cells are all on the screen. A release outside every cell or on the chip's own cell does nothing.
 * The arithmetic (cell under the pointer, days between cells) is `lib/monthDrag`.
 *
 * @module
 */
import { type Accessor, createSignal, onCleanup } from "solid-js";
import type { DateString } from "../lib/dates";
import { occurrenceKey } from "../lib/detailLabel";
import { type DragPlan, pastThreshold } from "../lib/itemDrag";
import { type CellRect, cellDateAt, monthDropOutcome } from "../lib/monthDrag";
import type { GridDrop } from "./gridEdit";
import { TOUCH_HOLD_MS } from "./itemDrag";

export { TOUCH_HOLD_MS };

/** The chip that was pressed, as the month grid drew it. */
export interface MonthDragSubject {
  /** The chip's button; it holds the pointer capture. */
  element: HTMLElement;
  /** The dragged item (the series id for an occurrence of a series). */
  itemId: string;
  /** The date of the occurrence, which is the date of the cell the chip is in. */
  date: DateString;
  /** Its title. */
  title: string;
  /** The planned span, from the occurrence. */
  plan: DragPlan;
}

/** The chip being dragged, for the preview. */
export interface MonthDragView {
  /** `id@date` of the dragged occurrence. */
  key: string;
  /** Its title. */
  title: string;
  /** The planned span, whose start the preview chip shows. */
  plan: DragPlan;
  /** The pointer is up and the change is being made: the preview stays until the grid shows the result. */
  settling: boolean;
}

/** What {@link createMonthDrag} reads and calls. */
export interface MonthDragOptions {
  /** The month grid: the element that holds the `.mo-cell[data-date]` cells. */
  grid: () => HTMLElement | undefined;
  /** A drag ended on another cell; the preview stays until the returned promise is settled. */
  onDrop: (drop: GridDrop) => Promise<unknown> | void;
}

/** A month drag controller: the preview signals, the press handler and the click guard. */
export interface MonthDrag {
  /** The chip being dragged (also while its drop is being made), or `null`. */
  dragging: Accessor<MonthDragView | null>;
  /** The date of the cell the chip would land on: another cell than its own, under the pointer; else `null`. */
  target: Accessor<DateString | null>;
  /** Pointer down on a chip. */
  press: (event: PointerEvent, subject: MonthDragSubject) => void;
  /** Whether a click that just arrived ends a drag and so must not select: true once after a drag or a cancelled drag. */
  consumeClick: () => boolean;
  /** Let a finger that has picked a chip up keep the page still: add the one non-passive `touchmove` listener to `grid` (once, when it mounts; removed with the component). */
  guardTouch: (grid: HTMLElement) => void;
}

/** One press, from pointer down to up. */
interface Session {
  subject: MonthDragSubject;
  pointerId: number;
  touch: boolean;
  startX: number;
  startY: number;
  lastX: number;
  lastY: number;
  /** `pressed`: waiting for the threshold or the hold; `dragging`; `cancelled`: Escape was pressed, waiting for the release. */
  phase: "pressed" | "dragging" | "cancelled";
  holdTimer: ReturnType<typeof setTimeout> | null;
  undo: (() => void)[];
}

/**
 * Create the drag controller of a month grid. Call it in the grid's component body: it stops with the component.
 * Nothing is sent from here; `onDrop` is called once with the finished change.
 */
export function createMonthDrag(options: MonthDragOptions): MonthDrag {
  const [dragging, setDragging] = createSignal<MonthDragView | null>(null);
  const [target, setTarget] = createSignal<DateString | null>(null);
  let session: Session | null = null;
  let clickGuard = false;

  /** Swallow the click that a drag's release is about to cause. */
  const guardClick = () => {
    clickGuard = true;
    setTimeout(() => {
      clickGuard = false;
    }, 0);
  };

  /** The date of the cell under the pointer, from where the cells are now (the page may have scrolled). */
  const cellUnder = (x: number, y: number): DateString | null => {
    const cells: CellRect[] = [...(options.grid()?.querySelectorAll<HTMLElement>(".mo-cell[data-date]") ?? [])].map((el) => {
      const rect = el.getBoundingClientRect();
      return { date: el.dataset.date ?? "", left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom };
    });
    return cellDateAt(cells, x, y);
  };

  /** The cell the chip would land on, for the pointer's last position. */
  const recompute = (s: Session) => {
    const over = cellUnder(s.lastX, s.lastY);
    setTarget(over === s.subject.date ? null : over);
  };

  /** Take every listener and timer of the session away. */
  const end = () => {
    const s = session;
    session = null;
    if (!s) return;
    if (s.holdTimer !== null) clearTimeout(s.holdTimer);
    for (const undo of s.undo) undo();
  };

  /** The drag is called off: the preview goes, nothing is dropped, and the release that follows is still swallowed as a click. */
  const cancel = (s: Session) => {
    s.phase = "cancelled";
    setDragging(null);
    setTarget(null);
  };

  /** Listen on `window` until `end`. */
  const listen = <K extends keyof WindowEventMap>(s: Session, type: K, handler: (event: WindowEventMap[K]) => void, capture = false) => {
    window.addEventListener(type, handler, { capture });
    s.undo.push(() => window.removeEventListener(type, handler, { capture }));
  };

  /** The drag starts: the chip is picked up. */
  const begin = (s: Session) => {
    s.phase = "dragging";
    if (s.holdTimer !== null) clearTimeout(s.holdTimer);
    s.holdTimer = null;
    try {
      s.subject.element.setPointerCapture(s.pointerId);
    } catch {
      // No capture (the pointer is gone, or there is no such pointer): the window listeners still hear it.
    }
    window.getSelection()?.removeAllRanges();
    const { itemId, date, title, plan } = s.subject;
    setDragging({ key: occurrenceKey(itemId, date), title, plan, settling: false });
    recompute(s);
  };

  const onMove = (event: PointerEvent) => {
    const s = session;
    if (!s || event.pointerId !== s.pointerId) return;
    // The release never came (a blur, a native dialog): a mouse or pen move with no button held is not part of the press.
    if (event.pointerType !== "touch" && (event.buttons & 1) === 0) return abandon();
    if (s.phase === "cancelled") return;
    s.lastX = event.clientX;
    s.lastY = event.clientY;
    if (s.phase === "pressed") {
      if (!pastThreshold(s.lastX - s.startX, s.lastY - s.startY)) return;
      // A finger that moves before it is held is a scroll: leave it to the browser.
      if (s.touch) return end();
      begin(s);
    } else recompute(s);
  };

  const onUp = (event: PointerEvent) => {
    const s = session;
    if (!s || event.pointerId !== s.pointerId) return;
    const phase = s.phase;
    s.lastX = event.clientX;
    s.lastY = event.clientY;
    if (phase === "dragging") recompute(s);
    const to = target();
    end();
    if (phase === "pressed") return; // a click: the chip's own handler runs next
    guardClick();
    const outcome = monthDropOutcome(s.subject.plan, s.subject.date, to);
    if (phase !== "dragging" || !outcome.changed) {
      setDragging(null);
      setTarget(null);
      return;
    }
    const view = dragging();
    if (view) setDragging({ ...view, settling: true });
    const { itemId, date, title, plan } = s.subject;
    const done = options.onDrop({ itemId, date, title, kind: "move", plan, outcome });
    // `then(clear, clear)`: a refusal is the caller's to show, and must not come back here as an unhandled rejection.
    const clear = () => {
      setDragging(null);
      setTarget(null);
    };
    void Promise.resolve(done).then(clear, clear);
  };

  /** The press is over without a release: nothing is dropped and no click is waited for. */
  const abandon = () => {
    end();
    setDragging(null);
    setTarget(null);
  };

  const onCancel = (event: PointerEvent) => {
    if (!session || event.pointerId !== session.pointerId) return;
    abandon();
  };

  /** The pointer capture went (the chip left the page, the pointer was captured elsewhere): the release will not be heard. */
  const onLostCapture = (event: PointerEvent) => {
    if (!session || event.pointerId !== session.pointerId || session.phase === "pressed") return;
    abandon();
  };

  /**
   * While a drag is on, the keys belong to it: Escape puts the chip back, every other key is stopped before the app's
   * shortcuts hear it (an arrow would change the month, Delete would delete the item).
   */
  const onKey = (event: KeyboardEvent) => {
    const s = session;
    if (!s || s.phase === "pressed") return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Escape" && s.phase === "dragging") cancel(s);
  };

  let touchGuard: { element: HTMLElement; handler: (event: TouchEvent) => void } | null = null;

  onCleanup(() => {
    end();
    touchGuard?.element.removeEventListener("touchmove", touchGuard.handler);
  });

  return {
    dragging,
    target,
    press: (event, subject) => {
      if (session || dragging() || event.button !== 0) return;
      const s: Session = {
        subject,
        pointerId: event.pointerId,
        touch: event.pointerType === "touch",
        startX: event.clientX,
        startY: event.clientY,
        lastX: event.clientX,
        lastY: event.clientY,
        phase: "pressed",
        holdTimer: null,
        undo: [],
      };
      session = s;
      listen(s, "pointermove", onMove);
      listen(s, "pointerup", onUp);
      listen(s, "pointercancel", onCancel);
      listen(s, "lostpointercapture", onLostCapture);
      listen(s, "blur", abandon);
      listen(s, "keydown", onKey, true);
      if (s.touch) {
        // The long press must not open the browser's context menu (the page's scroll is held by `guardTouch`).
        listen(s, "contextmenu", (e) => e.preventDefault());
        s.holdTimer = setTimeout(() => {
          s.holdTimer = null;
          if (session === s && s.phase === "pressed") begin(s);
        }, TOUCH_HOLD_MS);
      }
    },
    guardTouch: (element) => {
      if (touchGuard) touchGuard.element.removeEventListener("touchmove", touchGuard.handler);
      // Not passive: the browser must wait for this listener before it scrolls, and it can only cancel what it waited for.
      const handler = (event: TouchEvent) => {
        if (session?.touch && session.phase === "dragging" && event.cancelable) event.preventDefault();
      };
      element.addEventListener("touchmove", handler, { passive: false });
      touchGuard = { element, handler };
    },
    consumeClick: () => {
      const guarded = clickGuard;
      clickGuard = false;
      return guarded;
    },
  };
}
