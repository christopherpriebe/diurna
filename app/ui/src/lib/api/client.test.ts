import { describe, expect, it, vi } from "vitest";
import { type Api, createApi } from "./client";
import type { QuickReading } from "./types";
import contract from "./contract.json";
import { ApiError } from "./error";

describe("createApi", () => {
  it("rejects with a normalised ApiError", async () => {
    const api = createApi(() => Promise.reject({ code: "invalid", message: "bad date" }));
    const err = await api.occurrences("nope", "nope").catch((e: unknown) => e);
    expect(err).toBeInstanceOf(ApiError);
    expect(err).toMatchObject({ code: "invalid", message: "bad date" });
  });

  it("normalises a synchronous throw from invoke", async () => {
    const api = createApi(() => {
      throw new TypeError("no bridge");
    });
    await expect(api.undo()).rejects.toMatchObject({ code: "internal", message: "no bridge" });
  });

  it("resolves with the value invoke returns", async () => {
    const api = createApi(() => Promise.resolve(["a"]));
    await expect(api.occurrences("2026-10-12", "2026-10-18")).resolves.toEqual(["a"]);
  });
});

/**
 * The IPC contract fixture, shared with the Rust test
 * `app/src-tauri/tests/app/ipc_contract/`: one entry per command with the name
 * and the exact argument object the UI sends. (`result` and the fixture's
 * `types` are checked against the TypeScript types in `contract.test.ts`.)
 */
interface ContractEntry {
  method: keyof Api;
  command: string;
  args?: object;
}

/** Every field of the input types, so the fixture (and the Rust decoding test) cover all of them. */
const edit = { title: "T", start_min: 600, dur_min: 45 };
const base = { type_id: "core/event", title: "Run", date: "2026-10-17", start_min: 420, dur_min: 50 };
const newItem = { ...base, recur: "weekly", until: "2026-12-31" } as const;
const reading = { ...base, recur: "weekly", until: "2026-12-31", preset: "focus", plugin: null, plan: [] as NonNullable<QuickReading["plan"]>, summary: null, open: false, warnings: [] as string[], todo: null } as const;
const taskFields = { text: "Draft", due: "2026-10-14", priority: "high", estimate_min: 45 } as const;
const fillAssignments = [
  { todo_id: "f1", item_id: "b", date: "2026-10-11", minutes: 30, late: false },
  { todo_id: "t", item_id: "b", date: "2026-10-11", minutes: 30, late: false },
] as const;
const nightActual = { start: 1400, end: 1850 };
const nightEdit = { title: "T", start_min: 1380, dur_min: 420 };

