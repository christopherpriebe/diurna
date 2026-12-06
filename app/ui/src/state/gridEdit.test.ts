import { afterEach, describe, expect, it, vi } from "vitest";
import type { Api } from "../lib/api";
import { type GridDrop, createGridEdit } from "./gridEdit";

/** A grid box of an occurrence in the page, as `findOccurrence` finds it. */
function box(itemId: string, date: string): HTMLElement {
  const el = document.createElement("button");
  el.dataset.itemId = itemId;
  el.dataset.date = date;
  document.body.append(el);
  return el;
}

afterEach(() => document.body.replaceChildren());

const drop = (extra: Partial<GridDrop> = {}): GridDrop => ({
  itemId: "gym",
  date: "2026-10-13",
  title: "Gym",
  kind: "move",
  plan: { start: 540, duration: 60 },
  outcome: { start: 555, duration: 60, dateShift: 0, changed: true },
  ...extra,
});

/** A drop handler over an api whose `edit_occurrence` answers `copy`, and a calendar whose reload puts `after` in the page. */
function setup(copy: string, after: () => void) {
  const api = { editOccurrence: vi.fn(async () => ({ item_id: copy, undo_step: 1 })) } as unknown as Api;
  const toasts = { show: vi.fn(), announce: vi.fn() };
  const reload = vi.fn(async () => {
    after();
  });
  const handler = createGridEdit(api, { detail: { exclusive: (task) => task(), selection: () => null, open: vi.fn() }, reload, toasts });
  return { handler, toasts };
}

describe("a drop of a series occurrence that had focus (D109)", () => {
  it("puts focus on the copy's box once the reloaded calendar shows it", async () => {
    const old = box("gym", "2026-10-13");
    old.focus();
    let copy: HTMLElement | undefined;
    const { handler } = setup("gym-copy", () => {
      old.remove();
      copy = box("gym-copy", "2026-10-13");
    });
    expect(await handler(drop())).toBe(true);
    expect(copy).toHaveFocus();
  });

  it("follows the occurrence to the day it was dropped on", async () => {
    const old = box("dw", "2026-10-13");
    old.focus();
    let moved: HTMLElement | undefined;
    const { handler } = setup("dw", () => {
      old.remove();
      moved = box("dw", "2026-10-14");
    });
    await handler(drop({ itemId: "dw", outcome: { start: 540, duration: 60, dateShift: 1, changed: true } }));
    expect(moved).toHaveFocus();
  });

  it("leaves focus alone when the box did not have it", async () => {
    const old = box("gym", "2026-10-13");
    const other = box("else", "2026-10-13");
    other.focus();
    let copy: HTMLElement | undefined;
    const { handler } = setup("gym-copy", () => {
      old.remove();
      copy = box("gym-copy", "2026-10-13");
    });
    await handler(drop());
    expect(copy).not.toHaveFocus();
    expect(other).toHaveFocus();
  });
});

describe("the toast of a move to another day", () => {
  it("names the weekday for a short move (D102) and the date for a week or more (D123)", async () => {
    const { handler, toasts } = setup("gym", () => {});
    await handler(drop({ outcome: { start: 540, duration: 60, dateShift: 6, changed: true } }));
    expect(toasts.announce).toHaveBeenLastCalledWith("Moved Gym to Mon 9am", 1, { itemId: "gym", date: "2026-10-13" });
    await handler(drop({ outcome: { start: 540, duration: 60, dateShift: 9, changed: true } }));
    expect(toasts.announce).toHaveBeenLastCalledWith("Moved Gym to Thu, Oct 22 9am", 1, { itemId: "gym", date: "2026-10-13" });
    await handler(drop({ outcome: { start: 540, duration: 60, dateShift: -7, changed: true } }));
    expect(toasts.announce).toHaveBeenLastCalledWith("Moved Gym to Tue, Oct 6 9am", 1, { itemId: "gym", date: "2026-10-13" });
  });
});
