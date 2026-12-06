import { fireEvent, screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { type Api, ApiError, type Assignment, type FieldSlot, type FieldValue, type FillPlan, type PluginData, type Todo } from "./lib/api";
import { createDemoApi } from "./demo/demoApi";
import { deferred } from "./test/async";
import { emptyPluginsUpdate } from "./test/fakeApi";
import { makeItem, makeItemType, makeOccurrence, makePlugin } from "./test/fixtures";
import { mockNarrow, restoreMatchMedia } from "./test/narrow";
import { collapseKey } from "./lib/todoCollapse";
import { renderApp } from "./test/renderApp";
import { ITEMS, OCCURRENCES, section } from "./test/todoApp";
import { createTodoApi, makeTodo } from "./test/todoApi";
import { emptyFillPlan, makeBlockLoad } from "./test/todoFixtures";
import { findTodoItem, hasTodoItem, todoItem } from "./test/todoRows";

beforeEach(() => localStorage.clear());
afterEach(() => restoreMatchMedia());

/** The Friday block of the shared items: "Deep work", Fri 16 Oct, 9am. */
const FRI = { item_id: "fri", date: "2026-10-16" };
const FRI_LOAD = makeBlockLoad("fri", "2026-10-16", { title: "Deep work", start_min: 540, end_min: 660 });

const assignment = (todoId: string, extra: Partial<Assignment> = {}): Assignment => ({
  todo_id: todoId,
  ...FRI,
  minutes: 30,
  late: false,
  ...extra,
});

/** Pool leaves with estimates; the plan below places two of them and leaves three out, and one has no estimate. */
const POOL: Todo[] = [
  makeTodo("reply", { text: "Reply to review comments", estimate_min: 30 }),
  makeTodo("physio", { text: "Book physio", estimate_min: 20, due: "2026-10-15" }),
  makeTodo("big", { text: "Plan the offsite", estimate_min: 300 }),
  makeTodo("taxes", { text: "File the taxes", estimate_min: 60, due: "2026-10-17" }),
  makeTodo("garden", { text: "Water the garden", estimate_min: 45 }),
  makeTodo("idea", { text: "Think about the talk" }),
];

const PLAN: FillPlan = emptyFillPlan({
  assignments: [assignment("reply"), assignment("physio", { minutes: 20, late: true })],
  unplaced: [
    { todo_id: "garden", reason: "no_space" },
    { todo_id: "big", reason: "too_big" },
    { todo_id: "taxes", reason: "no_space_before_due" },
  ],
  blocks: [FRI_LOAD],
});

function setup(todos: Todo[] = POOL, plan: FillPlan = PLAN, overrides = {}) {
  const fake = createTodoApi({ todos, items: ITEMS, occurrences: OCCURRENCES, plan, blockLoads: [FRI_LOAD], overrides });
  return { ...fake, ...renderApp({ api: fake.api }) };
}

const quickAddInput = () => screen.getByRole("combobox", { name: "Quick add" });

describe("tentative blocks in the sidebar", () => {
  it("shows the block, the day and the time under a pool leaf, with ✓ and × named after the todo", async () => {
    setup();
    const row = await findTodoItem("Reply to review comments");
    expect(row).toHaveTextContent("→ Deep work, Fri 9am");
    expect(within(row).queryByText("late")).toBeNull();
    expect(within(row).getByRole("button", { name: "Accept Reply to review comments" })).toHaveTextContent("✓");
    expect(within(row).getByRole("button", { name: "Not in this block: Reply to review comments" })).toHaveTextContent("×");
  });

  it("marks a todo planned after its due date as late", async () => {
    setup();
    const row = await findTodoItem("Book physio");
    expect(row).toHaveTextContent("→ Deep work, Fri 9am");
    expect(within(row).getByText("late")).toBeInTheDocument();
  });

  it("accepts with ✓ through applyFill, which checks the proposal against a fresh plan", async () => {
    const { calls } = setup();
    const row = await findTodoItem("Reply to review comments");
    await userEvent.click(within(row).getByRole("button", { name: "Accept Reply to review comments" }));
    expect(calls("applyFill")).toEqual([[[assignment("reply")]]]);
    expect(calls("linkTodo")).toEqual([]);
    // The todo is scheduled now: it left the inbox for Scheduled.
    await waitFor(() =>
      expect(within(section("Scheduled")).getByRole("checkbox", { name: "Reply to review comments" })).toBeInTheDocument(),
    );
  });

  it("says so and reads the plan again when the block no longer has room (the proposal went stale)", async () => {
    const applyFill = vi.fn(async (assignments: Assignment[]) => ({ linked: [], skipped: assignments, undo_step: null }));
    const { calls, setPlan } = setup(POOL, PLAN, { applyFill });
    const row = await findTodoItem("Reply to review comments");
    const reads = calls("fillPlan").length;
    // The block has ended meanwhile: the fresh plan has no proposals.
    setPlan(emptyFillPlan({ unplaced: [{ todo_id: "reply", reason: "no_space" }] }));
    await userEvent.click(within(row).getByRole("button", { name: "Accept Reply to review comments" }));
    expect(await screen.findByText("That block no longer has room")).toBeInTheDocument();
    expect(calls("linkTodo")).toEqual([]);
    await waitFor(() => expect(calls("fillPlan").length).toBeGreaterThan(reads));
    await waitFor(() => expect(todoItem("Reply to review comments")).not.toHaveTextContent("→ Deep work"));
  });

  it("keeps ✓ and × together in one box that does not break, with the block as their description", async () => {
    setup();
    const row = await findTodoItem("Reply to review comments");
    const accept = within(row).getByRole("button", { name: "Accept Reply to review comments" });
    const skip = within(row).getByRole("button", { name: "Not in this block: Reply to review comments" });
    const actions = accept.closest(".todo-tentative-actions");
    expect(actions).not.toBeNull();
    expect(actions).toContainElement(skip);
    expect(accept).toHaveAccessibleDescription("→ Deep work, Fri 9am");
    expect(skip).toHaveAccessibleDescription("→ Deep work, Fri 9am");
  });

  it("answers × with skipFill for that block, and shows what the next plan says", async () => {
    const { calls, setPlan } = setup();
    const row = await findTodoItem("Reply to review comments");
    setPlan(emptyFillPlan({ assignments: [assignment("physio", { late: true })], blocks: [FRI_LOAD] }));
    await userEvent.click(within(row).getByRole("button", { name: "Not in this block: Reply to review comments" }));
    expect(calls("skipFill")).toEqual([["reply", "fri", "2026-10-16"]]);
    await waitFor(() => expect(todoItem("Reply to review comments")).not.toHaveTextContent("→ Deep work"));
  });

  it("keeps the ✓ button of a row when the plan reloads and the proposal stays", async () => {
    setup();
    const accept = await screen.findByRole("button", { name: "Accept Reply to review comments" });
    // Any list change reloads the plan; the same proposal must not redraw its buttons.
    await userEvent.click(screen.getByRole("checkbox", { name: "Water the garden" }));
    await waitFor(() => expect(within(section("Done (1)")).getByRole("checkbox", { name: "Water the garden" })).toBeChecked());
    expect(screen.getByRole("button", { name: "Accept Reply to review comments" })).toBe(accept);
  });

  it("also shows the proposal for a carried-over leaf", async () => {
    const carried = makeTodo("missed", { text: "Outline section 3", estimate_min: 30, link: { item_id: "dw", date: "2026-10-13" } });
    setup([carried], emptyFillPlan({ assignments: [assignment("missed")], blocks: [FRI_LOAD] }));
    await findTodoItem("Outline section 3");
    const row = todoItem("Outline section 3", within(section("Carried over")));
    expect(row).toHaveTextContent("Missed in Deep work, Tue");
    expect(row).toHaveTextContent("→ Deep work, Fri 9am");
  });
});

describe("why a pool leaf is not planned", () => {
  const chips = (row: HTMLElement) => row.querySelector<HTMLElement>(":scope > .todo-chips");

  it("says a leaf with no estimate won't be planned", async () => {
    setup();
    const row = await findTodoItem("Think about the talk");
    expect(chips(row)).toHaveTextContent("No estimate — won't be planned");
  });

  it("shows the two short notes on the leaves the fill left out", async () => {
    setup();
    expect(chips(await findTodoItem("File the taxes"))).toHaveTextContent("No open block before it's due");
    expect(chips(todoItem("Water the garden"))).toHaveTextContent("No open block with room");
    // A planned leaf has none of these.
    expect(chips(todoItem("Reply to review comments"))).not.toHaveTextContent(/Bigger|No open block|No estimate/);
  });

  it("gives a todo that is too long and bigger than every block the one warning, with Split…", async () => {
    setup(); // "Plan the offsite" is 300m, over the 90m threshold, and too_big
    const line = chips(await findTodoItem("Plan the offsite"));
    expect(line).toHaveTextContent("Too long");
    expect(line).not.toHaveTextContent("Bigger than every open block");
    expect(within(line as HTMLElement).getByRole("button", { name: "Split Plan the offsite into subtasks" })).toBeInTheDocument();
  });

  it("puts the other reasons after the Too long warning and Split…, in a muted tone", async () => {
    setup(
      [makeTodo("long", { text: "Write the thesis chapter", estimate_min: 120 })],
      emptyFillPlan({ unplaced: [{ todo_id: "long", reason: "no_space" }] }),
    );
    const line = chips(await findTodoItem("Write the thesis chapter")) as HTMLElement;
    const children = Array.from(line.children);
    const warning = children.findIndex((c) => c.textContent?.includes("Too long"));
    const split = children.findIndex((c) => c.textContent === "Split…");
    const note = children.findIndex((c) => c.textContent === "No open block with room");
    expect(warning).toBeGreaterThanOrEqual(0);
    expect(split).toBeGreaterThan(warning);
    expect(note).toBeGreaterThan(split);
    expect(children[note]).not.toHaveClass("todo-chip-warn");
  });

  it("does not note a leaf that a link to a block ahead already covers, nor a parent", async () => {
    const todos = [
      makeTodo("scheduled", { text: "Slides", link: { item_id: "later", date: "2026-10-22" } }),
      makeTodo("parent", { text: "Write report" }),
      makeTodo("part", { text: "Draft", parent_id: "parent", estimate_min: 40 }),
    ];
    setup(todos, emptyFillPlan({ assignments: [assignment("part", { minutes: 40 })], blocks: [FRI_LOAD] }));
    const slides = await findTodoItem("Slides");
    expect(chips(slides)).toBeNull();
    expect(chips(todoItem("Write report"))).not.toHaveTextContent("No estimate");
  });
});

describe("Plan all", () => {
  it("shows only when something is proposed, and counts the proposals", async () => {
    setup(POOL, emptyFillPlan({ unplaced: [{ todo_id: "big", reason: "too_big" }] }));
    await findTodoItem("Plan the offsite");
    expect(screen.queryByRole("button", { name: /^Plan all/ })).toBeNull();
  });

  it("makes one applyFill call with the shown proposals and says what it did", async () => {
    const { calls } = setup();
    const button = await screen.findByRole("button", { name: "Plan all (2)" });
    expect(within(section("Inbox")).getByRole("button", { name: "Plan all (2)" })).toBe(button);
    await userEvent.click(button);
    expect(calls("applyFill")).toEqual([[[assignment("reply"), assignment("physio", { minutes: 20, late: true })]]]);
    expect(await screen.findByText("Planned 2 todos into blocks")).toBeInTheDocument();
    expect(calls("linkTodo")).toEqual([]);
  });

  it("counts the proposals that went stale in the toast", async () => {
    const applyFill = vi.fn(async (assignments: Assignment[]) => ({ linked: assignments.slice(0, 1), skipped: assignments.slice(1), undo_step: null }));
    setup(POOL, PLAN, { applyFill });
    await userEvent.click(await screen.findByRole("button", { name: "Plan all (2)" }));
    expect(await screen.findByText("Planned 1 todo into blocks · 1 no longer fit")).toBeInTheDocument();
  });

  it("is one step for ⌘Z", async () => {
    const undo = vi.fn(async () => ({ id: 9, label: "Plan todos into blocks" }));
    const { calls } = setup(POOL, PLAN, { undo });
    await userEvent.click(await screen.findByRole("button", { name: "Plan all (2)" }));
    await screen.findByText("Planned 2 todos into blocks");
    fireEvent.keyDown(document.body, { key: "z", metaKey: true });
    expect(await screen.findByText("Undid: Plan todos into blocks")).toBeInTheDocument();
    expect(undo).toHaveBeenCalledOnce();
    expect(calls("applyFill")).toHaveLength(1);
  });
});

describe("proposals under a collapsed parent", () => {
  const TALK: Todo[] = [
    makeTodo("talk", { text: "Prepare talk" }),
    makeTodo("slides", { text: "Draft slides", parent_id: "talk", estimate_min: 30 }),
    makeTodo("notes", { text: "Write notes", parent_id: "talk", estimate_min: 20 }),
    makeTodo("reply", { text: "Reply to review comments", estimate_min: 30 }),
  ];
  const TALK_PLAN = emptyFillPlan({
    assignments: [assignment("slides"), assignment("notes", { minutes: 20 }), assignment("reply")],
    blocks: [FRI_LOAD],
  });
  const chips = (row: HTMLElement) => row.querySelector<HTMLElement>(":scope > .todo-chips");

  it("shows +n proposed on the collapsed parent, so Plan all (n) counts no hidden rows", async () => {
    localStorage.setItem(collapseKey("sidebar"), JSON.stringify(["talk"]));
    setup(TALK, TALK_PLAN);
    const parent = await findTodoItem("Prepare talk");
    expect(hasTodoItem("Draft slides")).toBe(false);
    expect(chips(parent)).toHaveTextContent("+2 proposed");
    expect(within(parent).getByText("+2 proposed")).toHaveAttribute("title", "2 todos inside have a proposed block");
    // The visible leaf has its own line, and the button counts all three.
    expect(await screen.findByRole("button", { name: "Plan all (3)" })).toBeInTheDocument();
    expect(chips(todoItem("Reply to review comments"))).not.toHaveTextContent("proposed");
  });

  it("drops the chip when the parent is expanded, where the rows show their own proposals", async () => {
    localStorage.setItem(collapseKey("sidebar"), JSON.stringify(["talk"]));
    setup(TALK, TALK_PLAN);
    const parent = await findTodoItem("Prepare talk");
    await userEvent.click(within(parent).getByRole("button", { name: "Expand Prepare talk" }));
    expect(await findTodoItem("Draft slides")).toHaveTextContent("→ Deep work, Fri 9am");
    expect(chips(todoItem("Prepare talk"))).not.toHaveTextContent("proposed");
  });

  it("says nothing on a collapsed parent without proposals inside", async () => {
    localStorage.setItem(collapseKey("sidebar"), JSON.stringify(["talk"]));
    setup(TALK, emptyFillPlan({ assignments: [assignment("reply")], blocks: [FRI_LOAD] }));
    const parent = await findTodoItem("Prepare talk");
    expect(chips(parent)).not.toHaveTextContent("proposed");
  });
});

describe("the hint under Inbox when nothing is proposed", () => {
  const HINT = "Give a todo an estimate and turn on Open for todos in a block.";

  it("tells what to do when todos wait for a block and no block is open", async () => {
    setup(POOL, emptyFillPlan({ unplaced: [{ todo_id: "big", reason: "too_big" }] }));
    await findTodoItem("Plan the offsite");
    expect(within(section("Inbox")).getByText(HINT)).toBeInTheDocument();
  });

  it("tells what to do when blocks are open but no waiting todo has an estimate", async () => {
    setup([makeTodo("idea", { text: "Think about the talk" })], emptyFillPlan({ blocks: [FRI_LOAD] }));
    await findTodoItem("Think about the talk");
    expect(within(section("Inbox")).getByText(HINT)).toBeInTheDocument();
  });

  it("leaves it to the not-fit notice when estimated todos and open blocks exist but nothing fits", async () => {
    setup(POOL, emptyFillPlan({ unplaced: [{ todo_id: "big", reason: "too_big" }], blocks: [FRI_LOAD] }));
    await findTodoItem("Plan the offsite");
    expect(screen.queryByText(HINT)).toBeNull();
  });

  it("is not shown while the plan proposes something", async () => {
    setup();
    await findTodoItem("Reply to review comments");
    expect(screen.queryByText(HINT)).toBeNull();
  });

  it("keeps the empty-inbox text when there are no todos", async () => {
    setup([], emptyFillPlan());
    expect(await screen.findByText("Nothing unscheduled. Open a task block to assign todos to it.")).toBeInTheDocument();
    expect(screen.queryByText(HINT)).toBeNull();
  });

  it("is not shown when every todo already has a block", async () => {
    setup([makeTodo("booked", { text: "Booked", estimate_min: 30, link: FRI })], emptyFillPlan());
    await findTodoItem("Booked");
    expect(screen.queryByText(HINT)).toBeNull();
  });
});

describe("the notice for todos that do not fit", () => {
  const notice = () => screen.getByRole("list", { name: "Todos that do not fit" });

  it("lists them under the sections, those that miss a due date first, without repeating the row's reason", async () => {
    setup();
    await findTodoItem("Plan the offsite");
    expect(within(section("Doesn't fit")).getByRole("list", { name: "Todos that do not fit" })).toBe(notice());
    const items = within(notice()).getAllByRole("listitem");
    expect(items.map((li) => li.querySelector(".nf-text")?.textContent)).toEqual(["File the taxes", "Water the garden"]);
    // Due Saturday 17 Oct; the reason itself is the row's chip.
    expect(items[0]).toHaveTextContent("by Sat");
    expect(items[0]).not.toHaveTextContent("No open block");
    expect(items[1]).not.toHaveTextContent(/by |No open block/);
  });

  it("leaves out a todo bigger than every block: its chip and Split… cover it", async () => {
    setup(POOL, emptyFillPlan({ unplaced: [{ todo_id: "big", reason: "too_big" }], blocks: [FRI_LOAD] }));
    await findTodoItem("Plan the offsite");
    expect(screen.queryByRole("region", { name: "Doesn't fit" })).toBeNull();
  });

  it("keeps a todo bigger than every block that is not too long, so it has an action", async () => {
    // 75m is under the 90m threshold: no Too long and no Split… on its row, so the notice offers Add work time.
    const todos = [makeTodo("mid", { text: "Prepare the workshop", estimate_min: 75 })];
    setup(todos, emptyFillPlan({ unplaced: [{ todo_id: "mid", reason: "too_big" }], blocks: [FRI_LOAD] }));
    await findTodoItem("Prepare the workshop");
    const [item] = within(notice()).getAllByRole("listitem");
    expect(item).toHaveTextContent("Prepare the workshop");
    expect(within(item as HTMLElement).getByRole("button", { name: "Add work time for Prepare the workshop" })).toBeInTheDocument();
  });

  it("is not there when everything fits", async () => {
    setup(POOL, emptyFillPlan({ assignments: PLAN.assignments, blocks: [FRI_LOAD] }));
    await findTodoItem("Plan the offsite");
    expect(screen.queryByRole("region", { name: "Doesn't fit" })).toBeNull();
  });

  it("puts a block line for the due weekday into quick-add and focuses it", async () => {
    setup();
    await userEvent.click(await screen.findByRole("button", { name: "Add work time for File the taxes" }));
    // Due Saturday 17 Oct.
    expect(quickAddInput()).toHaveValue("/block Work sat +todos ");
    expect(quickAddInput()).toHaveFocus();
  });

  it("prefills today for a todo due today", async () => {
    setup(
      [makeTodo("rent", { text: "Pay the rent", estimate_min: 20, due: "2026-10-14" })],
      emptyFillPlan({ unplaced: [{ todo_id: "rent", reason: "no_space_before_due" }] }),
    );
    await userEvent.click(await screen.findByRole("button", { name: "Add work time for Pay the rent" }));
    expect(quickAddInput()).toHaveValue("/block Work today +todos ");
  });

  it("closes the narrow window's drawer and still focuses quick-add", async () => {
    mockNarrow();
    setup();
    await userEvent.click(within(screen.getByRole("banner")).getByRole("button", { name: /^Todos/ }));
    await userEvent.click(await screen.findByRole("button", { name: "Add work time for Water the garden" }));
    expect(screen.getByRole("complementary", { name: "Sidebar" })).not.toHaveClass("open");
    expect(quickAddInput()).toHaveValue("/block Work tomorrow +todos ");
    await waitFor(() => expect(quickAddInput()).toHaveFocus());
  });

  it("falls back to tomorrow for a todo with no due date", async () => {
    setup();
    await userEvent.click(await screen.findByRole("button", { name: "Add work time for Water the garden" }));
    expect(quickAddInput()).toHaveValue("/block Work tomorrow +todos ");
    expect(quickAddInput()).toHaveFocus();
  });

  it("drops the todo from the notice once a block takes it", async () => {
    const { setPlan } = setup();
    await findTodoItem("Water the garden");
    expect(within(notice()).getByText("Water the garden")).toBeInTheDocument();
    setPlan({ ...PLAN, assignments: [assignment("garden", { minutes: 45 })], unplaced: PLAN.unplaced.filter((u) => u.todo_id !== "garden") });
    await userEvent.click(screen.getByRole("checkbox", { name: "Think about the talk" })); // any change reloads the plan
    await waitFor(() => expect(within(notice()).queryByText("Water the garden")).toBeNull());
    expect(hasTodoItem("Water the garden")).toBe(true);
  });
});

describe("quick-add and the +todos line", () => {
  it("asks for the prefilled line and shows no error for it", async () => {
    const parseReadings = vi.fn(async () => [
      { type_id: "core/block", title: "Work", date: "2026-10-17", start_min: 540, dur_min: 90, recur: null, preset: null, open: true },
    ]);
    setup(POOL, PLAN, { parseReadings });
    await userEvent.click(await screen.findByRole("button", { name: "Add work time for File the taxes" }));
    await waitFor(() => expect(parseReadings).toHaveBeenCalledWith("/block Work sat +todos", "2026-10-14"));
    expect(screen.queryByRole("alert")).toBeNull();
    expect(quickAddInput()).toHaveValue("/block Work sat +todos ");
  });

  it("is read by the demo's parser as an open block named Work, like the backend's", async () => {
    const [block] = await createDemoApi().parseReadings("/block Work sat +todos", "2026-10-14");
    expect(block).toMatchObject({ type_id: "core/block", title: "Work", date: "2026-10-17", open: true });
  });
});

// The panel.

/** A weekly study block on Tuesday 13 Oct, open nowhere yet. */
const STUDY = makeItem("study", { type_id: "core/block", title: "Study", recur: "weekly", date: "2026-10-06", start_min: 600, dur_min: 90 });
const STUDY_OCCURRENCE = makeOccurrence("study", "2026-10-13", [600, 690], { title: "Study", type_id: "core/block", recurring: true });
const CORE = makePlugin("core", "Events and blocks", {
  builtin: true,
  provides: {
    item_types: [
      makeItemType("core/block", {
        label: "Task block",
        fields: [{ key: "open", label: "Open for todos", kind: "flag", phase: "plan", help: "" }],
      }),
    ],
    extensions: [],
    collections: [],
    commands: [],
    settings: [],
  },
});

/** Stored `open` values: the series level and the days that differ. */
interface OpenStore {
  series: boolean | null;
  days: Record<string, boolean>;
}

const dataOf = (value: boolean | undefined): PluginData[] =>
  value === undefined ? [] : [{ plugin: "core", plan: [{ key: "open", value: { flag: value } }], actual: [] }];

/** The panel tests' api: todos, a plan, block loads, the core plugin and an `open` value that writes are kept in. */
function setupPanel(
  options: { todos?: Todo[]; plan?: FillPlan; open?: OpenStore; loads?: ReturnType<typeof makeBlockLoad>[]; overrides?: Partial<Api> } = {},
) {
  const open: OpenStore = options.open ?? { series: null, days: {} };
  const write = vi.fn(async ({ date }: FieldSlot, value: FieldValue) => {
    const flag = "flag" in value && value.flag;
    if (date === null) open.series = flag;
    else open.days[date] = flag;
  });
  const clear = vi.fn(async ({ date }: FieldSlot) => {
    if (date !== null) delete open.days[date];
  });
  const fake = createTodoApi({
    todos: options.todos ?? POOL,
    items: [...ITEMS, STUDY],
    occurrences: [...OCCURRENCES, STUDY_OCCURRENCE],
    plan: options.plan ?? PLAN,
    blockLoads: options.loads ?? [FRI_LOAD],
    overrides: {
      pluginState: async () => emptyPluginsUpdate({ revision: 1, plugins: [CORE] }),
      pluginFields: async (id, day) => {
        if (id === "study") return day === null ? dataOf(open.series ?? undefined) : dataOf(open.days[day] ?? open.series ?? undefined);
        return dataOf(open.days[day ?? ""] ?? open.series ?? undefined);
      },
      setPluginField: write,
      clearPluginField: clear,
      ...options.overrides,
    },
  });
  return { ...fake, write, clear, ...renderApp({ api: fake.api }) };
}

const openBlock = async (name: RegExp) => {
  const [box] = await screen.findAllByRole("button", { name });
  await userEvent.click(box as HTMLElement);
  const aside = await screen.findByRole("complementary", { name: "Item details" });
  await within(aside).findByRole("heading", { name: "Todos for this block" });
  return aside;
};

describe("the block's header and proposals in the panel", () => {
  it("writes how many leaves are done and how much room is left", async () => {
    setupPanel({ loads: [{ ...FRI_LOAD, linked_done: 2, linked_open: 3, free_min: 45, remaining_min: 120 }] });
    const aside = await openBlock(/^Deep work, Fri/);
    expect(await within(aside).findByText("2 of 5 done · 45m free")).toBeInTheDocument();
  });

  it("leaves out the free time of a block that is over, and says nothing about an empty block with no room", async () => {
    setupPanel({ loads: [{ ...FRI_LOAD, linked_done: 1, linked_open: 1, free_min: 0, remaining_min: 0 }] });
    const aside = await openBlock(/^Deep work, Fri/);
    expect(await within(aside).findByText("1 of 2 done")).toBeInTheDocument();
  });

  it("lists the plan's proposals for this block as dashed Proposed rows", async () => {
    setupPanel();
    const aside = await openBlock(/^Deep work, Fri/);
    const list = await within(aside).findByRole("list", { name: "Proposed todos" });
    const rows = within(list).getAllByRole("listitem");
    expect(rows).toHaveLength(2);
    expect(rows[0]).toHaveTextContent("Proposed");
    expect(rows[0]).toHaveTextContent("Reply to review comments");
    expect(rows[0]).toHaveTextContent("30m");
    expect(rows[1]).toHaveTextContent("Book physio");
    expect(within(rows[1] as HTMLElement).getByText("late")).toBeInTheDocument();
  });

  it("accepts a proposal with ✓ (applyFill, checked against a fresh plan) and refuses it with × (skipFill)", async () => {
    const { calls } = setupPanel();
    const aside = await openBlock(/^Deep work, Fri/);
    const list = await within(aside).findByRole("list", { name: "Proposed todos" });
    await userEvent.click(within(list).getByRole("button", { name: "Accept Reply to review comments" }));
    expect(calls("applyFill")).toEqual([[[assignment("reply")]]]);
    expect(calls("linkTodo")).toEqual([]);
    await userEvent.click(within(list).getByRole("button", { name: "Not in this block: Book physio" }));
    expect(calls("skipFill")).toEqual([["physio", "fri", "2026-10-16"]]);
  });

  it("says so when the proposal went stale instead of linking the todo", async () => {
    const applyFill = vi.fn(async (assignments: Assignment[]) => ({ linked: [], skipped: assignments, undo_step: null }));
    setupPanel({ overrides: { applyFill } });
    const aside = await openBlock(/^Deep work, Fri/);
    const list = await within(aside).findByRole("list", { name: "Proposed todos" });
    await userEvent.click(within(list).getByRole("button", { name: "Accept Reply to review comments" }));
    expect(await screen.findByText("That block no longer has room")).toBeInTheDocument();
  });

  it("shows no Proposed list for a block the plan does not fill", async () => {
    setupPanel({ plan: emptyFillPlan() });
    const aside = await openBlock(/^Deep work, Fri/);
    expect(within(aside).queryByRole("list", { name: "Proposed todos" })).toBeNull();
  });

  it("names the ancestors of a linked todo whose parent is not linked here", async () => {
    const todos = [
      makeTodo("report", { text: "Write report" }),
      makeTodo("draft", { text: "Draft", parent_id: "report" }),
      makeTodo("intro", { text: "Intro", parent_id: "draft", link: FRI }),
      makeTodo("plain", { text: "Send invoice", link: FRI }),
    ];
    setupPanel({ todos, plan: emptyFillPlan() });
    const aside = await openBlock(/^Deep work, Fri/);
    const intro = todoItem("Intro", within(aside));
    expect(intro.querySelector(".todo-path")).toHaveTextContent("Write report › Draft");
    expect(todoItem("Send invoice", within(aside)).querySelector(".todo-path")).toBeNull();
  });

  it("does not repeat the path inside a linked parent, whose own row says it", async () => {
    const todos = [
      makeTodo("report", { text: "Write report", link: FRI }),
      makeTodo("draft", { text: "Draft", parent_id: "report" }),
    ];
    setupPanel({ todos, plan: emptyFillPlan() });
    const aside = await openBlock(/^Deep work, Fri/);
    await within(aside).findByRole("checkbox", { name: "Draft" });
    expect(aside.querySelector(".todo-path")).toBeNull();
  });
});

describe("Fill this block with todos", () => {
  it("is the block's open flag: one switch, and no second 'Open for todos' cell in the plan grid", async () => {
    setupPanel();
    const aside = await openBlock(/^Deep work, Fri/);
    expect(within(aside).getByRole("switch", { name: "Fill this block with todos" })).not.toBeChecked();
    expect(within(aside).queryByText("Open for todos")).toBeNull();
    expect(within(aside).queryByRole("checkbox", { name: /Open for todos/ })).toBeNull();
  });

  it("is not shown before the block's values have loaded, so it never says Off for a block that is on", async () => {
    const values = deferred<PluginData[]>();
    setupPanel({ overrides: { pluginFields: () => values.promise } });
    const aside = await openBlock(/^Deep work, Fri/);
    expect(within(aside).queryByRole("switch", { name: "Fill this block with todos" })).toBeNull();
    values.resolve(dataOf(true));
    expect(await within(aside).findByRole("switch", { name: "Fill this block with todos" })).toBeChecked();
  });

  it("shows why a write was refused under the switch", async () => {
    const refuse = vi.fn(async () => {
      throw new ApiError("invalid", "A block cannot be opened while it is running");
    });
    setupPanel({ overrides: { setPluginField: refuse } });
    const aside = await openBlock(/^Deep work, Fri/);
    await userEvent.click(await within(aside).findByRole("switch", { name: "Fill this block with todos" }));
    expect(await within(aside).findByText("A block cannot be opened while it is running")).toBeInTheDocument();
    expect(within(aside).getByRole("switch", { name: "Fill this block with todos" })).not.toBeChecked();
  });

  it("drops a refusal when another block is shown", async () => {
    const refuse = vi.fn(async () => {
      throw new ApiError("invalid", "A block cannot be opened while it is running");
    });
    setupPanel({ overrides: { setPluginField: refuse } });
    const aside = await openBlock(/^Deep work, Fri/);
    await userEvent.click(await within(aside).findByRole("switch", { name: "Fill this block with todos" }));
    expect(await within(aside).findByText("A block cannot be opened while it is running")).toBeInTheDocument();
    await openBlock(/^Study, Tue/);
    expect(await within(aside).findByRole("switch", { name: "Fill this block with todos" })).toBeInTheDocument();
    expect(within(aside).queryByText("A block cannot be opened while it is running")).toBeNull();
  });

  it("writes the item's own value for a block that does not repeat", async () => {
    const { write } = setupPanel();
    const aside = await openBlock(/^Deep work, Fri/);
    await userEvent.click(within(aside).getByRole("switch", { name: "Fill this block with todos" }));
    expect(write).toHaveBeenCalledOnce();
    expect(write).toHaveBeenCalledWith({ item_id: "fri", date: "2026-10-16", plugin: "core", key: "open", phase: "plan" }, { flag: true });
    await waitFor(() => expect(within(aside).getByRole("switch", { name: "Fill this block with todos" })).toBeChecked());
    expect(within(aside).queryByText(/for this day only/)).toBeNull(); // a one-off has no days to set apart
  });

  it("writes the series-level value of a repeating block, whatever the scope", async () => {
    const { write } = setupPanel();
    const aside = await openBlock(/^Study, Tue/);
    // The panel opens with "This day"; the switch is for the series all the same.
    await userEvent.click(within(aside).getByRole("switch", { name: "Fill this block with todos" }));
    expect(write).toHaveBeenCalledOnce();
    expect(write).toHaveBeenCalledWith({ item_id: "study", date: null, plugin: "core", key: "open", phase: "plan" }, { flag: true });
    await waitFor(() => expect(within(aside).getByRole("switch", { name: "Fill this block with todos" })).toBeChecked());
  });

  it("turns one day of a repeating block the other way, and puts the series value back", async () => {
    const { write, clear } = setupPanel({ open: { series: true, days: {} } });
    const aside = await openBlock(/^Study, Tue/);
    expect(await within(aside).findByRole("switch", { name: "Fill this block with todos" })).toBeChecked();
    await userEvent.click(within(aside).getByRole("button", { name: "Turn off for this day only" }));
    expect(write).toHaveBeenCalledExactlyOnceWith({ item_id: "study", date: "2026-10-13", plugin: "core", key: "open", phase: "plan" }, { flag: false });
    // The series is still on; this day says otherwise.
    expect(await within(aside).findByText(/This day is closed, unlike the series\./)).toBeInTheDocument();
    expect(within(aside).getByRole("switch", { name: "Fill this block with todos" })).toBeChecked();
    await userEvent.click(within(aside).getByRole("button", { name: "Use series value" }));
    expect(clear).toHaveBeenCalledExactlyOnceWith({ item_id: "study", date: "2026-10-13", plugin: "core", key: "open", phase: "plan" });
    expect(await within(aside).findByRole("button", { name: "Turn off for this day only" })).toBeInTheDocument();
  });
});
