// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import type { PluginsUpdate } from "../lib/api";
import { tick } from "../test/async";
import { createDemo, createDemoApi } from "./demoApi";
import { demoClock } from "./clock";

const WEEK = ["2026-10-12", "2026-10-18"] as const;

describe("the demo's todo edits", () => {
  it("renames and deletes a todo as undoable steps", async () => {
    const api = createDemoApi();
    const before = await api.listTodos();
    const first = before[0];
    if (!first) throw new Error("the demo has no todos");
    await api.setTodoText(first.id, "Renamed");
    await api.deleteTodo(first.id);
    expect((await api.listTodos()).some((t) => t.id === first.id)).toBe(false);
    expect((await api.undo())?.label).toContain("Deleted");
    expect((await api.listTodos()).find((t) => t.id === first.id)?.text).toBe("Renamed");
    expect((await api.undo())?.label).toContain("Renamed");
    expect((await api.listTodos()).find((t) => t.id === first.id)?.text).toBe(first.text);
  });
});

describe("createDemoApi", () => {
  it("seeds the sample week with actuals for the past and a running essay draft", async () => {
    const api = createDemoApi();
    const all = await api.occurrences(...WEEK);
    const week = all.filter((o) => o.type_id !== "core-sleep/night");
    expect(week).toHaveLength(24);
    expect(week.filter((o) => o.title === "Deep work")).toHaveLength(5);
    expect(week.find((o) => o.item_id === "tue-deep")?.actual).toEqual({ start: 545, end: 660 });
    expect(week.find((o) => o.item_id === "thu-tempo")?.actual).toBeNull();
    // Planned before the grid's 6:00 start: reached through the Thursday column's "earlier" marker.
    expect(week.find((o) => o.title === "Early flight")).toMatchObject({
      date: "2026-10-15",
      type_id: "core/event",
      planned: { start: 300, end: 345 },
    });
    expect(week.every((o) => ["core/event", "core/block", "demo-running/run", "demo-geometry/practice"].includes(o.type_id))).toBe(true);
    expect(week.filter((o) => o.type_id === "demo-geometry/practice").map((o) => o.item_id)).toEqual(["fri-gd"]);
    expect(week.filter((o) => o.type_id === "demo-running/run").map((o) => o.item_id)).toEqual(["tue-run", "thu-tempo", "sat-long"]);
    // The nights that were logged are stored: the Sunday before (the lookback day), Monday and Tuesday. The later ones are the plugin's standing proposals.
    const nights = all.filter((o) => o.type_id === "core-sleep/night");
    expect(nights.map((n) => n.date)).toEqual(["2026-10-11", "2026-10-12", "2026-10-13"]);
    expect(nights.find((n) => n.date === "2026-10-12")?.actual).toEqual({ start: 1430, end: 1845 });

    const running = await api.runningItem();
    expect(running?.id).toBe("wed-essay");
    expect(running?.running?.date).toBe("2026-10-14");
    // Started at 14:02, so 18 minutes before the demo clock.
    expect(demoClock().getTime() - (running?.running?.since_ms ?? 0)).toBe(18 * 60_000);
    expect(week.find((o) => o.item_id === "wed-essay")?.actual).toBeNull();
  });

  it("groups the todos as carried over, inbox and scheduled", async () => {
    const groups = await createDemoApi().todoGroups();
    expect(groups.carried_trees.map((n) => n.todo.text)).toEqual(["Finish the second section", "Collect three sources"]);
    expect(groups.inbox_trees).toHaveLength(6); // five loose todos and the sample tree
    expect(groups.inbox_trees.map((n) => n.todo.id)).toContain("t-report");
    expect(groups.scheduled_trees.map((n) => n.todo.text)).toEqual([
      "Draft the intro paragraph",
      "Send the outline to Maya",
      // Planned into next week's Deep work, the same series as Thursday's and Friday's blocks.
      "Prepare the review slides",
      "Write the offsite agenda",
    ]);
    expect(groups.open_count).toBe(16);
    expect(groups.done_count).toBe(1);
  });

  it("seeds a three-level tree with a due date, a priority and estimates", async () => {
    const groups = await createDemoApi().todoGroups();
    const report = groups.inbox_trees.find((n) => n.todo.id === "t-report");
    expect(report).toMatchObject({ effective_due: "2026-10-16", effective_priority: "high", parts_min: 135, unestimated_parts: 1 });
    const draft = report?.children.find((n) => n.todo.id === "t-report-draft");
    expect(draft?.children.map((n) => n.todo.text)).toEqual(["Intro and summary", "Results"]);
    expect(draft?.children[0]).toMatchObject({ effective_due: "2026-10-16", effective_priority: "high" });
  });

  it("answers notes, effective notes and the todos of an occurrence", async () => {
    const api = createDemoApi();
    expect(await api.getNote("tue-deep", null)).toContain("attention");
    expect(await api.effectiveNote("tue-lunch", "2026-10-13")).toBe("");
    expect(await api.todosForOccurrence("tue-deep", "2026-10-13")).toHaveLength(3);
  });

  it("starts and stops timers, logging the span", async () => {
    const api = createDemoApi();
    const stopped = await api.startTimer("wed-gym", "2026-10-14");
    expect(stopped).toEqual({ date: "2026-10-14", actual: { start: 842, end: 860 } });
    expect((await api.runningItem())?.id).toBe("wed-gym");
    const done = await api.stopTimer("wed-gym");
    expect(done?.actual.start).toBe(860);
    expect(await api.runningItem()).toBeNull();
  });

  it("creates, edits, moves and deletes items, and undoes them", async () => {
    const api = createDemoApi();
    const id = await api.createItem({
      type_id: "core/event", title: "Haircut", date: "2026-10-15", start_min: 600, dur_min: 30,
    });
    await api.updateItem(id, { title: "Barber" });
    expect((await api.getItem(id))?.title).toBe("Barber");
    await api.moveOccurrence(id, "2026-10-15", "2026-10-16");
    expect((await api.getItem(id))?.date).toBe("2026-10-16");
    expect(await api.nextUndoLabel()).toBe('Moved "Barber"');
    await api.deleteItem(id);
    expect(await api.getItem(id)).toBeNull();
    await api.undo();
    expect((await api.getItem(id))?.title).toBe("Barber");
    await api.undo();
    await api.undo();
    await api.undo();
    expect(await api.getItem(id)).toBeNull();
    expect(await api.undo()).toBeNull();
  });

  it("edits one day of a series as a detached one-off", async () => {
    const api = createDemoApi();
    const id = await api.createItem({
      type_id: "core/block", title: "Stretch", date: "2026-10-12", start_min: 480, dur_min: 15, recur: "daily",
    });
    expect((await api.occurrences(...WEEK)).filter((o) => o.item_id === id)).toHaveLength(7);
    const copy = await api.editOccurrence(id, "2026-10-14", "this", { start_min: 500 });
    const days = (await api.occurrences(...WEEK)).filter((o) => o.item_id === id);
    expect(days).toHaveLength(6);
    expect(days.some((o) => o.date === "2026-10-14")).toBe(false);
    expect((await api.getItem(copy))?.detached_from).toEqual({ series_id: id, date: "2026-10-14" });
    await api.restore(copy);
    expect((await api.occurrences(...WEEK)).filter((o) => o.item_id === id)).toHaveLength(7);
  });

  it("changes the type of one day, sending the open todos of a converted block back", async () => {
    const api = createDemoApi();
    const id = await api.createItem({
      type_id: "core/block", title: "Stretch", date: "2026-10-12", start_min: 480, dur_min: 15, recur: "daily",
    });
    const todo = await api.addTodoToBlock("Band", id, "2026-10-14");
    const kept = await api.addTodoToBlock("Mat", id, "2026-10-15");
    expect(await api.setItemType(id, "2026-10-14", "this", "core/block")).toMatchObject({ item_id: id, unlinked_todos: 0 });
    const done = await api.setItemType(id, "2026-10-14", "this", "core/event");
    expect(done).toMatchObject({ date: "2026-10-14", unlinked_todos: 1, filed_date: null });
    expect(done.item_id).not.toBe(id);
    expect((await api.getItem(done.item_id))?.type_id).toBe("core/event");
    expect((await api.getItem(id))?.type_id).toBe("core/block");
    const todos = await api.listTodos();
    expect(todos.find((t) => t.id === todo)?.link).toBeNull();
    expect(todos.find((t) => t.id === kept)?.link).not.toBeNull();
    expect((await api.undo())?.label).toBe("Change type");
    expect((await api.getItem(done.item_id))).toBeNull();
  });

  it("moves todos between the lists as their blocks pass or go", async () => {
    const api = createDemoApi();
    // Deleting the Friday series takes both of its days, this week's and next week's.
    await api.deleteItem("fri-deep");
    const groups = await api.todoGroups();
    expect(groups.scheduled_trees.map((n) => n.todo.id)).toEqual(["t-essay", "t-slides"]);
    expect(groups.inbox_trees.map((n) => n.todo.id)).toEqual(expect.arrayContaining(["t-fri", "t-agenda"]));
  });

  it("searches titles, notes and todos, upcoming hits first", async () => {
    const api = createDemoApi();
    const hits = await api.search("deep");
    const items = hits.filter((h) => h.type === "item");
    // Today and later by date (Wed, Thu, Fri), then the past newest first (Tue, Mon); todos last.
    expect(items.map((h) => h.date)).toEqual(["2026-10-14", "2026-10-15", "2026-10-16", "2026-10-13", "2026-10-12"]);
    expect(hits.slice(5).map((h) => h.type)).toEqual(["todo"]);
    const first = hits[0];
    expect(first?.type === "item" && first.title_match).toEqual({ start: 0, end: 4 });
    const byNote = await api.search("wallet");
    expect(byNote).toHaveLength(1);
    expect(byNote[0]?.type === "item" && byNote[0].note?.text).toContain("wallet");
    expect(await api.search("   ")).toEqual([]);
  });

  it("is not limited to 20 hits", async () => {
    const api = createDemoApi();
    for (let i = 0; i < 25; i++) await api.addTodo(`Pay bill ${i}`);
    expect((await api.search("pay bill")).length).toBe(25);
  });

  it("cuts note excerpts to 30 characters before and 60 after the match", async () => {
    const api = createDemoApi();
    const id = await api.createItem({ type_id: "core/event", title: "Plain", date: "2026-10-20", start_min: 600, dur_min: 30 });
    await api.setNote(id, null, `${"a".repeat(50)}needle${"b".repeat(80)}`);
    const [hit] = await api.search("needle");
    const note = hit?.type === "item" ? hit.note : null;
    expect(note?.text).toBe(`…${"a".repeat(30)}needle${"b".repeat(60)}…`);
    expect(note?.highlight).toEqual({ start: 31, end: 37 });
  });

  it("finds a series at its next day and its day notes separately", async () => {
    const api = createDemoApi();
    const id = await api.createItem({
      type_id: "core/block", title: "Stretch", date: "2026-10-12", start_min: 480, dur_min: 15, recur: "daily",
    });
    await api.setNote(id, "2026-10-13", "stretch the hamstrings");
    const hits = await api.search("stretch");
    expect(hits.map((h) => h.type === "item" && [h.date, h.kind.type])).toEqual([
      ["2026-10-14", "series"],
      ["2026-10-13", "day_note"],
    ]);
  });

  it("skips skipped days when it places a series hit", async () => {
    const api = createDemoApi();
    const id = await api.createItem({
      type_id: "core/block", title: "Stretch", date: "2026-10-12", start_min: 480, dur_min: 15, recur: "daily",
    });
    // A day note on a day that is skipped afterwards gives no hit either.
    await api.setNote(id, "2026-10-14", "stretch more");
    await api.skip(id, "2026-10-14");
    const [hit] = await api.search("stretch");
    expect(hit?.type === "item" && hit.date).toBe("2026-10-15");
    expect((await api.search("stretch")).filter((h) => h.type === "item" && h.kind.type === "day_note")).toEqual([]);
  });

  it("finds the latest day of a series that has ended", async () => {
    const api = createDemoApi();
    const id = await api.createItem({
      type_id: "core/block", title: "Stretch", date: "2026-10-01", start_min: 480, dur_min: 15, recur: "daily", until: "2026-10-05",
    });
    const [hit] = await api.search("stretch");
    expect(hit).toMatchObject({ item_id: id, date: "2026-10-05", kind: { type: "series", upcoming: false } });
  });

  it("deletes a note written blank, like the store", async () => {
    const api = createDemoApi();
    await api.setNote("tue-deep", null, "  \n ");
    expect(await api.getNote("tue-deep", null)).toBeNull();
    expect(await api.search("attention")).toEqual([]);
    await api.setNote("tue-deep", null, "  kept as typed ");
    expect(await api.getNote("tue-deep", null)).toBe("  kept as typed ");
  });

  it("rejects a day note on a one-off or on a day the series does not occur, like the store", async () => {
    const api = createDemoApi();
    await expect(api.setNote("tue-deep", "2026-10-13", "no")).rejects.toMatchObject({ code: "invalid" });
    const id = await api.createItem({
      type_id: "core/block", title: "Stretch", date: "2026-10-12", start_min: 480, dur_min: 15, recur: "daily",
    });
    await api.skip(id, "2026-10-14");
    await expect(api.setNote(id, "2026-10-14", "no")).rejects.toMatchObject({ code: "not_an_occurrence" });
    await expect(api.setNote(id, "2026-10-01", "no")).rejects.toMatchObject({ code: "not_an_occurrence" });
    await expect(api.setNote("nope", "2026-10-14", "no")).rejects.toMatchObject({ code: "not_found" });
    // Nothing changed, not even the undo history.
    expect(await api.getNote(id, "2026-10-14")).toBeNull();
    expect(await api.nextUndoLabel()).toBe('Skipped "Stretch"');
  });

  it("lists scheduled todos by their block's day", async () => {
    const api = createDemoApi();
    const thu = (await api.occurrences(...WEEK)).find((o) => o.item_id === "thu-deep");
    await api.addTodoToBlock("Thursday first", "thu-deep", thu?.date ?? "");
    const [first, second] = (await api.todoGroups()).scheduled_trees;
    expect(first?.todo.id).toBe("t-essay");
    expect(second?.todo.text).toBe("Thursday first");
  });

  it("lists scheduled todos by their block's start within a day, whatever the creation order", async () => {
    const api = createDemoApi();
    const block = (title: string, start_min: number) =>
      api.createItem({ type_id: "core/block", title, date: "2026-10-21", start_min, dur_min: 60, recur: null });
    const afternoon = await block("Afternoon", 840);
    const morning = await block("Morning", 540);
    // The 2pm todo is created before the 9am one.
    await api.addTodoToBlock("Wed 2pm", afternoon, "2026-10-21");
    await api.addTodoToBlock("Wed 9am", morning, "2026-10-21");
    const texts = (await api.todoGroups()).scheduled_trees.map((n) => n.todo.text);
    // Ordered by block day, then start, across the weeks: the first week's two, then Wednesday 21st's two by start time (not creation order), then Thursday's and Friday's.
    expect(texts).toEqual([
      "Draft the intro paragraph",
      "Send the outline to Maya",
      "Wed 9am",
      "Wed 2pm",
      "Prepare the review slides",
      "Write the offsite agenda",
    ]);
  });

  it("joins the series note and the day note, and hands out copies of actuals", async () => {
    const api = createDemoApi();
    const id = await api.createItem({
      type_id: "core/block", title: "Stretch", date: "2026-10-12", start_min: 480, dur_min: 15, recur: "daily",
    });
    await api.setNote(id, null, "series");
    await api.setNote(id, "2026-10-13", "day");
    expect(await api.effectiveNote(id, "2026-10-13")).toBe("series\n\nday");
    expect(await api.effectiveNote(id, "2026-10-14")).toBe("series");
    const actual = await api.getActual("tue-deep", "2026-10-13");
    if (actual) actual.end = 0;
    expect((await api.getActual("tue-deep", "2026-10-13"))?.end).toBe(660);
  });

  it("reads quick-add lines", async () => {
    const api = createDemoApi();
    // Plain text is one event, whatever the words (D65).
    const plain = await api.parseReadings("run 8k easy sat 7am", "2026-10-14");
    expect(plain).toHaveLength(1);
    const [event] = plain;
    expect(event).toMatchObject({ type_id: "core/event", date: "2026-10-17", start_min: 420, dur_min: 60, title: "Run 8k easy" });
    const { id } = await api.quickAdd(event ?? (undefined as never));
    expect((await api.getItem(id))?.title).toBe("Run 8k easy");
    expect(await api.parseReadings("", "2026-10-14")).toEqual([]);
    // A slash command picks the type: a Run, called after its words.
    expect((await api.parseReadings("/run 8k easy sat 7am", "2026-10-14"))[0]).toMatchObject({
      type_id: "demo-running/run",
      title: "Easy",
      date: "2026-10-17",
      start_min: 420,
      dur_min: 50,
    });
  });

  it("reads times as a range or as a start and an end", async () => {
    const api = createDemoApi();
    const read = async (line: string) => (await api.parseReadings(line, "2026-10-14"))[0];
    expect(await read("/block essay 9-11am")).toMatchObject({ type_id: "core/block", title: "Essay", start_min: 540, dur_min: 120 });
    expect(await read("/block essay 11-1pm")).toMatchObject({ start_min: 660, dur_min: 120 });
    expect(await read("gym 6pm-7:30pm")).toMatchObject({ start_min: 1080, dur_min: 90 });
    // The second time ends the span, across midnight when it is earlier.
    expect(await read("/sleep 11:30pm 7am")).toMatchObject({ type_id: "core-sleep/night", title: "Sleep", date: "2026-10-14", start_min: 1410, dur_min: 450 });
  });

  it("routes a line like the backend: plain text, /todo, a type command, an unknown command", async () => {
    const api = createDemoApi();
    // A command name as the first word of plain text is still an event.
    expect((await api.parseReadings("sleep 11pm 7am", "2026-10-14"))[0]).toMatchObject({ type_id: "core/event", title: "Sleep" });
    // /sleep with no words is called after its type and starts at 23:00 for 8 hours, filed under the day it starts on.
    expect((await api.parseReadings("/sleep", "2026-10-14"))[0]).toMatchObject({ type_id: "core-sleep/night", title: "Sleep", start_min: 1380, dur_min: 480 });
    // Unknown: the whole line as an event, the token in the title, and a warning.
    const [unknown] = await api.parseReadings("/slep 11pm", "2026-10-14");
    expect(unknown).toMatchObject({ type_id: "core/event", title: "/slep", warnings: ["No command /slep; added as an event"] });
    // A later command stays a title word, with a warning; /event is the escape.
    expect((await api.parseReadings("gym /sleep", "2026-10-14"))[0]).toMatchObject({ title: "Gym /sleep", warnings: ["Put /sleep first to use it"] });
    expect((await api.parseReadings("/event /sleep notes", "2026-10-14"))[0]).toMatchObject({ title: "/sleep notes", warnings: [] });
    // A lone slash is plain text without a warning.
    expect((await api.parseReadings("/ notes", "2026-10-14"))[0]).toMatchObject({ type_id: "core/event", warnings: [] });
  });

  it("reads /todo as a todo reading and adds it through quickAdd", async () => {
    const api = createDemoApi();
    const readings = await api.parseReadings("/todo Draft report due fri !high 45m +todos", "2026-10-14");
    expect(readings).toHaveLength(1);
    const [todo] = readings;
    expect(todo).toMatchObject({
      type_id: "",
      title: "Draft report due fri !high 45m +todos",
      todo: { text: "Draft report +todos", due: "2026-10-16", priority: "high", estimate_min: 45 },
    });
    expect(todo?.warnings).toEqual(["+todos only opens a task block; it is a word of the todo here"]);
    expect(await api.parseReadings("/todo due fri", "2026-10-14")).toEqual([]);

    const added = await api.quickAdd(todo ?? (undefined as never));
    expect(added.warnings).toEqual([]);
    const inbox = (await api.todoGroups()).inbox_trees;
    expect(JSON.stringify(inbox)).toContain(added.id);
    // It is a todo, not an item: undo removes it.
    await api.undo();
    expect(JSON.stringify((await api.todoGroups()).inbox_trees)).not.toContain(added.id);
  });

  it("opens a block for todos with +todos, in the same undo step, as 'Add work time' asks for", async () => {
    const api = createDemoApi();
    const readings = await api.parseReadings("/block Work sat +todos ", "2026-10-14");
    expect(readings).toHaveLength(1);
    const [block] = readings;
    expect(block).toMatchObject({ type_id: "core/block", title: "Work", date: "2026-10-17", dur_min: 90, open: true, warnings: [] });

    const before = await api.nextUndoLabel();
    const { id } = await api.quickAdd(block ?? (undefined as never));
    expect((await api.pluginFields(id, "2026-10-17")).find((d) => d.plugin === "core")?.plan).toEqual([
      { key: "open", value: { flag: true } },
    ]);
    // The fill sees it: the block is a target with its whole length free.
    expect((await api.blockLoads("2026-10-17", "2026-10-17")).some((l) => l.item_id === id)).toBe(true);

    await api.undo();
    expect(await api.getItem(id)).toBeNull();
    expect(await api.pluginFields(id, "2026-10-17")).toEqual([]);
    expect(await api.nextUndoLabel()).toBe(before);

    // Off a block it is left out of the title, and quick-add refuses a forged open event.
    const [plain] = await api.parseReadings("gym +todos", "2026-10-14");
    expect(plain).toMatchObject({ type_id: "core/event", title: "Gym", open: false });
    expect(plain?.warnings).toHaveLength(1);
    await expect(api.quickAdd({ ...(plain ?? (undefined as never)), open: true })).rejects.toMatchObject({ code: "invalid" });
    // Without the flag a block is not open.
    expect((await api.parseReadings("/task Essay", "2026-10-14"))[0]).toMatchObject({ type_id: "core/block", title: "Essay", open: false });
  });

  it("applies an overhead preset named by a +token or by the title, in the same undo step", async () => {
    const api = createDemoApi();
    const [token] = await api.parseReadings("run +gym 6pm", "2026-10-14");
    expect(token).toMatchObject({ title: "Run", preset: "gym" });
    const [byTitle] = await api.parseReadings("Gym 6pm", "2026-10-14");
    expect(byTitle?.preset).toBe("gym");
    expect((await api.parseReadings("run +nope", "2026-10-14"))[0]).toMatchObject({ title: "Run +nope", preset: null });

    const { id } = await api.quickAdd(token ?? (undefined as never));
    const plan = (await api.pluginFields(id, "2026-10-14")).find((d) => d.plugin === "core-overhead")?.plan ?? [];
    expect(plan.map((f) => f.key).sort()).toEqual(["after", "before"]);

    await api.undo();
    expect(await api.getItem(id)).toBeNull();
    expect(await api.pluginFields(id, "2026-10-14")).toEqual([]);
  });

  it("lists a paused plugin until it is re-enabled, and checks settings against the manifest", async () => {
    const api = createDemoApi();
    const health = async () => (await api.listPlugins()).find((p) => p.id === "demo-geometry")?.health.state;
    expect(await health()).toBe("paused");
    await api.reEnablePlugin("demo-geometry");
    expect(await health()).toBe("healthy");
    expect((await api.pluginState()).plugins.find((p) => p.id === "demo-geometry")?.health.state).toBe("healthy");
    await expect(api.reEnablePlugin("nope")).rejects.toMatchObject({ code: "not_found" });

    await expect(api.setPluginSetting("demo-running", "weekly_increase", { number: 80 })).rejects.toMatchObject({ code: "invalid" });
    await expect(api.setPluginSetting("demo-running", "nope", { number: 1 })).rejects.toMatchObject({ code: "invalid" });
    await api.setPluginSetting("demo-running", "weekly_increase", { number: 10 });
    expect(await api.pluginSettings("demo-running")).toEqual([{ key: "weekly_increase", value: { number: 10 } }]);
  });

  it("lists the built-in plugins and keeps plugin fields and settings in memory", async () => {
    const api = createDemoApi();
    expect((await api.listPlugins()).map((p) => p.id)).toEqual(["core", "core-sleep", "core-overhead", "demo-geometry", "demo-running"]);
    expect((await api.pluginState()).plugins).toHaveLength(5);
    await expect(api.acceptProposal("core-sleep", "sleep:2026-10-01", null)).rejects.toMatchObject({ code: "not_found" });

    expect(await api.pluginSettings("core-sleep")).toEqual([]);
    await api.setPluginSetting("core-sleep", "bedtime", { time: 1320 });
    expect(await api.pluginSettings("core-sleep")).toEqual([{ key: "bedtime", value: { time: 1320 } }]);
    await expect(api.pluginSettings("nope")).rejects.toMatchObject({ code: "not_found" });

    const pack = { segments: [{ label: "Pack bag", minutes: 10 }] };
    await api.setPluginField({ item_id: "tue-deep", date: null, plugin: "core-overhead", key: "before", phase: "plan" }, pack);
    expect(await api.pluginFields("tue-deep", "2026-10-13")).toEqual([
      { plugin: "core-overhead", plan: [{ key: "before", value: pack }], actual: [] },
    ]);
    expect(await api.pluginFields("sun-groceries", "2026-10-18")).toEqual([]);

    // A day's value replaces the series-level one for the same key; other keys stay.
    const short = { segments: [{ label: "Quick", minutes: 5 }] };
    await api.setPluginField({ item_id: "tue-deep", date: null, plugin: "core-overhead", key: "after", phase: "plan" }, pack);
    await api.setPluginField({ item_id: "tue-deep", date: "2026-10-13", plugin: "core-overhead", key: "before", phase: "plan" }, short);
    expect(await api.pluginFields("tue-deep", "2026-10-13")).toEqual([
      {
        plugin: "core-overhead",
        plan: [
          { key: "after", value: pack },
          { key: "before", value: short },
        ],
        actual: [],
      },
    ]);
    expect((await api.pluginFields("tue-deep", "2026-10-14"))[0]?.plan.find((f) => f.key === "before")?.value).toEqual(pack);
  });

  it("reports the sample week's overhead and sleep conflicts through plugin_state", async () => {
    const api = createDemoApi();
    const state = await api.pluginState();
    expect(state.occupancy).toMatchObject({ from: "2026-10-12", to: "2026-10-19" });
    const gym = state.occupancy?.items.find((i) => i.item_id === "mon-gym");
    expect(gym?.attachments.map((a) => [a.label, a.span.start, a.span.end])).toEqual([
      ["Pack bag", 1050, 1060],
      ["Commute", 1060, 1080],
      ["Shower", 1140, 1160],
      ["Commute", 1160, 1180],
    ]);
    expect(gym?.occupied).toEqual({ start: 1050, end: 1180 });
    // Night entries are not items with overhead.
    expect(state.occupancy?.items.some((i) => i.item_id?.startsWith("night-"))).toBe(false);
    // The nights that were not logged yet are standing proposals; the late ones start at midnight. The demo runner adds two ghosts.
    expect(state.proposals.added.map((p) => [p.key, p.mode, p.planned.start])).toEqual([
      ["sleep:2026-10-14", "standing", 1410],
      ["sleep:2026-10-15", "standing", 1410],
      ["sleep:2026-10-16", "standing", 1440],
      ["sleep:2026-10-17", "standing", 1440],
      ["sleep:2026-10-18", "standing", 1410],
      ["run:2026-10-16", "ghost", 450],
      ["run:2026-10-18", "ghost", 600],
    ]);
    // The ghosts have their overhead computed like an item's.
    const ghost = state.occupancy?.items.find((i) => i.context_id === "proposal:demo-running:run:2026-10-18");
    expect(ghost?.item_id).toBeNull();
    expect(ghost?.attachments.map((a) => a.label)).toEqual(["Warm-up", "Cool-down"]);
    // Standing nights count for the conflicts like stored ones.
    expect(state.warnings.filter((w) => w.plugin === "core-sleep").map((w) => [w.item_id, w.message])).toEqual([
      ["thu-flight", "Cuts into planned sleep by 45m, overhead included."],
      ["thu-tempo", "Cuts into planned sleep by 10m, overhead included."],
      ["thu-concert", "Cuts into planned sleep by 40m, overhead included."],
      ["fri-tokyo", "Cuts into planned sleep by 15m, overhead included."],
    ]);
  });

  it("computes the plugin state for the window the app reports", async () => {
    const api = createDemoApi();
    await api.setVisibleWindow("2026-10-19", "2026-10-26");
    const state = await api.pluginState();
    // Only next week's days of the Thursday and Friday Deep work series are in it; none of the sample week's one-offs.
    expect(state.occupancy).toMatchObject({ from: "2026-10-19", to: "2026-10-26" });
    expect(state.occupancy?.items.map((i) => i.context_id)).toEqual(["thu-deep@2026-10-22", "fri-deep@2026-10-23"]);
  });

  it("stats follow the range the window shows: the design's labels for the week, the range in words otherwise", async () => {
    const api = createDemoApi();
    const lines = async () =>
      Object.fromEntries((await api.pluginState()).stats.flatMap((s) => s.stats).map((l) => [l.label, l.value]));
    expect((await lines()).Running).toBe("6.2 / 27 km");
    // The month grid of October starts on 28 September: the view is October, the same runs.
    await api.setVisibleWindow("2026-09-28", "2026-11-08");
    expect((await lines())["Running, this month"]).toBe("6.2 / 27 km");
    expect(Object.keys(await lines())).toContain("Sleep, avg, this month");
    // November's grid, seen on 14 October, is not this month.
    await api.setVisibleWindow("2026-10-26", "2026-12-06");
    expect(Object.keys(await lines())).toContain("Sleep, avg, in Nov 2026");
    // A day (the window is the day plus the day after).
    await api.setVisibleWindow("2026-10-13", "2026-10-14");
    expect(Object.keys(await lines())).toContain("Sleep, avg, on Tue 13 Oct");
    await api.setVisibleWindow("2026-10-14", "2026-10-15");
    expect(Object.keys(await lines())).toContain("Sleep, avg, today");
    // The next week.
    await api.setVisibleWindow("2026-10-19", "2026-10-26");
    expect(Object.keys(await lines())).toContain("Sleep, avg, in the week of 19 Oct");
  });

  it("demo warning on a series names its day", async () => {
    const api = createDemoApi();
    const id = await api.createItem({
      type_id: "core/event", title: "Late call", date: "2026-10-12", start_min: 1380, dur_min: 90, recur: "daily",
    });
    const oneOff = await api.createItem({
      type_id: "core/event", title: "Late one", date: "2026-10-13", start_min: 1380, dur_min: 90,
    });
    const { warnings, occupancy } = await api.pluginState();
    const mine = warnings.filter((w) => w.item_id === id);
    expect(mine.length).toBeGreaterThan(1);
    expect(mine.map((w) => [w.context_id, w.occurrence_date])).toContainEqual([`${id}@2026-10-13`, "2026-10-13"]);
    expect(occupancy?.items.find((i) => i.context_id === `${id}@2026-10-14`)?.occurrence_date).toBe("2026-10-14");
    // A one-off has no occurrence date.
    expect(warnings.find((w) => w.item_id === oneOff)?.occurrence_date).toBeNull();
    expect(occupancy?.items.find((i) => i.item_id === oneOff)?.occurrence_date).toBeNull();
  });

  it("publishes a new revision when the window changes or an item is written, with the proposal diff", async () => {
    const demo = createDemo();
    const updates: PluginsUpdate[] = [];
    await demo.pluginEvents((u) => updates.push(u));
    const first = await demo.api.pluginState();
    await demo.api.setVisibleWindow("2026-10-19", "2026-10-26");
    await tick();
    expect(updates).toHaveLength(1);
    expect(updates[0]?.revision).toBeGreaterThan(first.revision);
    expect(updates[0]?.occupancy).toMatchObject({ from: "2026-10-19", to: "2026-10-26" });
    // Moving the Gym: the next update's overhead follows it.
    await demo.api.setVisibleWindow("2026-10-12", "2026-10-19");
    await tick();
    await demo.api.updateItem("mon-gym", { start_min: 1140 });
    await tick();
    const gym = updates.at(-1)?.occupancy?.items.find((i) => i.item_id === "mon-gym");
    expect(gym?.attachments[0]).toMatchObject({ label: "Pack bag", span: { start: 1110, end: 1120 } });
    expect(updates.at(-1)?.revision).toBeGreaterThan(updates[0]?.revision ?? 0);
  });
});

