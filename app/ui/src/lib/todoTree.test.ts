import { describe, expect, it } from "vitest";
import { MIDNIGHT, makeNode, makeTodo, treesOf } from "../test/todoFixtures";
import { type TodoLists } from "./todos";
import { allTodoIds, ancestorIds, blockEndsBetween, blockTrees, findNode, isPoolLeaf, linkableNodes, parentIdOf } from "./todoTree";

const TODOS = [
  makeTodo("report", { text: "Write report" }),
  makeTodo("draft", { text: "Draft", parent_id: "report" }),
  makeTodo("intro", { text: "Intro", parent_id: "draft", estimate_min: 45 }),
  makeTodo("done", { text: "Done part", parent_id: "report", done: true }),
  makeTodo("loose", { text: "Loose" }),
];

const lists = (todos = TODOS): TodoLists => ({
  carried: [],
  inbox: treesOf(todos),
  scheduled: [],
  done_recent: [],
  open_count: 0,
  done_count: 0,
});

describe("walking", () => {
  it("lists every id and the ancestors of one, root first", () => {
    expect([...allTodoIds(lists())].sort()).toEqual(["done", "draft", "intro", "loose", "report"]);
    expect(ancestorIds(lists(), "intro")).toEqual(["report", "draft"]);
    expect(ancestorIds(lists(), "report")).toEqual([]);
    expect(ancestorIds(lists(), "missing")).toEqual([]);
  });

  it("knows the parent of a todo in the lists, null for a root and undefined for a stranger", () => {
    expect(parentIdOf(lists(), "intro")).toBe("draft");
    expect(parentIdOf(lists(), "report")).toBeNull();
    expect(parentIdOf(lists(), "missing")).toBeUndefined();
  });
});

describe("linkableNodes", () => {
  it("offers open nodes without open children, with their path", () => {
    const found = linkableNodes(lists(), MIDNIGHT);
    expect(found.map((l) => [l.node.id, l.path])).toEqual([
      ["intro", ["Write report", "Draft"]],
      ["loose", []],
    ]);
  });

  it("does not offer a node that a link covers", () => {
    const covered = [
      makeTodo("a", { text: "A", link: { item_id: "blk", date: "2026-10-20" } }),
      makeTodo("b", { text: "B", parent_id: "a" }),
    ];
    const items = [{ id: "blk", title: "Block", start_min: 540 }] as never;
    const all: TodoLists = { ...lists(), inbox: treesOf(covered, "2026-10-14", items) };
    expect(linkableNodes(all, MIDNIGHT)).toEqual([]);
  });

  it("lists them in fill order: due date (overdue as today, none last), then priority, then place", () => {
    const todos = [
      makeTodo("none", { text: "No date" }),
      makeTodo("later", { text: "Later", due: "2026-10-20" }),
      makeTodo("late-low", { text: "Late low", due: "2026-10-01", priority: "low" }),
      makeTodo("today-high", { text: "Today high", due: "2026-10-14", priority: "high" }),
      makeTodo("none-high", { text: "No date high", priority: "high" }),
      makeTodo("late", { text: "Late", due: "2026-10-02" }),
    ];
    // Overdue counts as today, so the three dated today or earlier are told apart by priority.
    expect(linkableNodes(lists(todos), MIDNIGHT).map((l) => l.node.id)).toEqual([
      "today-high",
      "late",
      "late-low",
      "later",
      "none-high",
      "none",
    ]);
  });

  it("offers a leaf that only a past link covers, but not one a link ahead covers", () => {
    const past = { item_id: "blk", date: "2026-10-12", block_title: "Work", block_start_min: 540, block_end_min: 600 };
    const ahead = { ...past, date: "2026-10-16" };
    const carried = [
      makeNode(makeTodo("missed", { text: "Missed", link: { item_id: "blk", date: "2026-10-12" } }), { covered_by: past }),
      makeNode(makeTodo("booked", { text: "Booked", link: { item_id: "blk", date: "2026-10-16" } }), { covered_by: ahead }),
    ];
    const all: TodoLists = { ...lists([]), carried };
    expect(linkableNodes(all, MIDNIGHT).map((l) => l.node.id)).toEqual(["missed"]);
  });
});

