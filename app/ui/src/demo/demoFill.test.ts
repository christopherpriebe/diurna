import { describe, expect, it } from "vitest";
import type { Api } from "../lib/api";
import { createDemoApi } from "./demoApi";

/**
 * The demo's today is Wednesday 14 October 2026, 2:20pm. The sample week has
 * Deep work on Thursday 1pm to 3pm (120 minutes) and on Friday 9am to noon
 * (180 minutes). Both are weekly series, so the next week has them too (22 and
 * 23 October, inside the fill's 14 days), and next week's blocks already hold
 * "Prepare the review slides" (90 minutes, Thursday) and "Write the offsite
 * agenda" (75, Friday). The sample itself opens both series for todos and
 * estimates more todos (see "the sample's own plan"); the tests of the fill's
 * rules start from `plainSample`, the sample as it was before that: both
 * series closed and three estimated leaves in the inbox, "Intro and summary"
 * (45 minutes, due Friday, high), "Results" (90, due Friday, high) and "Renew
 * passport" (120, no due date).
 */
const THU = { item_id: "thu-deep", date: "2026-10-15" };
const FRI = { item_id: "fri-deep", date: "2026-10-16" };

/** The sample's todos that gained an estimate or came with the seeded plan, and what they were before: no estimate, or not there. */
const ESTIMATED_LATER = [
  ["t-ana", "Ask Ana what to bring on Saturday"],
  ["t-physio", "Book physio follow-up"],
  ["t-missed", "Finish the second section"],
] as const;

/** The demo api with the Thursday and Friday blocks closed and only the three first leaves estimated. */
async function plainSample(): Promise<Api> {
  const api = createDemoApi();
  for (const block of [THU, FRI]) {
    await api.setPluginField({ item_id: block.item_id, date: null, plugin: "core", key: "open", phase: "plan" }, { flag: false });
  }
  for (const [id, text] of ESTIMATED_LATER) await api.updateTask(id, { text, due: null, priority: null, estimate_min: null });
  await api.deleteTodo("t-offsite");
  return api;
}

/** {@link plainSample} with the Thursday and Friday blocks switched on for todos (series level). */
async function openWeek(): Promise<Api> {
  const api = await plainSample();
  for (const block of [THU, FRI]) {
    await api.setPluginField({ item_id: block.item_id, date: null, plugin: "core", key: "open", phase: "plan" }, { flag: true });
  }
  return api;
}

/** Where each todo of the plan goes, as `todo -> item`. */
const placed = async (api: Api) => (await api.fillPlan()).assignments.map((a) => `${a.todo_id} -> ${a.item_id}`);

