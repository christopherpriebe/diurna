/**
 * Dragging an item box on the time grid (D101): press an item and move to move
 * it (up or down for the time, across the week's columns for the day), press
 * the handle at its bottom edge and move to change its end, or the one at its top edge to change its start (the end
 * stays). The grid shows the
 * result as a preview while the pointer is down and calls `onDrop` once, when
 * it is released; Escape puts everything back.
 *
 * The same controller also runs the drag that creates (D103): press on an empty part of a column and move to select a
 * range of that day ({@link ItemDrag.pressSlot}). The grid draws {@link ItemDrag.creating} while the pointer is down and
 * calls `onCreate` once, when it is released; the app puts the range into the command line and keeps drawing it.
 *
 * ## The gesture
 *
 * - A press that moves less than {@link DRAG_THRESHOLD_PX} before it is
 *   released is a click: nothing here happens and the box's own click (select,
 *   open) goes ahead. A press that became a drag swallows the click that
 *   follows it ({@link ItemDrag.consumeClick}), also one that Escape cancelled.
 * - Touch: a finger moving at once is a scroll and is left to the browser; only a press held for
 *   {@link TOUCH_HOLD_MS} without moving picks the box up, and the page stops scrolling under that finger. A browser
 *   decides at `touchstart` whether a touch can stop the scroll, so the listener that does it is not added by the
 *   press: the grid registers it once, on its scroll container ({@link ItemDrag.guardTouch}).
 * - While a drag is on (or cancelled and waiting for the release) every key is taken: Escape cancels, the others do
 *   nothing, so no shortcut (zoom, another week, Delete) acts under the pointer; a change of the grid's zoom cancels it.
 * - A release that never arrives (the window loses focus, a native dialog opens mid-press) ends the drag: on `blur`, on a
 *   lost pointer capture, and on a mouse or pen move with no button held; nothing is dropped.
 * - The pointer is captured, so the drag follows it out of the box and out of the window. Near the top or bottom
 *   edge of the grid it scrolls (`createEdgeAutoScroll`, D53); the preview follows the scroll.
 * - The arithmetic (pixels to a snapped, limited time and day) is `lib/itemDrag`.
 * - A press on a slot follows the same rules (threshold, touch hold, capture, auto-scroll, Escape). A touch held still
 *   without moving then released selects the quarter hour under the finger: the only way a finger can give a range.
 *
 * @module
 */
import { type Accessor, createEffect, createSignal, on, onCleanup } from "solid-js";
import { type DateString, type Minutes, addDays, daysBetween } from "../lib/dates";
import { occurrenceKey } from "../lib/detailLabel";
import {
  type DragKind,
  type DragOutcome,
  type DragPlan,
  type SlotSelection,
  columnIndexAt,
  dragOutcome,
  draggedSlot,
  pastThreshold,
} from "../lib/itemDrag";
import { DEFAULT_WINDOW, type GridWindow, MIN_BOX_PX } from "../lib/layout";
import { createEdgeAutoScroll } from "./edgeScroll";
import type { EdgeAutoScroll } from "./edgeScroll";
import type { GridDrop } from "./gridEdit";

/** How long a finger must rest on a box before it is picked up, in milliseconds. */
export const TOUCH_HOLD_MS = 350;

/** The box that was pressed, as the grid drew it. */
export interface DragSubject {
  /** The box's button; it holds the pointer capture. */
  element: HTMLElement;
  /** The dragged item (the series id for an occurrence of a series). */
  itemId: string;
  /** The date of the occurrence. */
  date: DateString;
  /** Its title. */
  title: string;
  /** The date of the column the box is drawn in (it differs from `date` for the first hour of a day drawn under the day before). */
  columnDate: DateString;
  /** The planned span, from the occurrence. */
  plan: DragPlan;
  /** The box's top edge and height in the column, in pixels. */
  top: number;
  height: number;
  /** The box's horizontal place in its column (`left` and `width` styles), which the preview takes. */
  lane: { left: string; width: string };
}