describe("blockTrees", () => {
  const BLOCK = { itemId: "blk", date: "2026-10-16" };
  const link = (itemId = "blk") => ({ item_id: itemId, date: "2026-10-16" });

  it("shows a linked todo with its subtree, minus parts linked to another block, as plain copies", () => {
    const todos = [
      makeTodo("talk", { text: "Talk", link: link() }),
      makeTodo("slides", { text: "Slides", parent_id: "talk" }),
      makeTodo("notes", { text: "Notes", parent_id: "talk", link: link("other") }),
    ];
    const source = lists(todos);
    const trees = blockTrees([todos[0] ?? makeTodo("x")], source, BLOCK);
    expect(trees.map((n) => n.id)).toEqual(["talk"]);
    expect(trees[0]?.children.map((n) => n.id)).toEqual(["slides"]);
    expect(trees[0]).not.toBe(source.inbox[0]);
    expect(trees[0]?.todo).not.toBe(source.inbox[0]?.todo);
  });

  it("shows a linked part only inside its linked parent", () => {
    const todos = [
      makeTodo("talk", { text: "Talk", link: link() }),
      makeTodo("slides", { text: "Slides", parent_id: "talk", link: link() }),
    ];
    const trees = blockTrees(todos, lists(todos), BLOCK);
    expect(trees.map((n) => n.id)).toEqual(["talk"]);
    expect(trees[0]?.children.map((n) => n.id)).toEqual(["slides"]);
  });

  it("shows a linked todo only inside a linked grandparent too", () => {
    const todos = [
      makeTodo("talk", { text: "Talk", link: link() }),
      makeTodo("slides", { text: "Slides", parent_id: "talk" }),
      makeTodo("charts", { text: "Charts", parent_id: "slides", link: link() }),
    ];
    const trees = blockTrees([todos[0] ?? makeTodo("x"), todos[2] ?? makeTodo("y")], lists(todos), BLOCK);
    expect(trees.map((n) => n.id)).toEqual(["talk"]);
    expect(trees[0]?.children[0]?.children.map((n) => n.id)).toEqual(["charts"]);
  });

  it("stands a linked todo alone when the lists do not have it (a done tree beyond the recent ones)", () => {
    const old = makeTodo("old", { text: "Old", done: true, due: "2026-10-01", link: link() });
    const [node] = blockTrees([old], lists([]), BLOCK);
    expect(node).toMatchObject({ id: "old", children: [], effective_due: "2026-10-01", effective_priority: "normal" });
    expect(blockTrees([old], null, BLOCK)).toHaveLength(1);
  });
});

describe("findNode and isPoolLeaf", () => {
  it("finds a node with the texts of its ancestors", () => {
    const found = findNode(lists(), "intro");
    expect(found?.node.id).toBe("intro");
    expect(found?.path).toEqual(["Write report", "Draft"]);
    expect(findNode(lists(), "loose")?.path).toEqual([]);
    expect(findNode(lists(), "missing")).toBeUndefined();
  });

  it("takes open leaves that no link ahead covers, and carried ones", () => {
    const l = lists();
    const node = (id: string) => findNode(l, id)?.node;
    expect(isPoolLeaf(node("intro")!, MIDNIGHT)).toBe(true);
    expect(isPoolLeaf(node("loose")!, MIDNIGHT)).toBe(true);
    expect(isPoolLeaf(node("draft")!, MIDNIGHT)).toBe(false); // has an open child
    expect(isPoolLeaf(node("done")!, MIDNIGHT)).toBe(false);
    const covered = (date: string) =>
      makeNode(makeTodo("x"), { covered_by: { item_id: "b", date, block_title: "B", block_start_min: 540, block_end_min: 600 } });
    expect(isPoolLeaf(covered("2026-10-14"), MIDNIGHT)).toBe(false); // today
    expect(isPoolLeaf(covered("2026-10-13"), MIDNIGHT)).toBe(true); // carried over
  });
});

describe("blockEndsBetween", () => {
  const block = (date: string, end: number) => ({ item_id: "b", date, block_title: "B", block_start_min: end - 60, block_end_min: end });
  const withBlock = (date: string, end: number, extra = {}): TodoLists => ({
    ...lists([]),
    scheduled: [makeNode(makeTodo("x", { link: { item_id: "b", date }, ...extra }), { covered_by: block(date, end) })],
  });

  it("finds a block of an open todo that ends after the first minute and up to the second", () => {
    const l = withBlock("2026-10-14", 600);
    expect(blockEndsBetween(l, "2026-10-14", 599, 600)).toBe(true);
    expect(blockEndsBetween(l, "2026-10-14", 600, 601)).toBe(false);
    expect(blockEndsBetween(l, "2026-10-14", 500, 599)).toBe(false);
  });

  it("counts a block from yesterday that ends after midnight, but not one that ended already", () => {
    expect(blockEndsBetween(withBlock("2026-10-13", 1500), "2026-10-14", 0, 60)).toBe(true);
    expect(blockEndsBetween(withBlock("2026-10-13", 1000), "2026-10-14", 0, 60)).toBe(false);
  });

  it("ignores done todos", () => {
    expect(blockEndsBetween(withBlock("2026-10-14", 600, { done: true }), "2026-10-14", 599, 600)).toBe(false);
  });
});