describe("the demo's fill plan", () => {
  it("is empty while no block is open", async () => {
    const plan = await (await plainSample()).fillPlan();
    expect(plan.assignments).toEqual([]);
    expect(plan.blocks).toEqual([]);
    // Every estimated leaf in the pool is left out, for want of a block.
    expect(plan.unplaced.map((n) => [n.todo_id, n.reason])).toEqual([
      ["t-report-intro", "no_space_before_due"],
      ["t-report-results", "no_space_before_due"],
      ["t-passport", "no_space"],
    ]);
  });

  it("places the pool's estimated leaves by due date into the open blocks", async () => {
    const api = await openWeek();
    const plan = await api.fillPlan();
    // The series repeat: next week's days are targets too, with the work already planned into them subtracted.
    expect(plan.blocks.map((b) => [b.item_id, b.date, b.remaining_min, b.free_min])).toEqual([
      ["thu-deep", "2026-10-15", 120, 120],
      ["fri-deep", "2026-10-16", 180, 180],
      ["thu-deep", "2026-10-22", 120, 30],
      ["fri-deep", "2026-10-23", 180, 105],
    ]);
    // Intro (45) and Results (90) are due Friday: Intro takes Thursday, Results no longer fits there and goes to Friday.
    // Passport (120) is bigger than the room any block has left (90 on Friday, 30 and 105 next week), so it is no_space.
    expect(plan.assignments).toEqual([
      { todo_id: "t-report-intro", item_id: "thu-deep", date: "2026-10-15", minutes: 45, late: false },
      { todo_id: "t-report-results", item_id: "fri-deep", date: "2026-10-16", minutes: 90, late: false },
    ]);
    expect(plan.unplaced).toEqual([{ todo_id: "t-passport", reason: "no_space" }]);
    // Reading the plan stores nothing.
    expect((await api.listTodos()).filter((t) => t.link?.date === "2026-10-15")).toEqual([]);
  });

  it("reads a day's override over the series-level flag, for that day only", async () => {
    const api = await openWeek();
    await api.setPluginField({ item_id: "thu-deep", date: "2026-10-15", plugin: "core", key: "open", phase: "plan" }, { flag: false });
    expect((await api.fillPlan()).blocks.map((b) => [b.item_id, b.date])).toEqual([
      ["fri-deep", "2026-10-16"],
      ["thu-deep", "2026-10-22"],
      ["fri-deep", "2026-10-23"],
    ]);
  });

  it("leaves out a block that has ended and counts a block in progress from now", async () => {
    const api = await plainSample();
    for (const id of ["wed-deep", "wed-essay"]) await api.setPluginField({ item_id: id, date: null, plugin: "core", key: "open", phase: "plan" }, { flag: true });
    // Deep work ended at 11am; Essay draft runs 2pm to 4pm and it is 2:20pm.
    const plan = await api.fillPlan();
    expect(plan.blocks.map((b) => [b.item_id, b.remaining_min])).toEqual([["wed-essay", 100]]);
  });

  it("subtracts the remaining estimates of the work already linked", async () => {
    const api = await openWeek();
    const passport = "t-passport";
    await api.linkTodo(passport, THU.item_id, THU.date);
    const plan = await api.fillPlan();
    const thu = plan.blocks.find((b) => b.item_id === "thu-deep");
    expect(thu).toMatchObject({ assigned_min: 120, free_min: 0, linked_open: 1 });
    // Thursday is full, so everything goes to Friday: 45 + 90 fit its 180 minutes.
    expect(plan.assignments.map((a) => a.item_id)).toEqual(["fri-deep", "fri-deep"]);
  });

  it("does not offer a todo that a link to today or later covers, but offers a carried one", async () => {
    const api = await openWeek();
    // "Finish the second section" is linked to Tuesday's block, a past day, so it is carried over: in the pool once it has an estimate.
    await api.updateTask("t-missed", { text: "Finish the second section", due: null, priority: null, estimate_min: 30 });
    expect((await placed(api)).some((p) => p.startsWith("t-missed"))).toBe(true);
    // "Send the outline to Maya" is linked to Friday's block: covered, so never proposed.
    await api.updateTask("t-fri", { text: "Send the outline to Maya", due: null, priority: null, estimate_min: 15 });
    expect((await placed(api)).some((p) => p.startsWith("t-fri"))).toBe(false);
  });

  it("counts a block that ended earlier today as missed: carried over, in the pool, and offered a later block today", async () => {
    const api = await plainSample();
    const block = (title: string, start_min: number, dur_min: number) =>
      api.createItem({ type_id: "core/block", title, date: "2026-10-14", start_min, dur_min, recur: null, until: null });
    // The demo's now is 2:20pm: the morning block is over, the one from 2pm to 3pm is running, the evening one is ahead.
    const [morning, running, evening] = [await block("Morning", 540, 60), await block("Running", 840, 60), await block("Evening", 1080, 60)];
    await api.setPluginField({ item_id: evening, date: null, plugin: "core", key: "open", phase: "plan" }, { flag: true });
    // Due today and high priority, so the fill takes them before the sample's own todos.
    const task = (text: string, link: { item_id: string; date: string }) =>
      api.addTask({ text, due: "2026-10-14", priority: "high", estimate_min: 30 }, null, link);
    const missed = await task("Missed", { item_id: morning, date: "2026-10-14" });
    const underway = await task("Underway", { item_id: running, date: "2026-10-14" });

    // Missed is back in the pool and gets the evening block; Underway is still covered by its running block.
    const plan = await api.fillPlan();
    expect(plan.assignments.filter((a) => [missed, underway].includes(a.todo_id)).map((a) => [a.todo_id, a.item_id, a.date])).toEqual([
      [missed, evening, "2026-10-14"],
    ]);
    // The sidebar agrees: Missed is carried over, Underway scheduled.
    const groups = await api.todoGroups();
    expect(groups.carried_trees.map((n) => n.todo.id)).toContain(missed);
    expect(groups.carried_trees.map((n) => n.todo.id)).not.toContain(underway);
    expect(groups.scheduled_trees.map((n) => n.todo.id)).toContain(underway);
    expect(groups.carried_trees.find((n) => n.todo.id === missed)?.covered_by).toMatchObject({ block_title: "Morning", block_end_min: 600 });
  });
});