/** The empty part of a column that was pressed. */
export interface SlotSubject {
  /** The column; it holds the pointer capture. */
  element: HTMLElement;
  /** The column's date. */
  date: DateString;
  /** The minute that was pressed, in the column's coordinates (D53: 1440 and more are the next day's first hour). */
  anchor: Minutes;
}

/** The preview of a drag in progress, for the column the pointer is over. */
export interface DragView {
  /** `id@date` of the dragged occurrence. */
  key: string;
  /** Moving, or resizing from the bottom or the top edge. */
  kind: DragKind;
  /** The title of the item. */
  title: string;
  /** The date of the column the preview is drawn in. */
  targetDate: DateString;
  /** The date the occurrence would be on. */
  newDate: DateString;
  /** What the drop would do. */
  outcome: DragOutcome;
  /** Where to draw the preview, in the column's pixels. */
  top: number;
  height: number;
  /** The horizontal place of the dragged box. */
  lane: { left: string; width: string };
  /** The pointer is up and the change is being made: the preview stays until the grid shows the result. */
  settling: boolean;
}

/** What {@link createItemDrag} reads and calls. */
export interface ItemDragOptions {
  /** The grid's scroll container: where the columns are and what auto-scrolls. */
  scroller: () => HTMLElement | undefined;
  /** Pixels per hour of the grid now (it follows the zoom, D94). */
  hourPx: () => number;
  /** The drawn hours, which a range selected by a drag stays inside; the whole day and the hour after it without it. */
  window?: () => GridWindow;
  /** A drag ended on a change; the preview stays until the returned promise is settled. */
  onDrop: (drop: GridDrop) => Promise<unknown> | void;
  /** A drag on an empty slot ended on a range (D103); without it such a press is not a drag. */
  onCreate?: (slot: SlotSelection) => void;
}

/** A drag controller: the preview signal, the press handler and the click guard. */
export interface ItemDrag {
  /** The preview of the drag in progress, or `null`. */
  active: Accessor<DragView | null>;
  /**
   * Pointer down on a box, or on one of its resize handles: an element inside it with the class `wk-resize` (the bottom
   * edge, which changes the end) or `wk-resize-top` (the top edge, which changes the start and keeps the end).
   */
  press: (event: PointerEvent, subject: DragSubject) => void;
  /** Pointer down on the empty part of a column: the drag that selects a range of its day (D103). */
  pressSlot: (event: PointerEvent, subject: SlotSubject) => void;
  /** The range being selected, or `null`; it is drawn in the column of its date. */
  creating: Accessor<SlotSelection | null>;
  /** Whether a click that just arrived ends a drag and so must not select: true once after a drag or a cancelled drag. */
  consumeClick: () => boolean;
  /**
   * Let a finger that has picked something up keep the page still: add the one non-passive `touchmove` listener to the
   * grid's scroll container `scroller` (call it once, when the grid mounts; it is removed with the component). The
   * browser decides at `touchstart` whether a touch sequence can block scrolling, so a listener added by the press,
   * in the middle of the gesture, would see `touchmove` events that can no longer be cancelled.
   */
  guardTouch: (scroller: HTMLElement) => void;
}

/** One press, from pointer down to up. */
interface Session {
  /** The box that was pressed, or `null` for a press on a slot. */
  subject: DragSubject | null;
  /** The slot that was pressed, or `null` for a press on a box. */
  slot: SlotSubject | null;
  /** Where the pointer capture goes: the box or the column. */
  capture: HTMLElement;
  pointerId: number;
  touch: boolean;
  kind: DragKind | "create";
  startX: number;
  startY: number;
  startScroll: number;
  lastX: number;
  lastY: number;
  /** `pressed`: waiting for the threshold or the hold; `dragging`; `cancelled`: Escape was pressed, waiting for the release. */
  phase: "pressed" | "dragging" | "cancelled";
  autoScroll: EdgeAutoScroll | null;
  holdTimer: ReturnType<typeof setTimeout> | null;
  undo: (() => void)[];
}

/**
 * Create the drag controller of a grid. Call it in the grid's component body: it stops with the component.
 * Nothing is sent from here; `onDrop` is called once with the finished change.
 */
