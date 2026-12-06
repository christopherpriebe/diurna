import { screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { collapseKey } from "./lib/todoCollapse";
import { itemHit, page, todoHit } from "./test/searchHits";
import { palette, searchFor } from "./test/searchApp";
import { section, setupTodoApp, sidebar } from "./test/todoApp";
import { makeTodo } from "./test/todoFixtures";
import { findTodoItem, hasTodoItem, todoItem, todoLevel, twistyOf } from "./test/todoRows";

beforeEach(() => localStorage.clear());

/** A report with parts, a loose todo, and a link-free layout: everything is in the inbox. */
const REPORT = [
  makeTodo("report", { text: "Write report", due: "2026-10-16", priority: "high", estimate_min: 180 }),
  makeTodo("draft", { text: "Draft", parent_id: "report", estimate_min: 120 }),
  makeTodo("intro", { text: "Intro", parent_id: "draft", estimate_min: 60 }),
  makeTodo("outline", { text: "Outline", parent_id: "report" }),
  makeTodo("physio", { text: "Book physio" }),
];

const item = (scope: HTMLElement, name: string) => todoItem(name, within(scope));

describe("the sidebar's trees", () => {
  it("shows subtasks under their todo with the chips and the counts", async () => {
    setupTodoApp(REPORT);
    const inbox = await within(sidebar()).findByRole("region", { name: "Inbox" });
    await within(inbox).findByRole("checkbox", { name: "Write report" });
    const report = item(inbox, "Write report");
    expect(within(item(inbox, "Draft")).getByRole("checkbox", { name: "Intro" })).toBeInTheDocument();
    expect(report.querySelector(":scope > .todo-chips")).toHaveTextContent("Fri");
    expect(report.querySelector(":scope > .todo-chips")).toHaveTextContent("Guess 3h → Parts 1h");
    expect(report.querySelector(":scope > .todo-chips")).toHaveTextContent("1 part has no estimate");
    expect(report.querySelector(":scope > .todo-chips")).toHaveTextContent("0/2");
    // Subtasks inherit the date and the priority from the report, and do not repeat them.
    expect(item(inbox, "Intro").querySelector(".todo-chip-due, .todo-chip-priority")).toBeNull();
    expect(item(inbox, "Intro")).not.toHaveTextContent("from Write report");
    // Every todo is a row, nested in its parent's.
    expect(within(inbox).getAllByRole("checkbox")).toHaveLength(5);
  });

  it("adds a subtask with + subtask: one addTask under that todo", async () => {
    const { calls } = setupTodoApp(REPORT);
    await findTodoItem("Draft");
    await userEvent.click(screen.getByRole("button", { name: "Add subtask to Draft" }));
    await userEvent.type(await screen.findByRole("textbox", { name: /^Text of the new subtask/ }), "Check sources{Enter}");
    expect(calls("addTask")).toEqual([
      [{ text: "Check sources", due: null, priority: null, estimate_min: null }, "draft", null],
    ]);
    const added = await findTodoItem("Check sources", within(item(section("Inbox"), "Draft")));
    expect(todoLevel(added)).toBe(3);
    expect(screen.getByRole("button", { name: "Add subtask to Draft" })).toHaveFocus();
  });

  it("indents with Alt+→: setTodoParent under the previous sibling, and focus stays on the moved row", async () => {
    const { calls } = setupTodoApp(REPORT);
    const box = await screen.findByRole("checkbox", { name: "Outline" });
    box.focus();
    await userEvent.keyboard("{Alt>}{ArrowRight}{/Alt}");
    expect(calls("setTodoParent")).toEqual([["outline", "draft"]]);
    await waitFor(() => expect(item(item(section("Inbox"), "Draft"), "Outline")).toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("checkbox", { name: "Outline" })).toHaveFocus());
  });

  it("outdents with Alt+←: setTodoParent to the parent's own parent", async () => {
    const { calls } = setupTodoApp(REPORT);
    (await screen.findByRole("checkbox", { name: "Intro" })).focus();
    await userEvent.keyboard("{Alt>}{ArrowLeft}{/Alt}");
    expect(calls("setTodoParent")).toEqual([["intro", "report"]]);
    await waitFor(() => expect(todoLevel(item(item(section("Inbox"), "Write report"), "Intro"))).toBe(2));
  });

  it("indents and outdents with the row's buttons, and hides them where the key does nothing", async () => {
    const { calls } = setupTodoApp(REPORT);
    await findTodoItem("Outline");
    expect(screen.queryByRole("button", { name: "Indent Draft" })).toBeNull(); // the first sibling
    expect(screen.queryByRole("button", { name: "Outdent Write report" })).toBeNull(); // a root
    await userEvent.click(screen.getByRole("button", { name: "Indent Outline" }));
    expect(calls("setTodoParent")).toEqual([["outline", "draft"]]);
    await waitFor(() => expect(item(item(section("Inbox"), "Draft"), "Outline")).toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("checkbox", { name: "Outline" })).toHaveFocus());
    await userEvent.click(screen.getByRole("button", { name: "Outdent Intro" }));
    expect(calls("setTodoParent")).toEqual([
      ["outline", "draft"],
      ["intro", "report"],
    ]);
  });

  it("keeps focus on a row that outdenting sends to another section", async () => {
    // "Slides" is covered by its parent's missed block; as a root it is unlinked and goes to the Inbox.
    const { calls } = setupTodoApp([
      makeTodo("prep", { text: "Prepare talk", link: { item_id: "dw", date: "2026-10-13" } }),
      makeTodo("part", { text: "Slides", parent_id: "prep" }),
    ]);
    const carried = await within(sidebar()).findByRole("region", { name: "Carried over" });
    within(carried).getByRole("checkbox", { name: "Slides" }).focus();
    await userEvent.keyboard("{Alt>}{ArrowLeft}{/Alt}");
    expect(calls("setTodoParent")).toEqual([["part", null]]);
    await waitFor(() => expect(within(section("Inbox")).getByRole("checkbox", { name: "Slides" })).toBeInTheDocument());
    await waitFor(() => expect(within(section("Inbox")).getByRole("checkbox", { name: "Slides" })).toHaveFocus());
  });

  it("remembers collapsed todos and drops ids of todos that are gone", async () => {
    localStorage.setItem(collapseKey("sidebar"), JSON.stringify(["draft", "gone"]));
    setupTodoApp(REPORT);
    await findTodoItem("Draft");
    expect(twistyOf(item(sidebar(), "Draft"))).toHaveAttribute("aria-expanded", "false");
    expect(hasTodoItem("Intro")).toBe(false);
    expect(JSON.parse(localStorage.getItem(collapseKey("sidebar")) ?? "[]")).toEqual(["draft"]);
  });

  it("shows the block line on a subtask that has a block of its own", async () => {
    const { calls } = setupTodoApp([
      makeTodo("prep", { text: "Prepare talk" }),
      makeTodo("part", { text: "Slides", parent_id: "prep", link: { item_id: "dw", date: "2026-10-13" } }),
    ]);
    const carried = await within(sidebar()).findByRole("region", { name: "Carried over" });
    const part = item(carried, "Slides");
    expect(part).toHaveTextContent("Missed in Deep work, Tue");
    expect(within(item(carried, "Prepare talk")).getAllByText(/Missed in/)).toHaveLength(1);
    await userEvent.click(within(part).getByRole("button", { name: "Move to inbox: Slides" }));
    expect(calls("unlinkTodo")).toEqual([["part"]]);
  });
});