/** How each Api method is called; the arguments mirror the fixture's, which the mapping test checks. */
const CALLS: Record<keyof Api, (a: Api) => Promise<unknown>> = {
  occurrences: (a) => a.occurrences("2026-10-12", "2026-10-18"),
  getItem: (a) => a.getItem("i"),
  runningItem: (a) => a.runningItem(),
  createItem: (a) => a.createItem(newItem),
  updateItem: (a) => a.updateItem("i", edit),
  deleteItem: (a) => a.deleteItem("i"),
  editOccurrence: (a) => a.editOccurrence("i", "2026-10-12", "this", edit, "2026-10-13"),
  setItemType: (a) => a.setItemType("i", "2026-10-12", "this", "core/block"),
  skip: (a) => a.skip("s", "2026-10-12"),
  restore: (a) => a.restore("d"),
  setUntil: (a) => a.setUntil("s", null),
  setSeriesStart: (a) => a.setSeriesStart("s", "2026-10-12"),
  setRecur: (a) => a.setRecur("s", "2026-10-12", "daily"),
  duplicate: (a) => a.duplicate("i", "2026-10-12", "2026-10-14"),
  copyDays: (a) => a.copyDays("2026-10-14", "2026-10-15", 1),
  copyRange: (a) => a.copyRange("2026-10-12", "2026-10-14", "2026-10-19"),
  setActual: (a) => a.setActual("i", "2026-10-12", 545, 660),
  getActual: (a) => a.getActual("i", "2026-10-12"),
  clearActual: (a) => a.clearActual("i", "2026-10-12"),
  startTimer: (a) => a.startTimer("i", "2026-10-12"),
  stopTimer: (a) => a.stopTimer("i"),
  setNote: (a) => a.setNote("i", null, "body"),
  getNote: (a) => a.getNote("i", "2026-10-12"),
  clearNote: (a) => a.clearNote("i", null),
  effectiveNote: (a) => a.effectiveNote("i", "2026-10-12"),
  addTodo: (a) => a.addTodo("milk"),
  addTodoToBlock: (a) => a.addTodoToBlock("milk", "i", "2026-10-12"),
  addTask: (a) => a.addTask(taskFields, "t", { item_id: "i", date: "2026-10-12" }),
  addTaskLine: (a) => a.addTaskLine("Draft due fri !high 45m", "t", { item_id: "i", date: "2026-10-12" }),
  updateTask: (a) => a.updateTask("t", { ...taskFields, text: "oat milk", priority: "low", estimate_min: 30 }),
  setTodoParent: (a) => a.setTodoParent("u", "t"),
  listTodos: (a) => a.listTodos(),
  setTodoText: (a) => a.setTodoText("t", "oat milk"),
  setTodoDone: (a) => a.setTodoDone("t", true),
  toggleTodo: (a) => a.toggleTodo("t"),
  deleteTodo: (a) => a.deleteTodo("t"),
  clearDoneTodos: (a) => a.clearDoneTodos(),
  linkTodo: (a) => a.linkTodo("t", "i", "2026-10-12"),
  unlinkTodo: (a) => a.unlinkTodo("t"),
  todosForOccurrence: (a) => a.todosForOccurrence("i", "2026-10-12"),
  todoGroups: (a) => a.todoGroups(),
  todoSettings: (a) => a.todoSettings(),
  setTodoSplitThreshold: (a) => a.setTodoSplitThreshold(60),
  fillPlan: (a) => a.fillPlan(),
  applyFill: (a) => a.applyFill([...fillAssignments]),
  skipFill: (a) => a.skipFill("f1", "b", "2026-10-11"),
  blockLoads: (a) => a.blockLoads("2026-10-11", "2026-10-17"),
  search: (a) => a.search("deep"),
  undo: (a) => a.undo(),
  undoStep: (a) => a.undoStep(1),
  nextUndoLabel: (a) => a.nextUndoLabel(),
  parseReadings: (a) => a.parseReadings("/todo Draft report due fri !high 45m", "2026-10-12"),
  quickAdd: (a) => a.quickAdd(reading),
  slashCommands: (a) => a.slashCommands(),
  listPlugins: (a) => a.listPlugins(),
  pluginState: (a) => a.pluginState(),
  reEnablePlugin: (a) => a.reEnablePlugin("core-sleep"),
  installPlugin: (a) => a.installPlugin("/downloads/sample.wasm"),
  uninstallPlugin: (a) => a.uninstallPlugin("sample"),
  setPluginEnabled: (a) => a.setPluginEnabled("core-sleep", false),
  pluginLogs: (a) => a.pluginLogs("core-sleep"),
  unloadedPlugins: (a) => a.unloadedPlugins(),
  setVisibleWindow: (a) => a.setVisibleWindow("2026-10-11", "2026-10-17"),
  listProposals: (a) => a.listProposals(),
  acceptProposal: (a) => a.acceptProposal("core-sleep", "sleep:2026-10-11", nightActual),
  dismissProposal: (a) => a.dismissProposal("core-sleep", "sleep:2026-10-11"),
  editProposal: (a) => a.editProposal("core-sleep", "sleep:2026-10-11", nightEdit, nightActual),
  pluginFields: (a) => a.pluginFields("i", "2026-10-12"),
  setPluginField: (a) =>
    a.setPluginField({ item_id: "i", date: null, plugin: "core-overhead", key: "before", phase: "plan" }, { segments: [{ label: "Pack bag", minutes: 10 }] }),
  clearPluginField: (a) => a.clearPluginField({ item_id: "i", date: null, plugin: "core-overhead", key: "before", phase: "plan" }),
  pluginSettings: (a) => a.pluginSettings("core-sleep"),
  setPluginSetting: (a) => a.setPluginSetting("core-sleep", "bedtime", { time: 1320 }),
  clearPluginSetting: (a) => a.clearPluginSetting("core-sleep", "bedtime"),
  listCollectionEntries: (a) => a.listCollectionEntries("lists/items"),
  putCollectionEntry: (a) => a.putCollectionEntry("lists/items", "e1", [{ key: "name", value: { text: "Renamed" } }]),
  deleteCollectionEntry: (a) => a.deleteCollectionEntry("lists/items", "e1"),
  moveCollectionEntry: (a) => a.moveCollectionEntry("lists/items", "e1", 1),
  previewCommand: (a) => a.previewCommand("lists", "add", { item_id: null, date: "2026-10-12" }),
  runCommand: (a) => a.runCommand("lists", "add", { item_id: null, date: "2026-10-12" }, "t"),
  getTheme: (a) => a.getTheme(),
  setTheme: (a) => a.setTheme("dark"),
  getBackupsKept: (a) => a.getBackupsKept(),
  setBackupsKept: (a) => a.setBackupsKept(3),
  getDailyBackupOn: (a) => a.getDailyBackupOn(),
  setDailyBackupOn: (a) => a.setDailyBackupOn(false),
  readLogTail: (a) => a.readLogTail(200),
  dataInfo: (a) => a.dataInfo(),
  backupDb: (a) => a.backupDb("/backups/diurna-backup.sqlite"),
};

