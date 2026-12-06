import { describe, expect, it } from "vitest";
import type { TaskFields } from "../lib/api";
import { createDemoApi } from "./demoApi";
import { demoClock } from "./clock";

/** Fields with just a text unless `extra` says otherwise. */
const fields = (text: string, extra: Partial<TaskFields> = {}): TaskFields => ({
  text,
  due: null,
  priority: null,
  estimate_min: null,
  ...extra,
});

/** The demo's today is Wednesday 14 October 2026: Tuesday's block is past, Friday's is ahead. */
const PAST = { item_id: "tue-deep", date: "2026-10-13" };
const AHEAD = { item_id: "fri-deep", date: "2026-10-16" };

describe("the demo's task commands", () => {
  it("adds a task with fields under a parent and returns trees with effective values", async () => {
    const api = createDemoApi();
    const root = await api.addTask(fields("Write report", { due: "2026-10-20", priority: "high", estimate_min: 120 }), null, null);
    const draft = await api.addTask(fields(" Draft ", { due: "2026-10-22", estimate_min: 45 }), root, null);
    const edit = await api.addTask(fields("Edit", { due: "2026-10-18", priority: "low" }), root, null);

    const todos = await api.listTodos();
    expect(todos.find((t) => t.id === draft)).toMatchObject({
      text: "Draft",
      parent_id: root,
      due: "2026-10-22",
      priority: null,
      estimate_min: 45,
      done_at: null,
    });

    const tree = (await api.todoGroups()).inbox_trees.find((n) => n.todo.id === root);
    expect(tree?.children.map((c) => c.todo.id)).toEqual([draft, edit]);
    const [draftNode, editNode] = tree?.children ?? [];
    // The parent's earlier deadline binds its parts; a child's earlier one stays its own.
    expect(draftNode).toMatchObject({ effective_due: "2026-10-20", effective_priority: "high" });
    expect(editNode).toMatchObject({ effective_due: "2026-10-18", effective_priority: "low" });
    // Parts are the open leaves' estimates; the stored guess stays.
    expect(tree).toMatchObject({ parts_min: 45, unestimated_parts: 1, effective_due: "2026-10-20" });
    expect(tree?.todo.estimate_min).toBe(120);
  });

  it("refuses bad fields without recording an undo step", async () => {
    const api = createDemoApi();
    const label = await api.nextUndoLabel();
    await expect(api.addTask(fields("  "), null, null)).rejects.toMatchObject({ code: "invalid" });
    await expect(api.addTask(fields("x", { estimate_min: 0 }), null, null)).rejects.toMatchObject({ code: "invalid" });
    await expect(api.addTask(fields("x", { due: "tomorrow" }), null, null)).rejects.toMatchObject({ code: "invalid" });
    await expect(api.addTask(fields("x", { due: "2026-02-30" }), null, null)).rejects.toMatchObject({ code: "invalid" });
    await expect(api.addTask(fields("x"), "nope", null)).rejects.toMatchObject({ code: "not_found" });
    expect(await api.nextUndoLabel()).toBe(label);
  });

  it("replaces the fields of a task as one undoable step", async () => {
    const api = createDemoApi();
    const id = await api.addTask(fields("Old", { due: "2026-10-20", priority: "low", estimate_min: 30 }), null, null);
    await api.updateTask(id, fields("New"));
    expect((await api.listTodos()).find((t) => t.id === id)).toMatchObject({ text: "New", due: null, priority: null, estimate_min: null });
    await api.updateTask(id, fields("New", { priority: "high", estimate_min: 15 }));
    expect((await api.undo())?.label).toContain("Edited");
    expect((await api.listTodos()).find((t) => t.id === id)).toMatchObject({ text: "New", priority: null, estimate_min: null });
    await expect(api.updateTask("nope", fields("x"))).rejects.toMatchObject({ code: "not_found" });
    await expect(api.updateTask(id, fields(" "))).rejects.toMatchObject({ code: "invalid" });
  });

  it("moves a todo with its subtree, refuses a cycle and undoes the move", async () => {
    const api = createDemoApi();
    const a = await api.addTask(fields("a"), null, null);
    const b = await api.addTask(fields("b"), a, null);
    const c = await api.addTask(fields("c"), b, null);
    const parentOf = async (id: string) => (await api.listTodos()).find((t) => t.id === id)?.parent_id;
    const label = await api.nextUndoLabel();

    await expect(api.setTodoParent(a, c)).rejects.toMatchObject({ code: "invalid" });
    await expect(api.setTodoParent(a, a)).rejects.toMatchObject({ code: "invalid" });
    await expect(api.setTodoParent(a, "nope")).rejects.toMatchObject({ code: "not_found" });
    expect(await parentOf(a)).toBeNull();
    expect(await api.nextUndoLabel()).toBe(label); // refused moves record no step

    await api.setTodoParent(b, null); // outdent: c comes along
    expect(await parentOf(b)).toBeNull();
    expect(await parentOf(c)).toBe(b);
    const roots = (await api.todoGroups()).inbox_trees.map((n) => n.todo.id);
    expect(roots).toEqual(expect.arrayContaining([a, b]));
    expect(roots).not.toContain(c);

    expect((await api.undo())?.label).toContain("Moved");
    expect(await parentOf(b)).toBe(a);
  });

  it("refuses a tree deeper than 32 levels", async () => {
    const api = createDemoApi();
    let parent: string | null = null;
    for (let depth = 1; depth <= 32; depth++) parent = await api.addTask(fields(`level ${depth}`), parent, null);
    await expect(api.addTask(fields("too deep"), parent, null)).rejects.toMatchObject({ code: "invalid" });
    const loose = await api.addTask(fields("loose"), null, null);
    await expect(api.setTodoParent(loose, parent)).rejects.toMatchObject({ code: "invalid" });
  });

  it("places a tree by its leaves' nearest links", async () => {
    const api = createDemoApi();
    const root = await api.addTask(fields("Report"), null, null);
    const a = await api.addTask(fields("Part A"), root, AHEAD);
    const b = await api.addTask(fields("Part B"), root, null);
    const where = async () => {
      const g = await api.todoGroups();
      return (["carried_trees", "inbox_trees", "scheduled_trees"] as const).find((k) => g[k].some((n) => n.todo.id === root));
    };
    // Part B is still in the pool.
    expect(await where()).toBe("inbox_trees");

    await api.linkTodo(b, PAST.item_id, PAST.date);
    expect(await where()).toBe("carried_trees");
    await api.linkTodo(b, AHEAD.item_id, AHEAD.date);
    expect(await where()).toBe("scheduled_trees");

    const tree = (await api.todoGroups()).scheduled_trees.find((n) => n.todo.id === root);
    expect(tree?.children.find((c) => c.todo.id === a)?.covered_by).toMatchObject({
      item_id: "fri-deep",
      date: "2026-10-16",
      block_title: "Deep work",
    });
    expect(tree?.covered_by).toBeNull();

    // A todo with an open child cannot be newly linked; once the child is done it can, and its past link carries the tree over.
    const kid = await api.addTask(fields("Kid"), a, null);
    const label = await api.nextUndoLabel();
    await expect(api.linkTodo(a, PAST.item_id, PAST.date)).rejects.toMatchObject({ code: "invalid" });
    expect(await api.nextUndoLabel()).toBe(label); // a refused link records no step
    await api.setTodoDone(kid, true);
    await api.linkTodo(a, PAST.item_id, PAST.date);
    expect(await where()).toBe("carried_trees");
  });

  it("refuses a link to a day the block does not occur on, without recording an undo step", async () => {
    const api = createDemoApi();
    const id = await api.addTask(fields("Prep"), null, null);
    const label = await api.nextUndoLabel();
    const wrongDay = { item_id: AHEAD.item_id, date: "2026-10-17" };
    await expect(api.addTask(fields("x"), null, wrongDay)).rejects.toMatchObject({ code: "not_an_occurrence" });
    await expect(api.addTodoToBlock("x", wrongDay.item_id, wrongDay.date)).rejects.toMatchObject({ code: "not_an_occurrence" });
    await expect(api.linkTodo(id, wrongDay.item_id, wrongDay.date)).rejects.toMatchObject({ code: "not_an_occurrence" });
    await expect(api.linkTodo(id, AHEAD.item_id, "2026-02-30")).rejects.toMatchObject({ code: "invalid" });
    await expect(api.linkTodo(id, "nope", AHEAD.date)).rejects.toMatchObject({ code: "not_found" });
    expect(await api.nextUndoLabel()).toBe(label);
    expect((await api.listTodos()).map((t) => t.text)).not.toContain("x");
  });

  it("completes down, reopens up, stamps done_at from the clock and clears done root trees only", async () => {
    const api = createDemoApi();
    const root = await api.addTask(fields("Root"), null, null);
    const kid = await api.addTask(fields("Kid"), root, null);
    const other = await api.addTask(fields("Other"), root, null);
    const done = (id: string) => api.listTodos().then((all) => all.find((t) => t.id === id));

    await api.setTodoDone(kid, true);
    expect(await done(kid)).toMatchObject({ done: true, done_at: demoClock().getTime() });
    expect((await done(root))?.done).toBe(false); // the last open child is still open
    const label = await api.nextUndoLabel();
    await api.setTodoDone(kid, true); // already done: nothing changes, no undo step
    expect(await api.nextUndoLabel()).toBe(label);

    await api.setTodoDone(root, true); // down: Other is completed, Kid keeps its time
    expect(await done(other)).toMatchObject({ done: true, done_at: demoClock().getTime() });
    expect((await api.todoGroups()).done_recent_trees.map((n) => n.todo.id)).toContain(root);

    await api.setTodoDone(kid, false); // up: the done root reopens
    expect(await done(root)).toMatchObject({ done: false, done_at: null });
    expect((await done(other))?.done).toBe(true);

    // Clear removes the seed's done root tree; Other stays, done, in its open tree.
    expect(await api.clearDoneTodos()).toBe(1);
    expect(await done(other)).toMatchObject({ done: true });
  });

  it("deletes a whole subtree as one undo step", async () => {
    const api = createDemoApi();
    const root = await api.addTask(fields("Root"), null, null);
    await api.addTask(fields("Kid"), root, null);
    const before = (await api.listTodos()).length;
    await api.deleteTodo(root);
    expect(await api.listTodos()).toHaveLength(before - 2);
    await api.undo();
    expect(await api.listTodos()).toHaveLength(before);
  });

  it("gives search hits their path and covering link", async () => {
    const api = createDemoApi();
    const root = await api.addTask(fields("Quarterly report"), null, AHEAD);
    await api.addTask(fields("Outline chapters"), root, null);
    const { hits } = await api.search("chapters");
    const hit = hits.find((h) => h.type === "todo");
    expect(hit).toMatchObject({
      path: ["Quarterly report"],
      covered_by: { item_id: "fri-deep", date: "2026-10-16", block_title: "Deep work" },
    });
  });
});

