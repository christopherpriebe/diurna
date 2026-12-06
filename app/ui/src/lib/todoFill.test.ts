import { describe, expect, it } from "vitest";
import type { NotPlaced, PluginData } from "./api";
import { makeBlockLoad } from "../test/todoFixtures";
import { appliedMessage, blockOpenState, blockSummary, dueNote, isBlockOpenSlot, notFitOrder, proposalLabel, workTimeLine } from "./todoFill";

const TODAY = "2026-10-14"; // a Wednesday

const flag = (value: boolean): PluginData[] => [{ plugin: "core", plan: [{ key: "open", value: { flag: value } }], actual: [] }];

describe("proposalLabel", () => {
  it("writes the block, the weekday and the start", () => {
    expect(proposalLabel({ title: "Deep work", start_min: 540 }, "2026-10-16", TODAY)).toBe("→ Deep work, Fri 9am");
  });

  it("adds the date for a block outside this week", () => {
    expect(proposalLabel({ title: "Deep work", start_min: 780 }, "2026-10-22", TODAY)).toBe("→ Deep work, Thu Oct 22 1pm");
  });
});

describe("notFitOrder", () => {
  const never = () => false;

  it("puts the todos that miss a due date first and keeps the plan's order in each group", () => {
    const order = notFitOrder(
      [
        { todo_id: "a", reason: "no_space" },
        { todo_id: "b", reason: "no_space_before_due" },
        { todo_id: "c", reason: "no_space" },
        { todo_id: "d", reason: "no_space_before_due" },
      ],
      never,
    );
    expect(order.map((u) => u.todo_id)).toEqual(["b", "d", "a", "c"]);
  });

  const bigAndSmall: NotPlaced[] = [
    { todo_id: "a", reason: "too_big" },
    { todo_id: "b", reason: "no_space" },
  ];

  it("leaves out a todo bigger than every block when its row shows Too long", () => {
    const order = notFitOrder(bigAndSmall, (id) => id === "a");
    expect(order.map((u) => u.todo_id)).toEqual(["b"]);
  });

  it("keeps a todo bigger than every block when its row has no Too long (it would have no action)", () => {
    const order = notFitOrder(bigAndSmall, never);
    expect(order.map((u) => u.todo_id)).toEqual(["a", "b"]);
  });
});

describe("dueNote", () => {
  it("says by which weekday a todo that misses its due date was due, this week", () => {
    expect(dueNote("no_space_before_due", "2026-10-17", TODAY)).toBe("by Sat");
    expect(dueNote("no_space_before_due", TODAY, TODAY)).toBe("by Wed");
  });

  it("adds the month and day beyond this week", () => {
    expect(dueNote("no_space_before_due", "2026-10-22", TODAY)).toBe("by Thu Oct 22");
  });

  it("says overdue for a past date", () => {
    expect(dueNote("no_space_before_due", "2026-10-13", TODAY)).toBe("overdue");
    expect(dueNote("no_space_before_due", "2026-09-30", TODAY)).toBe("overdue");
  });

  it("has nothing for the other reasons or without a due date", () => {
    expect(dueNote("no_space", "2026-10-17", TODAY)).toBeNull();
    expect(dueNote(undefined, "2026-10-17", TODAY)).toBeNull();
    expect(dueNote("no_space_before_due", null, TODAY)).toBeNull();
  });
});

describe("appliedMessage", () => {
  const a = (id: string) => ({ todo_id: id, item_id: "b", date: "2026-10-16", minutes: 30, late: false });

  it("counts what was planned and, when some proposals went stale, how many no longer fit", () => {
    expect(appliedMessage({ linked: [a("x")], skipped: [], undo_step: null }, 1)).toBe("Planned 1 todo into blocks");
    expect(appliedMessage({ linked: [a("x"), a("y")], skipped: [], undo_step: null }, 2)).toBe("Planned 2 todos into blocks");
    expect(appliedMessage({ linked: [a("x"), a("y")], skipped: [a("z")], undo_step: null }, 3)).toBe("Planned 2 todos into blocks · 1 no longer fit");
  });

  it("explains a single proposal that was refused, and counts several", () => {
    expect(appliedMessage({ linked: [], skipped: [a("x")], undo_step: null }, 1)).toBe("That block no longer has room");
    expect(appliedMessage({ linked: [], skipped: [a("x"), a("y")], undo_step: null }, 2)).toBe("2 no longer fit");
  });

  it("says nothing when nothing happened", () => {
    expect(appliedMessage({ linked: [], skipped: [], undo_step: null }, 1)).toBeNull();
  });
});