describe("searching for a subtask", () => {
  const nested = todoHit("intro", {
    todo: REPORT[2] ?? makeTodo("intro"),
    path: ["Write report", "Draft"],
    text_match: { start: 0, end: 5 },
  });

  it("shows the path under the hit", async () => {
    setupTodoApp(REPORT, { search: async () => page([nested]) });
    await searchFor("intro");
    expect(screen.getByRole("option", { name: /Todo, in inbox, under Write report › Draft/ })).toBeInTheDocument();
  });

  it("expands the ancestors and focuses the row", async () => {
    localStorage.setItem(collapseKey("sidebar"), JSON.stringify(["report", "draft"]));
    setupTodoApp(REPORT, { search: async () => page([nested]) });
    await findTodoItem("Write report");
    expect(hasTodoItem("Intro")).toBe(false);
    await searchFor("intro");
    await userEvent.keyboard("{Enter}");
    expect(palette()).toBeNull();
    expect(screen.getByRole("checkbox", { name: "Intro" })).toHaveFocus();
    expect(twistyOf(item(sidebar(), "Write report"))).toHaveAttribute("aria-expanded", "true");
    expect(twistyOf(item(sidebar(), "Draft"))).toHaveAttribute("aria-expanded", "true");
  });

  it("opens the covering block of a subtask whose ancestor is linked", async () => {
    const hit = todoHit("intro", {
      todo: REPORT[2] ?? makeTodo("intro"),
      path: ["Write report", "Draft"],
      covered_by: { item_id: "essay", date: "2026-10-14", block_title: "Essay draft", block_start_min: 840, block_end_min: 960 },
    });
    setupTodoApp(REPORT, { search: async () => page([hit]) });
    await searchFor("intro");
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("complementary", { name: "Item details" });
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Title" })).toHaveValue("Essay draft"));
  });

  it("still opens an item hit", async () => {
    setupTodoApp(REPORT, { search: async () => page([itemHit("dw", { title: "Deep work" })]) });
    await searchFor("dee");
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("complementary", { name: "Item details" });
  });
});