describe("the sample's own plan", () => {
  it("opens the Thursday and Friday Deep work series and fills them, with a todo left over for each reason", async () => {
    const api = createDemoApi();
    const plan = await api.fillPlan();
    expect(plan.blocks.map((b) => [b.item_id, b.date, b.title, b.open])).toEqual([
      ["thu-deep", "2026-10-15", "Deep work", true],
      ["fri-deep", "2026-10-16", "Deep work", true],
      ["thu-deep", "2026-10-22", "Deep work", true],
      ["fri-deep", "2026-10-23", "Deep work", true],
    ]);
    expect(plan.assignments.map((a) => [a.todo_id, a.item_id, a.late])).toEqual([
      ["t-report-intro", "thu-deep", false],
      ["t-report-results", "fri-deep", false],
      ["t-missed", "thu-deep", false],
      ["t-ana", "thu-deep", false],
      ["t-physio", "thu-deep", false],
    ]);
    // The offsite is longer than any block; the passport would fit an empty block, but every block has less room left.
    expect(plan.unplaced).toEqual([
      { todo_id: "t-offsite", reason: "too_big" },
      { todo_id: "t-passport", reason: "no_space" },
    ]);
  });

  it("keeps the Thursday and Friday Deep work as weekly series that are open at series level", async () => {
    const api = createDemoApi();
    for (const id of ["thu-deep", "fri-deep"]) {
      expect(await api.getItem(id)).toMatchObject({ recur: "weekly", until: null });
      const open = (await api.pluginFields(id, null)).flatMap((p) => p.plan).find((f) => f.key === "open");
      expect(open?.value).toEqual({ flag: true });
    }
    // The other Deep work blocks are one-offs.
    expect(await api.getItem("tue-deep")).toMatchObject({ recur: null });
  });

  it("leaves a todo without an estimate out of the plan altogether", async () => {
    const plan = await createDemoApi().fillPlan();
    const named = [...plan.assignments.map((a) => a.todo_id), ...plan.unplaced.map((u) => u.todo_id)];
    expect(named).not.toContain("t-focus");
  });
});

describe("applying the demo's plan", () => {
  it("links the plan as one undo step, rechecked against the current plan", async () => {
    const api = await openWeek();
    const plan = await api.fillPlan();
    const label = await api.nextUndoLabel();
    const stale = { todo_id: "t-passport", item_id: "fri-deep", date: "2026-10-16", minutes: 120, late: false };

    const applied = await api.applyFill([...plan.assignments, stale]);
    expect(applied.linked).toEqual(plan.assignments);
    expect(applied.skipped).toEqual([stale]);
    const links = Object.fromEntries((await api.listTodos()).map((t) => [t.id, t.link]));
    expect(links["t-report-intro"]).toEqual({ item_id: "thu-deep", date: "2026-10-15" });
    expect(links["t-report-results"]).toEqual({ item_id: "fri-deep", date: "2026-10-16" });
    expect(links["t-passport"]).toBeNull();
    expect(await api.nextUndoLabel()).toBe("Plan todos into blocks");

    // What was applied is covered now, so the plan has moved on.
    expect(await placed(api)).toEqual([]);

    // One undo takes both links back.
    expect(await api.undo()).toMatchObject({ label: "Plan todos into blocks" });
    expect(await api.nextUndoLabel()).toBe(label);
    expect(await api.fillPlan()).toEqual(plan);
  });

  it("links a todo once and records no step when nothing applies", async () => {
    const api = await openWeek();
    const [first] = (await api.fillPlan()).assignments;
    expect(first).toBeDefined();
    const label = await api.nextUndoLabel();
    const other = { ...first, item_id: "fri-deep", date: "2026-10-16" } as NonNullable<typeof first>;

    const applied = await api.applyFill([other, { ...other, item_id: "nope" }]);
    expect(applied.linked).toEqual([]);
    expect(applied.skipped).toHaveLength(2);
    expect(await api.nextUndoLabel()).toBe(label);

    const twice = await api.applyFill([first as NonNullable<typeof first>, first as NonNullable<typeof first>]);
    expect(twice.linked).toEqual([first]);
    expect(twice.skipped).toEqual([first]);
  });

  it("refuses a malformed date and links nothing", async () => {
    const api = await openWeek();
    const plan = await api.fillPlan();
    const label = await api.nextUndoLabel();
    await expect(api.applyFill([...plan.assignments, { ...(plan.assignments[0] as object), date: "soon" } as never])).rejects.toMatchObject({
      code: "invalid",
    });
    expect(await api.nextUndoLabel()).toBe(label);
    expect(await api.fillPlan()).toEqual(plan);
  });
});