describe("the demo's proposals", () => {
  const GHOST = "run:2026-10-18";

  it("accepts a ghost into a stored item whose source is its key, and answers with the diff and a newer revision", async () => {
    const api = createDemoApi();
    const before = await api.pluginState();
    const accepted = await api.acceptProposal("demo-running", GHOST, null);
    expect(accepted.diff.removed).toEqual([{ plugin: "demo-running", key: GHOST }]);
    expect(accepted.revision).toBeGreaterThan(before.revision);
    const item = await api.getItem(accepted.item_id);
    expect(item).toMatchObject({ source: GHOST, type_id: "demo-running/run", date: "2026-10-18", start_min: 600, dur_min: 45 });
    expect((await api.listProposals()).map((p) => p.key)).not.toContain(GHOST);
    await expect(api.acceptProposal("demo-running", GHOST, null)).rejects.toMatchObject({ code: "not_found" });
  });

  it("edits while accepting", async () => {
    const api = createDemoApi();
    const edited = await api.editProposal("demo-running", GHOST, { title: "Long easy", start_min: 570, dur_min: 60 }, null);
    expect(await api.getItem(edited.item_id)).toMatchObject({ title: "Long easy", start_min: 570, dur_min: 60, source: GHOST });
  });

  it("dismisses for good", async () => {
    const api = createDemoApi();
    const dismissed = await api.dismissProposal("demo-running", GHOST);
    expect(dismissed.diff.removed).toEqual([{ plugin: "demo-running", key: GHOST }]);
    expect((await api.pluginState()).proposals.added.map((p) => p.key)).not.toContain(GHOST);
  });

  it("accepts a standing night with its actual in one step, and undo brings the proposal back", async () => {
    const api = createDemoApi();
    const night = "sleep:2026-10-14";
    const accepted = await api.acceptProposal("core-sleep", night, { start: 1420, end: 1850 });
    expect(await api.getActual(accepted.item_id, "2026-10-14")).toEqual({ start: 1420, end: 1850 });
    expect((await api.listProposals()).map((p) => p.key)).not.toContain(night);
    expect((await api.undo())?.label).toContain("Accepted");
    expect((await api.listProposals()).map((p) => p.key)).toContain(night);
  });

  it("takes the proposals of a plugin away when it is switched off, tells the event stream, and brings them back when it is on", async () => {
    const demo = createDemo();
    const updates: PluginsUpdate[] = [];
    await demo.pluginEvents((u) => updates.push(u));
    expect((await demo.api.listProposals()).map((p) => p.plugin)).toContain("demo-running");

    await demo.api.setPluginEnabled("demo-running", false);
    expect((await demo.api.listProposals()).map((p) => p.plugin)).not.toContain("demo-running");
    expect((await demo.api.pluginState()).proposals.added.map((p) => p.plugin)).not.toContain("demo-running");
    expect(updates.at(-1)?.proposals.removed.map((r) => r.plugin)).toContain("demo-running");
    const state = await demo.api.pluginState();
    expect(state.occupancy?.items.some((i) => i.proposal?.plugin === "demo-running")).toBe(false);

    // A screen that still shows one can dismiss it: no error, it is told to drop it, and nothing is recorded.
    const dismissed = await demo.api.dismissProposal("demo-running", GHOST);
    expect(dismissed.diff.removed).toContainEqual({ plugin: "demo-running", key: GHOST });

    await demo.api.setPluginEnabled("demo-running", true);
    expect((await demo.api.listProposals()).map((p) => p.key)).toContain(GHOST);
  });

  it("takes the sleep plugin's nights and warnings away when it is switched off", async () => {
    const api = createDemoApi();
    expect((await api.listProposals()).map((p) => p.plugin)).toContain("core-sleep");
    await api.setPluginEnabled("core-sleep", false);
    const state = await api.pluginState();
    expect(state.proposals.added.map((p) => p.plugin)).not.toContain("core-sleep");
    expect(state.warnings.every((w) => w.plugin !== "core-sleep")).toBe(true);
    expect(state.day_warnings.every((w) => w.plugin !== "core-sleep")).toBe(true);
    expect(state.stats.find((s) => s.plugin === "core-sleep")?.stats).toEqual([]);
  });

  it("publishes the accept at once, before a later event could bring the ghost back", async () => {
    const demo = createDemo();
    const updates: PluginsUpdate[] = [];
    await demo.pluginEvents((u) => updates.push(u));
    const accepted = await demo.api.acceptProposal("demo-running", GHOST, null);
    expect(updates.at(-1)?.revision).toBe(accepted.revision);
    expect(updates.at(-1)?.proposals.removed).toEqual([{ plugin: "demo-running", key: GHOST }]);
    await tick();
    for (const u of updates) expect(u.proposals.added.map((p) => p.key)).not.toContain(GHOST);
  });
});