export function createItemDrag(options: ItemDragOptions): ItemDrag {
  const [active, setActive] = createSignal<DragView | null>(null);
  const [creating, setCreating] = createSignal<SlotSelection | null>(null);
  let session: Session | null = null;
  let clickGuard = false;

  /** Swallow the click that a drag's release is about to cause. */
  const guardClick = () => {
    clickGuard = true;
    setTimeout(() => {
      clickGuard = false;
    }, 0);
  };

  /** The day columns of the grid, left to right. */
  const columns = (): { date: DateString; left: number; right: number }[] =>
    [...(options.scroller()?.querySelectorAll<HTMLElement>(".wk-col") ?? [])].map((el) => {
      const rect = el.getBoundingClientRect();
      return { date: el.dataset.date ?? "", left: rect.left, right: rect.right };
    });

  /** The drawn hours, which a drag stays inside. */
  const drawn = (): GridWindow => options.window?.() ?? { ...DEFAULT_WINDOW, hourPx: options.hourPx() };

  /** The range selected by the pointer's last position. */
  const recomputeSlot = (slot: SlotSubject, dy: number) => {
    const range = draggedSlot(slot.anchor, dy, options.hourPx(), drawn());
    setCreating({ date: slot.date, ...range });
  };

  /** The preview for the pointer's last position. */
  const recompute = (s: Session) => {
    const subject = s.subject;
    const hourPx = options.hourPx();
    const scrolled = (options.scroller()?.scrollTop ?? 0) - s.startScroll;
    const dy = s.lastY - s.startY + scrolled;
    if (s.slot) return recomputeSlot(s.slot, dy);
    if (!subject) return;
    const kind: DragKind = s.kind === "resize" || s.kind === "resize-start" ? s.kind : "move";
    const cols = columns();
    const origin = Math.max(
      0,
      cols.findIndex((c) => c.date === subject.columnDate),
    );
    const target = kind === "move" ? columnIndexAt(cols, s.lastX, origin) : origin;
    const targetDate = cols[target]?.date || subject.columnDate;
    const shift = kind === "move" ? daysBetween(subject.columnDate, targetDate) : 0;
    const outcome = dragOutcome(kind, subject.plan, dy, hourPx, shift, drawn());
    const perMinute = hourPx / 60;
    // A move shifts the box; a resize from the top moves its top edge and keeps the bottom; one from the bottom the reverse.
    const grown = (outcome.duration - subject.plan.duration) * perMinute;
    const height = kind === "move" ? subject.height : Math.max(subject.height + grown, MIN_BOX_PX);
    const top =
      kind === "move"
        ? subject.top + (outcome.start - subject.plan.start) * perMinute
        : kind === "resize-start"
          ? subject.top + subject.height - height
          : subject.top;
    setActive({
      key: occurrenceKey(subject.itemId, subject.date),
      kind: kind,
      title: subject.title,
      targetDate,
      newDate: addDays(subject.date, shift),
      outcome,
      top,
      height,
      lane: subject.lane,
      settling: false,
    });
  };

  /** Take every listener and timer of the session away. */
  const end = () => {
    const s = session;
    session = null;
    if (!s) return;
    if (s.holdTimer !== null) clearTimeout(s.holdTimer);
    s.autoScroll?.stop();
    for (const undo of s.undo) undo();
  };

  /** Listen on `window` until `end`. */
  const listen = <K extends keyof WindowEventMap>(
    s: Session,
    type: K,
    handler: (event: WindowEventMap[K]) => void,
    capture = false,
  ) => {
    window.addEventListener(type, handler, { capture });
    s.undo.push(() => window.removeEventListener(type, handler, { capture }));
  };

  /** The drag starts: the box is picked up. */
  const begin = (s: Session) => {
    s.phase = "dragging";
    if (s.holdTimer !== null) clearTimeout(s.holdTimer);
    s.holdTimer = null;
    try {
      s.capture.setPointerCapture(s.pointerId);
    } catch {
      // No capture (the pointer is gone, or there is no such pointer): the window listeners still hear it.
    }
    const scroller = options.scroller();
    if (scroller) s.autoScroll = createEdgeAutoScroll(scroller, () => recompute(s));
    window.getSelection()?.removeAllRanges();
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
    s.autoScroll?.update(event.clientY);
  };

  const onUp = (event: PointerEvent) => {
    const s = session;
    if (!s || event.pointerId !== s.pointerId) return;
    const phase = s.phase;
    s.lastX = event.clientX;
    s.lastY = event.clientY;
    if (phase === "dragging") recompute(s);
    const view = active();
    const range = creating();
    end();
    if (phase === "pressed") return; // a click: the box's own handler runs next
    guardClick();
    if (s.slot) {
      setCreating(null);
      if (phase === "dragging" && range) options.onCreate?.(range);
      return;
    }
    if (phase !== "dragging" || !view || !view.outcome.changed) return setActive(null);
    setActive({ ...view, settling: true });
    const subject = s.subject as DragSubject;
    const done = options.onDrop({
      itemId: subject.itemId,
      date: subject.date,
      title: subject.title,
      kind: view.kind,
      plan: subject.plan,
      outcome: view.outcome,
    });
    // `then(clear, clear)`: a refusal is the caller's to show, and must not come back here as an unhandled rejection.
    const clear = () => setActive(null);
    void Promise.resolve(done).then(clear, clear);
  };

  /** The press is over without a release: nothing is dropped and no click is waited for. */
  const abandon = () => {
    end();
    setActive(null);
    setCreating(null);
  };

  const onCancel = (event: PointerEvent) => {
    if (!session || event.pointerId !== session.pointerId) return;
    abandon();
  };

  /** The pointer capture went (the box left the page, the pointer was captured elsewhere): the release will not be heard. */
  const onLostCapture = (event: PointerEvent) => {
    if (!session || event.pointerId !== session.pointerId || session.phase === "pressed") return;
    abandon();
  };

  /** The drag is called off: the preview goes, nothing is dropped, and the release that follows is still swallowed as a click. */
  const cancel = (s: Session) => {
    s.phase = "cancelled";
    s.autoScroll?.stop();
    setActive(null);
    setCreating(null);
  };

  /**
   * While a drag is on, the keys belong to it: Escape puts the box back, every other key is stopped before the app's
   * shortcuts hear it (`=` would change the zoom under the pointer, an arrow the week, Delete would delete the item).
   */
  const onKey = (event: KeyboardEvent) => {
    const s = session;
    if (!s || s.phase === "pressed") return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Escape" && s.phase === "dragging") cancel(s);
  };

  // The grid's zoom changed under the pointer (the toolbar's buttons): what the drop would do is no longer what was shown.
  createEffect(
    on(
      options.hourPx,
      () => {
        if (session?.phase === "dragging") cancel(session);
      },
      { defer: true },
    ),
  );

  let touchGuard: { element: HTMLElement; handler: (event: TouchEvent) => void } | null = null;

  /** Start a press: the session, its listeners and, for a finger, the hold. */
  const start = (event: PointerEvent, who: Pick<Session, "subject" | "slot" | "capture" | "kind">) => {
    const s: Session = {
      ...who,
      pointerId: event.pointerId,
      touch: event.pointerType === "touch",
      startX: event.clientX,
      startY: event.clientY,
      startScroll: options.scroller()?.scrollTop ?? 0,
      lastX: event.clientX,
      lastY: event.clientY,
      phase: "pressed",
      autoScroll: null,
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
  };

  const press = (event: PointerEvent, subject: DragSubject) => {
    if (session || active() || creating() || event.button !== 0) return;
    const target = event.target instanceof Element ? event.target : null;
    const kind: DragKind = target?.closest(".wk-resize-top") ? "resize-start" : target?.closest(".wk-resize") ? "resize" : "move";
    start(event, { subject, slot: null, capture: subject.element, kind });
  };

  const pressSlot = (event: PointerEvent, slot: SlotSubject) => {
    if (session || active() || creating() || event.button !== 0 || !options.onCreate) return;
    start(event, { subject: null, slot, capture: slot.element, kind: "create" });
  };

  onCleanup(() => {
    end();
    touchGuard?.element.removeEventListener("touchmove", touchGuard.handler);
  });

  return {
    active,
    creating,
    press,
    pressSlot,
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