describe("declining a block in the demo", () => {
  it("offers the next block, and undoing the skip offers the first one again", async () => {
    const api = await openWeek();
    const before = await api.fillPlan();
    expect(before.assignments[0]).toMatchObject({ todo_id: "t-report-intro", item_id: "thu-deep" });

    await api.skipFill("t-report-intro", "thu-deep", "2026-10-15");
    expect(await api.nextUndoLabel()).toBe("Not in this block");
    const after = await api.fillPlan();
    expect(after.assignments.find((a) => a.todo_id === "t-report-intro")).toMatchObject({ item_id: "fri-deep" });
    // Only that todo is steered; Thursday is still offered to the others and still looked at.
    expect(after.blocks).toEqual(before.blocks);

    await api.undo();
    expect(await api.fillPlan()).toEqual(before);
  });

  it("is idempotent and checks its arguments", async () => {
    const api = await openWeek();
    await api.skipFill("t-passport", "thu-deep", "2026-10-15");
    const label = await api.nextUndoLabel();
    await api.skipFill("t-passport", "thu-deep", "2026-10-15");
    expect(await api.nextUndoLabel()).toBe(label);
    await expect(api.skipFill("t-passport", "thu-deep", "someday")).rejects.toMatchObject({ code: "invalid" });
    await expect(api.skipFill("nope", "thu-deep", "2026-10-15")).rejects.toMatchObject({ code: "not_found" });
    await expect(api.skipFill("t-passport", "nope", "2026-10-15")).rejects.toMatchObject({ code: "not_found" });
  });

  it("applies to one day of a series and leaves the other days", async () => {
    const api = await plainSample();
    const id = await api.createItem({
      type_id: "core/block",
      title: "Study",
      date: "2026-10-15",
      start_min: 600,
      dur_min: 240,
      recur: "daily",
      until: null,
    });
    await api.setPluginField({ item_id: id, date: null, plugin: "core", key: "open", phase: "plan" }, { flag: true });
    const todo = await api.addTask({ text: "Read", due: null, priority: null, estimate_min: 30 }, null, null);
    const offered = async () => (await api.fillPlan()).assignments.find((a) => a.todo_id === todo);
    expect(await offered()).toMatchObject({ item_id: id, date: "2026-10-15" });
    await api.skipFill(todo, id, "2026-10-15");
    expect(await offered()).toMatchObject({ item_id: id, date: "2026-10-16" });
    await api.undo();
    expect(await offered()).toMatchObject({ item_id: id, date: "2026-10-15" });
  });
});

describe("the demo's block loads", () => {
  it("counts the leaves a block covers and what is left of it", async () => {
    const api = await openWeek();
    await api.linkTodo("t-passport", "thu-deep", "2026-10-15");
    const loads = await api.blockLoads("2026-10-13", "2026-10-16");
    const tue = loads.find((l) => l.item_id === "tue-deep");
    // Tuesday's block: the missed and the sources leaves are open, the outline is done; it is over.
    expect(tue).toMatchObject({ open: false, linked_open: 2, linked_done: 1, remaining_min: 0, free_min: 0 });
    const thu = loads.find((l) => l.item_id === "thu-deep");
    expect(thu).toMatchObject({ open: true, start_min: 780, end_min: 900, planned_min: 120, remaining_min: 120, assigned_min: 120, free_min: 0, linked_open: 1 });
    // Not blocks: none of the sample week's events appear, and the order is by day and start.
    expect(loads.map((l) => l.date)).toEqual([...loads.map((l) => l.date)].sort());
    expect(loads.every((l) => l.date >= "2026-10-13" && l.date <= "2026-10-16")).toBe(true);
  });

  it("counts a linked parent's leaves, and its guess only when none has an estimate", async () => {
    const api = await openWeek();
    const task = (text: string, estimate: number | null, parent: string | null = null, link: typeof FRI | null = null) =>
      api.addTask({ text, due: null, priority: null, estimate_min: estimate }, parent, link);
    const fri = async () => (await api.blockLoads(FRI.date, FRI.date)).find((l) => l.item_id === FRI.item_id);

    // Friday's block already holds "Send the outline to Maya" (an open leaf with no estimate).
    // A parent with a 100 minute guess whose three parts are worth 30, 20 and nothing: its parts count, not the guess.
    const parent = await task("Parent", 100, null, FRI);
    const first = await task("First", 30, parent);
    await task("Second", 20, parent);
    await task("Third", null, parent);
    expect(await fri()).toMatchObject({ linked_open: 4, linked_done: 0, assigned_min: 50, free_min: 130 });

    // A finished part leaves the count of work and moves to the done count.
    await api.toggleTodo(first);
    expect(await fri()).toMatchObject({ linked_open: 3, linked_done: 1, assigned_min: 20 });

    // A parent whose parts have no estimate at all counts its guess.
    const guessed = await task("Guessed", 40, null, FRI);
    await task("Part", null, guessed);
    expect(await fri()).toMatchObject({ linked_open: 4, linked_done: 1, assigned_min: 60 });
  });

  it("refuses a malformed date and gives nothing for a reversed range", async () => {
    const api = createDemoApi();
    await expect(api.blockLoads("2026-10-13", "soon")).rejects.toMatchObject({ code: "invalid" });
    expect(await api.blockLoads("2026-10-16", "2026-10-13")).toEqual([]);
  });
});
