import { describe, expect, it } from "vitest";
import { TODAY, makeTodo } from "../test/todoFixtures";
import { todoForest } from "./todoTree";

const link = { item_id: "gone", date: "2026-10-15" };

describe("the demo's todo forest", () => {
  it("exposes each todo's derived values in creation order", () => {
    const todos = [
      makeTodo("child", { parent_id: "root", due: "2026-10-20" }),
      makeTodo("root", { due: "2026-10-18", priority: "high", link }),
      makeTodo("other"),
    ];
    const { derived } = todoForest({ items: [], todos }, TODAY, 0);
    expect([...derived.keys()]).toEqual(["child", "root", "other"]);
    const child = derived.get("child");
    expect([child?.due, child?.priority, child?.cover?.id, child?.openLeaf]).toEqual(["2026-10-18", "high", "root", true]);
    expect(derived.get("root")?.openLeaf).toBe(false);
  });

  it("lets a link whose block is gone cover its leaf, as the store does", () => {
    const todos = [makeTodo("linked", { link }), makeTodo("carried", { link: { ...link, date: "2026-10-01" } })];
    const forest = todoForest({ items: [], todos }, TODAY, 0);
    // Covered from a day to come: not in the inbox. A past one still counts as carried over.
    expect(forest.inbox).toEqual([]);
    expect(forest.carried.map((n) => n.todo.id)).toEqual(["carried"]);
    expect(forest.scheduled.map((n) => n.todo.id)).toEqual(["linked"]);
  });

  it("treats a todo whose parent does not exist as a root", () => {
    const forest = todoForest({ items: [], todos: [makeTodo("orphan", { parent_id: "missing" })] }, TODAY, 0);
    expect(forest.inbox.map((n) => n.todo.id)).toEqual(["orphan"]);
    expect(forest.derived.get("orphan")?.openLeaf).toBe(true);
  });
});