const ROWS = (contract.commands as ContractEntry[]).map(
  (c) => [c.method, c.command, c.args] as [keyof Api, string, object | undefined],
);

describe("field values on the wire", () => {
  it.each([
    ["flag", { flag: true }],
    ["day", { day: "2026-10-20" }],
    ["text", { text: "Budget" }],
    ["choice", { choice: "easy" }],
    ["number", { number: 6.5 }],
    ["duration", { duration: 340 }],
  ] as const)("sends a %s value tagged by its kind", async (_kind, value) => {
    const invoke = vi.fn().mockResolvedValue(null);
    await createApi(invoke).setPluginField({ item_id: "i", date: "2026-10-12", plugin: "p", key: "k", phase: "actual" }, value);
    expect(invoke).toHaveBeenCalledWith("set_plugin_field", {
      slot: { item_id: "i", date: "2026-10-12", plugin: "p", key: "k", phase: "actual" },
      value,
    });
  });

  it("reads the series-level values with a null date and clears a day's value", async () => {
    const invoke = vi.fn().mockResolvedValue([]);
    const api = createApi(invoke);
    await api.pluginFields("i", null);
    expect(invoke).toHaveBeenLastCalledWith("plugin_fields", { item_id: "i", date: null });
    await api.clearPluginField({ item_id: "i", date: "2026-10-12", plugin: "p", key: "k", phase: "plan" });
    expect(invoke).toHaveBeenLastCalledWith("clear_plugin_field", {
      slot: { item_id: "i", date: "2026-10-12", plugin: "p", key: "k", phase: "plan" },
    });
  });
});