describe("searching for a subtask in a block", () => {
  it("expands the panel's ancestors and focuses the nested row", async () => {
    localStorage.setItem(collapseKey("panel"), JSON.stringify(["talk", "slides"]));
    const talk = [
      makeTodo("talk", { text: "Prepare talk", link: { item_id: "fri", date: "2026-10-16" } }),
      makeTodo("slides", { text: "Slides", parent_id: "talk" }),
      makeTodo("charts", { text: "Charts", parent_id: "slides" }),
    ];
    const hit = todoHit("charts", {
      todo: talk[2] ?? makeTodo("charts"),
      path: ["Prepare talk", "Slides"],
      covered_by: { item_id: "fri", date: "2026-10-16", block_title: "Deep work", block_start_min: 540, block_end_min: 660 },
    });
    setupTodoApp(talk, { search: async () => page([hit]) });
    await searchFor("charts");
    await userEvent.keyboard("{Enter}");
    const aside = await screen.findByRole("complementary", { name: "Item details" });
    await waitFor(() => expect(within(aside).getByRole("checkbox", { name: "Charts" })).toHaveFocus());
    expect(twistyOf(item(aside, "Prepare talk"))).toHaveAttribute("aria-expanded", "true");
    expect(twistyOf(item(aside, "Slides"))).toHaveAttribute("aria-expanded", "true");
  });
});