describe("the app commands", () => {
  it("keeps the theme and rejects an unknown one", async () => {
    const api = createDemoApi();
    expect(await api.getTheme()).toBe("system");
    await api.setTheme("dark");
    expect(await api.getTheme()).toBe("dark");
    await expect(api.setTheme("sepia")).rejects.toMatchObject({ code: "invalid" });
  });

  it("offers a path, checks a backup path like the backend and fakes the write", async () => {
    const api = createDemoApi();
    const info = await api.dataInfo();
    expect(info.default_backup_path.startsWith("/")).toBe(true);
    await expect(api.backupDb("backup.sqlite")).rejects.toMatchObject({ code: "invalid" });
    expect(await api.backupDb(info.default_backup_path)).toBe(info.default_backup_path);
    await expect(api.backupDb(info.default_backup_path)).rejects.toMatchObject({ code: "invalid" });
    const second = (await api.dataInfo()).default_backup_path;
    expect(second).toBe(info.default_backup_path.replace(".sqlite", "-2.sqlite"));
    await api.backupDb(second);
    expect((await api.dataInfo()).default_backup_path).toBe(info.default_backup_path.replace(".sqlite", "-3.sqlite"));
  });
});

describe("nights after midnight in the demo (D52)", () => {
  it("reads `/sleep 2am` as a night filed under the previous date, past midnight", async () => {
    const api = createDemoApi();
    const readings = await api.parseReadings("/sleep 2am", "2026-10-14");
    expect(readings).toHaveLength(1);
    expect(readings[0]).toMatchObject({ type_id: "core-sleep/night", date: "2026-10-13", start_min: 1560, dur_min: 480 });
    // Without the slash it is an event called Sleep, and nothing is filed.
    expect((await api.parseReadings("sleep 2am", "2026-10-14"))[0]).toMatchObject({ type_id: "core/event", date: "2026-10-14", start_min: 120 });
    const [evening] = await api.parseReadings("/sleep 11pm", "2026-10-14");
    expect(evening).toMatchObject({ date: "2026-10-14", start_min: 1380 });
  });

  it("files a night created in the early morning under the previous date, and nothing else", async () => {
    const api = createDemoApi();
    const night = await api.createItem({ type_id: "core-sleep/night", title: "Sleep", date: "2026-10-20", start_min: 90, dur_min: 450 });
    expect(await api.getItem(night)).toMatchObject({ date: "2026-10-19", start_min: 1530 });
    const event = await api.createItem({ type_id: "core/event", title: "Early", date: "2026-10-20", start_min: 90, dur_min: 30 });
    expect(await api.getItem(event)).toMatchObject({ date: "2026-10-20", start_min: 90 });
    const { id: quick } = await api.quickAdd({ type_id: "core-sleep/night", title: "Sleep", date: "2026-10-21", start_min: 120, dur_min: 480 });
    expect(await api.getItem(quick)).toMatchObject({ date: "2026-10-20", start_min: 1560 });
  });

  it("does not file a weekdays night, which a day back would move to Tue to Sat", async () => {
    const api = createDemoApi();
    const id = await api.createItem({ type_id: "core-sleep/night", title: "Sleep", date: "2026-10-20", start_min: 90, dur_min: 450, recur: "weekdays" });
    expect(await api.getItem(id)).toMatchObject({ date: "2026-10-20", start_min: 90 });
  });
});