describe("workTimeLine", () => {
  it("names the due weekday when it is after today", () => {
    expect(workTimeLine("2026-10-16", TODAY)).toBe("/block Work fri +todos ");
    expect(workTimeLine("2026-10-15", TODAY)).toBe("/block Work thu +todos ");
  });

  it("says today for a todo due today", () => {
    expect(workTimeLine("2026-10-14", TODAY)).toBe("/block Work today +todos ");
  });

  it("says tomorrow for no due date or an overdue one", () => {
    expect(workTimeLine(null, TODAY)).toBe("/block Work tomorrow +todos ");
    expect(workTimeLine("2026-10-10", TODAY)).toBe("/block Work tomorrow +todos ");
  });
});

describe("blockOpenState", () => {
  it("is the item's own value for a block that does not repeat", () => {
    expect(blockOpenState(flag(true), undefined)).toEqual({ checked: true, recurring: false, dayOverride: null });
    expect(blockOpenState([], undefined)).toEqual({ checked: false, recurring: false, dayOverride: null });
  });

  it("is the series' value for a repeating block, with the day's own value when it differs", () => {
    expect(blockOpenState(flag(true), flag(true))).toEqual({ checked: true, recurring: true, dayOverride: null });
    expect(blockOpenState(flag(false), flag(true))).toEqual({ checked: true, recurring: true, dayOverride: false });
    expect(blockOpenState(flag(true), [])).toEqual({ checked: false, recurring: true, dayOverride: true });
    // A day set to what the series says is no override.
    expect(blockOpenState(flag(false), flag(false))).toEqual({ checked: false, recurring: true, dayOverride: null });
    expect(blockOpenState([], [])).toEqual({ checked: false, recurring: true, dayOverride: null });
  });
});

describe("isBlockOpenSlot", () => {
  const slot = (plugin: string, key: string) => ({ plugin, def: { key, label: key, kind: "flag" as const, phase: "plan" as const } });
  it("recognises the core block's open flag only", () => {
    expect(isBlockOpenSlot(slot("core", "open"), "core/block")).toBe(true);
    expect(isBlockOpenSlot(slot("core", "other"), "core/block")).toBe(false);
    expect(isBlockOpenSlot(slot("running", "open"), "core/block")).toBe(false);
  });

  it("keeps the field in the grid of any other item type", () => {
    expect(isBlockOpenSlot(slot("core", "open"), "core/event")).toBe(false);
  });
});

describe("blockSummary", () => {
  it("writes done of all and the free time", () => {
    expect(blockSummary(makeBlockLoad("b", "2026-10-16", { linked_done: 2, linked_open: 3, free_min: 45, remaining_min: 90 }))).toBe("2 of 5 done · 45m free");
    expect(blockSummary(makeBlockLoad("b", "2026-10-16", { free_min: 90, remaining_min: 90 }))).toBe("1h 30m free");
  });

  it("leaves out the free time once the block is over, and the counts while nothing is linked", () => {
    expect(blockSummary(makeBlockLoad("b", "2026-10-13", { linked_done: 1, linked_open: 1, remaining_min: 0, free_min: 0 }))).toBe("1 of 2 done");
    expect(blockSummary(makeBlockLoad("b", "2026-10-13", { remaining_min: 0, free_min: 0 }))).toBeNull();
    expect(blockSummary(null)).toBeNull();
  });
});