describe("the block panel's trees", () => {
  /** A talk linked to Friday's block, with a part linked to another block and a nested part. */
  const TALK = [
    makeTodo("talk", { text: "Prepare talk", link: { item_id: "fri", date: "2026-10-16" }, estimate_min: 90 }),
    makeTodo("slides", { text: "Slides", parent_id: "talk", estimate_min: 45 }),
    makeTodo("charts", { text: "Charts", parent_id: "slides" }),
    makeTodo("notes", { text: "Speaker notes", parent_id: "talk", link: { item_id: "later", date: "2026-10-22" } }),
    ...REPORT,
  ];
  const openFriday = async () => {
    await userEvent.click(await screen.findByRole("button", { name: /^Deep work, Fri/ }));
    const aside = await screen.findByRole("complementary", { name: "Item details" });
    await findTodoItem("Prepare talk", within(aside));
    return aside;
  };

  it("shows the linked todo with its subtasks, without the parts that went to another block", async () => {
    setupTodoApp(TALK);
    const aside = await openFriday();
    const talk = item(aside, "Prepare talk");
    expect(within(talk).getByRole("checkbox", { name: "Slides" })).toBeInTheDocument();
    expect(todoLevel(item(aside, "Charts"))).toBe(3);
    expect(hasTodoItem("Speaker notes", within(aside))).toBe(false);
    // Remove belongs to the todo that is linked here, not to its parts.
    expect(within(aside).getAllByRole("button", { name: /^Remove / }).map((b) => b.textContent)).toEqual(["Remove"]);
    expect(within(aside).getByRole("button", { name: "Remove Prepare talk" })).toBeInTheDocument();
  });

  it("writes through the panel's queue: tick, edit, add a subtask and indent, and the sidebar follows", async () => {
    const { calls } = setupTodoApp(TALK);
    const aside = await openFriday();
    await userEvent.click(within(aside).getByRole("checkbox", { name: "Charts" }));
    expect(calls("setTodoDone")).toEqual([["charts", true]]);

    await userEvent.click(within(aside).getByRole("button", { name: "Edit Slides" }));
    await userEvent.type(await within(aside).findByRole("textbox", { name: "Text of Slides" }), " v2{Enter}");
    expect(calls("updateTask")).toEqual([
      ["slides", { text: "Slides v2", due: null, priority: null, estimate_min: 45 }],
    ]);

    await userEvent.click(within(aside).getByRole("button", { name: "Add subtask to Prepare talk" }));
    await userEvent.type(await within(aside).findByRole("textbox", { name: /^Text of the new subtask/ }), "Rehearse{Enter}");
    expect(calls("addTask")).toEqual([[{ text: "Rehearse", due: null, priority: null, estimate_min: null }, "talk", null]]);
    await findTodoItem("Rehearse", within(item(aside, "Prepare talk")));

    within(aside).getByRole("checkbox", { name: "Rehearse" }).focus();
    await userEvent.keyboard("{Alt>}{ArrowRight}{/Alt}");
    await waitFor(() => expect(calls("setTodoParent")).toEqual([["new-1", "slides"]]));
    // The row is drawn again under Slides and keeps the focus; it does not fall to a neighbour.
    await waitFor(() => expect(item(aside, "Slides v2")).toContainElement(within(aside).getByRole("checkbox", { name: "Rehearse" })));
    await waitFor(() => expect(within(aside).getByRole("checkbox", { name: "Rehearse" })).toHaveFocus());

    // The sidebar has the same todo, ticked (Charts is done there too).
    await waitFor(() => expect(within(sidebar()).getAllByRole("checkbox", { name: "Charts" })[0]).toBeChecked());
  });

  it("outdents a linked part whose parent is not drawn to the parent's own parent, and does not indent it into another tree", async () => {
    const { calls } = setupTodoApp([
      makeTodo("group", { text: "Conference" }),
      makeTodo("deck", { text: "Deck", parent_id: "group" }),
      makeTodo("charts", { text: "Charts", parent_id: "deck", link: { item_id: "fri", date: "2026-10-16" } }),
      makeTodo("lone", { text: "Lone task", link: { item_id: "fri", date: "2026-10-16" } }),
    ]);
    await userEvent.click(await screen.findByRole("button", { name: /^Deep work, Fri/ }));
    const aside = await screen.findByRole("complementary", { name: "Item details" });
    await findTodoItem("Charts", within(aside));
    // Lone task follows Charts but is in another tree: no indent.
    within(aside).getByRole("checkbox", { name: "Lone task" }).focus();
    await userEvent.keyboard("{Alt>}{ArrowRight}{/Alt}");
    expect(calls("setTodoParent")).toEqual([]);
    // Charts goes out to Conference, Deck's parent.
    within(aside).getByRole("checkbox", { name: "Charts" }).focus();
    await userEvent.keyboard("{Alt>}{ArrowLeft}{/Alt}");
    await waitFor(() => expect(calls("setTodoParent")).toEqual([["charts", "group"]]));
    await waitFor(() => expect(within(aside).getByRole("checkbox", { name: "Charts" })).toHaveFocus());
  });

  it("indents and outdents with the panel's buttons, by the panel's rules", async () => {
    const { calls } = setupTodoApp([
      makeTodo("group", { text: "Conference" }),
      makeTodo("deck", { text: "Deck", parent_id: "group" }),
      makeTodo("charts", { text: "Charts", parent_id: "deck", link: { item_id: "fri", date: "2026-10-16" } }),
      makeTodo("lone", { text: "Lone task", link: { item_id: "fri", date: "2026-10-16" } }),
    ]);
    await userEvent.click(await screen.findByRole("button", { name: /^Deep work, Fri/ }));
    const aside = await screen.findByRole("complementary", { name: "Item details" });
    await findTodoItem("Charts", within(aside));
    // Lone task follows Charts but is in another tree; Charts leads the list.
    expect(within(aside).queryByRole("button", { name: "Indent Lone task" })).toBeNull();
    expect(within(aside).queryByRole("button", { name: "Indent Charts" })).toBeNull();
    expect(within(aside).queryByRole("button", { name: "Outdent Lone task" })).toBeNull();
    await userEvent.click(within(aside).getByRole("button", { name: "Outdent Charts" }));
    await waitFor(() => expect(calls("setTodoParent")).toEqual([["charts", "group"]]));
  });

  it("indents a panel row under the sibling above it that has the same parent", async () => {
    const { calls } = setupTodoApp([
      makeTodo("deck", { text: "Deck" }),
      makeTodo("charts", { text: "Charts", parent_id: "deck", link: { item_id: "fri", date: "2026-10-16" } }),
      makeTodo("captions", { text: "Captions", parent_id: "deck", link: { item_id: "fri", date: "2026-10-16" } }),
    ]);
    await userEvent.click(await screen.findByRole("button", { name: /^Deep work, Fri/ }));
    const aside = await screen.findByRole("complementary", { name: "Item details" });
    await findTodoItem("Captions", within(aside));
    expect(within(aside).queryByRole("button", { name: "Indent Charts" })).toBeNull(); // first in the list
    await userEvent.click(within(aside).getByRole("button", { name: "Indent Captions" }));
    await waitFor(() => expect(calls("setTodoParent")).toEqual([["captions", "charts"]]));
  });

  it("keeps the panel's collapsed todos apart from the sidebar's", async () => {
    setupTodoApp(TALK);
    const aside = await openFriday();
    await userEvent.click(within(aside).getByRole("button", { name: "Collapse Prepare talk" }));
    expect(twistyOf(item(aside, "Prepare talk"))).toHaveAttribute("aria-expanded", "false");
    expect(JSON.parse(localStorage.getItem(collapseKey("panel")) ?? "[]")).toEqual(["talk"]);
    expect(localStorage.getItem(collapseKey("sidebar"))).toBeNull();
    expect(twistyOf(item(sidebar(), "Prepare talk"))).toHaveAttribute("aria-expanded", "true");
  });

  it("offers only todos that can be linked, with their path and estimate", async () => {
    const { calls } = setupTodoApp(TALK);
    const aside = await openFriday();
    const select = await within(aside).findByRole("combobox", { name: "Move from inbox" });
    expect(within(select).getAllByRole("option").map((o) => o.textContent)).toEqual([
      "Move from inbox…",
      "Write report › Draft › Intro · 1h",
      "Write report › Outline",
      "Book physio",
    ]);
    await userEvent.selectOptions(select, "Write report › Outline");
    expect(calls("linkTodo")).toEqual([["outline", "fri", "2026-10-16"]]);
  });
});
