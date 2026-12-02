import { describe, expect, it } from "vitest";
import type { CoveringLink, TodoGroups } from "./api";
import { TODAY, emptyGroups, makeNode, makeTodo } from "../test/todoFixtures";
import { blockEnded, blockLabel, coveringLabel, keyGroups, todosButtonLabel } from "./todos";

const cover = (date: string, start: number, title = "Deep work"): CoveringLink => ({
  item_id: "b",
  date,
  block_title: title,
  block_start_min: start,
  block_end_min: start + 60,
});

describe("blockLabel", () => {
  it("is the title, the short day and the start time within the current week", () => {
    expect(blockLabel("Essay draft", "2026-10-14", 840, TODAY)).toBe("Essay draft, Wed 2pm");
    expect(blockLabel("Deep work", "2026-10-16", 570, TODAY)).toBe("Deep work, Fri 9:30am");
    expect(blockLabel("Deep work", "2026-10-12", 540, TODAY)).toBe("Deep work, Mon 9am");
    expect(blockLabel("Deep work", "2026-10-18", 540, TODAY)).toBe("Deep work, Sun 9am");
  });

  it("adds the date outside the current week, before and after", () => {
    expect(blockLabel("Review", "2026-10-22", 540, TODAY)).toBe("Review, Thu Oct 22 9am");
    expect(blockLabel("Deep work", "2026-10-11", 540, TODAY)).toBe("Deep work, Sun Oct 11 9am");
    expect(blockLabel("Deep work", "2026-10-19", 540, TODAY)).toBe("Deep work, Mon Oct 19 9am");
  });

  it("can leave the time out", () => {
    expect(blockLabel("Deep work", "2026-10-13", 540, TODAY, false)).toBe("Deep work, Tue");
    expect(blockLabel("Deep work", "2026-10-06", 540, TODAY, false)).toBe("Deep work, Tue Oct 6");
  });

  it("labels a covering link with its block's date", () => {
    expect(coveringLabel(cover("2026-10-13", 540), TODAY)).toBe("Deep work, Tue 9am");
    expect(coveringLabel(cover("2026-10-13", 540), TODAY, false)).toBe("Deep work, Tue");
  });
});

describe("todosButtonLabel", () => {
  it("shows the open count when there is one", () => {
    expect(todosButtonLabel(0)).toBe("Todos");
    expect(todosButtonLabel(3)).toBe("Todos (3)");
  });
});

describe("keyGroups", () => {
  it("takes the tree lists in the backend's order and gives every node, at any depth, the id of its todo", () => {
    const leaf = makeNode(makeTodo("leaf", { parent_id: "a" }));
    const a = makeNode(makeTodo("a"), { children: [leaf] });
    const groups: TodoGroups = emptyGroups({
      carried_trees: [makeNode(makeTodo("x"))],
      scheduled_trees: [makeNode(makeTodo("b")), a],
      open_count: 3,
      done_count: 2,
    });
    const keyed = keyGroups(groups);
    expect(keyed.scheduled.map((n) => n.id)).toEqual(["b", "a"]);
    expect(keyed.scheduled[1]?.children.map((n) => n.id)).toEqual(["leaf"]);
    expect(keyed.carried.map((n) => n.id)).toEqual(["x"]);
    expect(keyed.inbox).toEqual([]);
    expect(keyed.open_count).toBe(3);
    expect(keyed.done_count).toBe(2);
  });
});

describe("blockEnded", () => {
  const at = (now: number) => ({ today: TODAY, now });

  it("is true for a block on a past day", () => {
    expect(blockEnded(cover("2026-10-13", 540), at(0))).toBe(true);
  });

  it("is false before the end and true from the end on, for a block today", () => {
    const block = cover("2026-10-14", 540); // 9am to 10am
    expect(blockEnded(block, at(599))).toBe(false);
    expect(blockEnded(block, at(600))).toBe(true);
    expect(blockEnded(block, at(601))).toBe(true);
  });

  it("is false for a block on a later day", () => {
    expect(blockEnded(cover("2026-10-15", 0), at(1440))).toBe(false);
  });

  it("ends a block that runs over midnight on the next day", () => {
    const night = { ...cover("2026-10-13", 1380), block_end_min: 1500 }; // 11pm to 1am
    expect(blockEnded(night, at(59))).toBe(false);
    expect(blockEnded(night, at(60))).toBe(true);
  });
});
