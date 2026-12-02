// @vitest-environment jsdom
import { afterEach, describe, expect, it } from "vitest";
import { findOccurrence, focusTodo, rescueFocusFromRemoval } from "./focus";

/** A sidebar with an Inbox section of two todo rows, and a Done section after it. */
function build(): { rows: HTMLLIElement[]; inboxHeading: HTMLElement; doneHeading: HTMLElement } {
  document.body.innerHTML = `
    <aside>
      <section class="sb-section"><h2 id="inbox" data-focus-fallback tabindex="-1">Inbox</h2>
        <ul><li id="a"><input type="checkbox" /></li><li id="b"><input type="checkbox" /></li></ul>
      </section>
      <section class="sb-section"><h2 id="done" tabindex="-1">Done</h2></section>
    </aside>`;
  const byId = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
  return { rows: [byId<HTMLLIElement>("a"), byId<HTMLLIElement>("b")], inboxHeading: byId("inbox"), doneHeading: byId("done") };
}

/** Focus the box of `row`, remove the row as a list update would, and let the microtask run. */
async function removeFocused(row: HTMLElement): Promise<void> {
  row.querySelector("input")?.focus();
  rescueFocusFromRemoval(row);
  row.remove();
  await Promise.resolve();
}

afterEach(() => {
  document.body.innerHTML = "";
});

describe("rescueFocusFromRemoval", () => {
  it("moves focus to the next row's checkbox", async () => {
    const { rows } = build();
    await removeFocused(rows[0]!);
    expect(document.activeElement).toBe(rows[1]!.querySelector("input"));
  });

  it("moves focus to the previous row's checkbox when the last row goes", async () => {
    const { rows } = build();
    await removeFocused(rows[1]!);
    expect(document.activeElement).toBe(rows[0]!.querySelector("input"));
  });

  it("moves focus to the section heading when no row is left", async () => {
    const { rows, inboxHeading } = build();
    rows[1]!.remove();
    await removeFocused(rows[0]!);
    expect(document.activeElement).toBe(inboxHeading);
  });

  it("falls back to a later section when the whole section goes", async () => {
    const { rows, doneHeading } = build();
    const section = rows[0]!.closest("section");
    rows[1]!.remove();
    rows[0]!.querySelector("input")?.focus();
    rescueFocusFromRemoval(rows[0]);
    section?.remove();
    await Promise.resolve();
    expect(document.activeElement).toBe(doneHeading);
  });

  it("leaves focus alone when it is not in the row", async () => {
    const { rows, inboxHeading } = build();
    inboxHeading.focus();
    rescueFocusFromRemoval(rows[0]);
    rows[0]!.remove();
    await Promise.resolve();
    expect(document.activeElement).toBe(inboxHeading);
  });

  it("does not steal focus that already moved elsewhere", async () => {
    const { rows, doneHeading } = build();
    rows[0]!.querySelector("input")?.focus();
    rescueFocusFromRemoval(rows[0]);
    rows[0]!.remove();
    doneHeading.focus();
    await Promise.resolve();
    expect(document.activeElement).toBe(doneHeading);
  });
});

describe("focusTodo", () => {
  it("focuses the checkbox of the row with the todo's id", () => {
    const { rows } = build();
    rows[1]?.setAttribute("data-todo-id", "t2");
    rows[0]?.setAttribute("data-todo-id", "t1");
    expect(focusTodo("t2")).toBe(true);
    expect(rows[1]?.querySelector("input")).toHaveFocus();
  });

  it("falls back to the sidebar's fallback element when the todo has no row", () => {
    const { inboxHeading } = build();
    expect(focusTodo("gone")).toBe(true);
    expect(inboxHeading).toHaveFocus();
  });

  it("reports false when there is nowhere to focus", () => {
    document.body.innerHTML = "";
    expect(focusTodo("gone")).toBe(false);
  });
});

describe("findOccurrence", () => {
  it("finds the box by item and date", () => {
    document.body.innerHTML = `<button data-item-id="a" data-date="2026-10-13" id="x"></button><button data-item-id="a" data-date="2026-10-14"></button>`;
    expect(findOccurrence("a", "2026-10-13")?.id).toBe("x");
    expect(findOccurrence("a", "2026-10-15")).toBeNull();
  });

  it("prefers a box that is not the next-day copy at the bottom of the previous column", () => {
    document.body.innerHTML = `
      <button data-item-id="a" data-date="2026-10-14" data-ahead="true" id="ahead"></button>
      <button data-item-id="a" data-date="2026-10-14" id="own"></button>`;
    expect(findOccurrence("a", "2026-10-14")?.id).toBe("own");
  });

  it("falls back to the copy when it is the only box (the day view of the first column)", () => {
    document.body.innerHTML = `<button data-item-id="a" data-date="2026-10-14" data-ahead="true" id="ahead"></button>`;
    expect(findOccurrence("a", "2026-10-14")?.id).toBe("ahead");
  });
});

describe("findOccurrence among copies on the grid", () => {
  /** Give an element a client rectangle from `top` to `bottom`. */
  const place = (id: string, top: number, bottom: number) => {
    document.getElementById(id)!.getBoundingClientRect = () => ({ top, bottom, left: 0, right: 10, width: 10, height: bottom - top, x: 0, y: top, toJSON: () => ({}) });
  };
  /** A scroll container (100 to 700) with a first and a second box of the same occurrence; `secondAhead` marks the second as the bottom copy. */
  const build = (secondAhead = false) => {
    document.body.innerHTML = `
      <div class="wk-scroll" id="area">
        <button data-item-id="n" data-date="2026-10-14" id="first"></button>
        <button data-item-id="n" data-date="2026-10-14" id="second"${secondAhead ? ' data-ahead="true"' : ""}></button>
      </div>`;
    place("area", 100, 700);
  };

  it("prefers the box that is in view over the first one in the document", () => {
    build();
    place("first", 0, 20); // scrolled out above
    place("second", 600, 620); // in view
    expect(findOccurrence("n", "2026-10-14")?.id).toBe("second");
  });

  it("takes the first box when none is in view", () => {
    build();
    place("first", 0, 20);
    place("second", 900, 920);
    expect(findOccurrence("n", "2026-10-14")?.id).toBe("first");
  });

  it("skips the ahead copy even when it is the only box in view (focus scrolls to the other)", () => {
    build(true);
    place("first", 0, 20); // scrolled out above
    place("second", 600, 620); // the ahead copy, in view
    expect(findOccurrence("n", "2026-10-14")?.id).toBe("first");
  });

  it("returns the ahead copy when it is the only box, in view or not", () => {
    document.body.innerHTML = `<div class="wk-scroll" id="area"><button data-item-id="n" data-date="2026-10-14" id="only" data-ahead="true"></button></div>`;
    place("area", 100, 700);
    place("only", 900, 920);
    expect(findOccurrence("n", "2026-10-14")?.id).toBe("only");
  });
});