describe("the demo's split threshold", () => {
  it("is 90 minutes until set, can be off, refuses out-of-range values and is not an undo step", async () => {
    const api = createDemoApi();
    expect(await api.todoSettings()).toEqual({ split_threshold_min: 90 });
    const before = await api.nextUndoLabel();

    await api.setTodoSplitThreshold(15);
    expect(await api.todoSettings()).toEqual({ split_threshold_min: 15 });
    await api.setTodoSplitThreshold(480);
    await api.setTodoSplitThreshold(null);
    expect(await api.todoSettings()).toEqual({ split_threshold_min: null });

    for (const bad of [0, 14, 481, 90.5]) {
      await expect(api.setTodoSplitThreshold(bad)).rejects.toMatchObject({ code: "invalid" });
    }
    expect(await api.todoSettings()).toEqual({ split_threshold_min: null });
    expect(await api.nextUndoLabel()).toBe(before);

    // An undo of a calendar edit leaves the setting alone.
    await api.addTodo("Something");
    await api.undo();
    expect(await api.todoSettings()).toEqual({ split_threshold_min: null });
  });
});

describe("the demo's task lines", () => {
  it("reads a line against the demo's today (Wednesday 14 October), under a parent and linked, as one undo step", async () => {
    const api = createDemoApi();
    const root = (await api.addTaskLine("Write report due fri !high 1h30", null, null)).id;
    expect((await api.listTodos()).find((t) => t.id === root)).toMatchObject({
      text: "Write report",
      due: "2026-10-16",
      priority: "high",
      estimate_min: 90,
      parent_id: null,
    });

    const added = await api.addTaskLine("Outline tomorrow due 10/20 20m", root, AHEAD);
    expect(added.warnings).toEqual([]);
    expect((await api.listTodos()).find((t) => t.id === added.id)).toMatchObject({
      text: "Outline tomorrow",
      due: "2026-10-20",
      estimate_min: 20,
      parent_id: root,
      link: AHEAD,
    });
    expect(await api.nextUndoLabel()).toContain("Added todo");
    await api.undo();
    expect((await api.listTodos()).some((t) => t.id === added.id)).toBe(false);
    expect((await api.listTodos()).some((t) => t.id === root)).toBe(true);
  });

  it("keeps what it cannot use in the text, with a warning, and refuses a line with no text", async () => {
    const api = createDemoApi();
    const added = await api.addTaskLine("Plan 0m", null, null);
    expect(added.warnings).toHaveLength(1);
    expect((await api.listTodos()).find((t) => t.id === added.id)?.text).toBe("Plan 0m");
    await expect(api.addTaskLine("due fri !high", null, null)).rejects.toMatchObject({ code: "invalid" });
    await expect(api.addTaskLine("x", "nope", null)).rejects.toMatchObject({ code: "not_found" });
  });
});