describe("task commands", () => {
  it("sends a root task with no link as nulls, not omitted arguments", async () => {
    const invoke = vi.fn().mockResolvedValue("new");
    const api = createApi(invoke);
    const fields = { text: "Plan", due: null, priority: null, estimate_min: null };
    await expect(api.addTask(fields, null, null)).resolves.toBe("new");
    expect(invoke).toHaveBeenLastCalledWith("add_task", { fields, parent_id: null, link: null });
    await api.setTodoParent("t", null);
    expect(invoke).toHaveBeenLastCalledWith("set_todo_parent", { id: "t", parent_id: null });
  });

  it("sends a task line with a parent and a link as named arguments", async () => {
    const invoke = vi.fn().mockResolvedValue({ id: "new", warnings: [], undo_step: null });
    const api = createApi(invoke);
    await expect(api.addTaskLine("Draft due fri", null, null)).resolves.toEqual({ id: "new", warnings: [], undo_step: null });
    expect(invoke).toHaveBeenLastCalledWith("add_task_line", { text: "Draft due fri", parent_id: null, link: null });
    await api.addTaskLine("Sub", "t", { item_id: "i", date: "2026-10-12" });
    expect(invoke).toHaveBeenLastCalledWith("add_task_line", { text: "Sub", parent_id: "t", link: { item_id: "i", date: "2026-10-12" } });
  });

  it("rejects a refused move with the backend's ApiError", async () => {
    const api = createApi(() => Promise.reject({ code: "invalid", message: "cycle" }));
    await expect(api.setTodoParent("a", "b")).rejects.toMatchObject({ code: "invalid", message: "cycle" });
  });
});

describe("fill commands", () => {
  it("sends the plan's assignments as they are, in one call", async () => {
    const invoke = vi.fn().mockResolvedValue({ linked: [], skipped: [], undo_step: null });
    const assignments = [...fillAssignments];
    await expect(createApi(invoke).applyFill(assignments)).resolves.toEqual({ linked: [], skipped: [], undo_step: null });
    expect(invoke).toHaveBeenCalledTimes(1);
    expect(invoke).toHaveBeenCalledWith("apply_fill", { assignments });
  });

  it("reads the plan and the block loads without arguments the backend would ignore", async () => {
    const invoke = vi.fn().mockResolvedValue(null);
    const api = createApi(invoke);
    await api.fillPlan();
    expect(invoke).toHaveBeenLastCalledWith("fill_plan", undefined);
    await api.blockLoads("2026-10-11", "2026-10-17");
    expect(invoke).toHaveBeenLastCalledWith("block_loads", { from: "2026-10-11", to: "2026-10-17" });
  });

  it("sends only the assignment's own keys, which the backend insists on", async () => {
    const invoke = vi.fn().mockResolvedValue({ linked: [], skipped: [], undo_step: null });
    const [first] = fillAssignments;
    const richer = { ...first, title: "Write report", extra: 1 };
    await createApi(invoke).applyFill([richer]);
    expect(invoke).toHaveBeenCalledWith("apply_fill", { assignments: [first] });
  });

  it("passes the backend's ApiError for a rejected skip on", async () => {
    const api = createApi(() => Promise.reject({ code: "invalid", message: "bad date" }));
    await expect(api.skipFill("f1", "b", "soon")).rejects.toMatchObject({ code: "invalid" });
  });
});

describe("command mapping", () => {
  it.each(ROWS)("%s calls %s with snake_case arguments", async (method, command, args) => {
    const invoke = vi.fn().mockResolvedValue(null);
    await CALLS[method](createApi(invoke));
    expect(invoke).toHaveBeenCalledTimes(1);
    expect(invoke).toHaveBeenCalledWith(command, args);
  });

  it("covers every method of the Api interface exactly once", () => {
    const methods = Object.keys(createApi(vi.fn())).sort();
    expect(ROWS.map((r) => r[0]).sort()).toEqual(methods);
    expect(Object.keys(CALLS).sort()).toEqual(methods);
    expect(new Set(ROWS.map((r) => r[1])).size).toBe(ROWS.length);
  });

  it("covers the 88 commands in the contract fixture and registered in lib.rs", () => {
    expect(ROWS).toHaveLength(88);
  });
});
