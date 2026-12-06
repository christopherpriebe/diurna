import { fireEvent, screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { type Api, ApiError } from "./lib/api";
import { deferred, tick } from "./test/async";
import { makeItem, makeOccurrence } from "./test/fixtures";
import { renderApp } from "./test/renderApp";
import { ITEMS, OCCURRENCES, TODOS, section, setupTodoApp, sidebar } from "./test/todoApp";
import { createTodoApi } from "./test/todoApi";
import { emptyGroups, makeNode, makeTodo } from "./test/todoFixtures";
import { todoItem } from "./test/todoRows";

describe("sidebar todo lists", () => {
  it("groups the todos: carried over, inbox, scheduled and the last done ones", async () => {
    setupTodoApp();
    const carried = await within(sidebar()).findByRole("region", { name: "Carried over" });
    expect(within(carried).getAllByRole("checkbox")).toHaveLength(1);
    expect(within(carried).getByRole("checkbox", { name: "Outline section 3" })).not.toBeChecked();
    expect(within(carried).getByText(/Missed in Deep work, Tue(?! 9am)/)).toBeInTheDocument();

    const inbox = section("Inbox");
    expect(within(inbox).getAllByRole("checkbox").map((c) => c.closest("label")?.textContent)).toEqual([
      "Reply to review comments",
      "Book physio",
    ]);

    const scheduled = section("Scheduled");
    // By day, then start: today's todo (not carried: its block is today) first.
    expect(within(scheduled).getAllByRole("checkbox").map((c) => c.closest("label")?.textContent)).toEqual([
      "Essay: intro pass",
      "Expense report",
      "Slides",
    ]);
    expect(within(scheduled).getByRole("button", { name: "Open Essay draft, Wed 2pm" })).toHaveTextContent(
      "Essay draft, Wed 2pm",
    );

    const done = section("Done (1)");
    expect(within(done).getByRole("checkbox", { name: "Old chore" })).toBeChecked();
    expect(within(done).getByRole("button", { name: "Clear done todos" })).toHaveTextContent("Clear");
  });

  it("orders Scheduled by day, then block start, whatever order the todos were created in", async () => {
    const standup = makeItem("stand", { type_id: "core/block", title: "Standup", date: "2026-10-14", start_min: 780, dur_min: 120 });
    const fake = createTodoApi({
      // B (Wed 2pm) is created before A (Wed 1pm, still running at the test clock's 2:20pm).
      todos: [
        makeTodo("b", { text: "B", link: { item_id: "essay", date: "2026-10-14" } }),
        makeTodo("a", { text: "A", link: { item_id: "stand", date: "2026-10-14" } }),
      ],
      items: [...ITEMS, standup],
      occurrences: [...OCCURRENCES, makeOccurrence("stand", "2026-10-14", [780, 900], { title: "Standup", type_id: "core/block" })],
    });
    renderApp({ api: fake.api });
    await within(sidebar()).findByRole("region", { name: "Scheduled" });
    expect(within(section("Scheduled")).getAllByRole("checkbox").map((c) => c.closest("label")?.textContent)).toEqual(["A", "B"]);
  });

  it("puts a todo whose block was yesterday under Carried over and today's under Scheduled", async () => {
    setupTodoApp([
      makeTodo("y", { text: "Yesterday", link: { item_id: "dw", date: "2026-10-13" } }),
      makeTodo("t", { text: "Today", link: { item_id: "essay", date: "2026-10-14" } }),
    ]);
    const carried = await within(sidebar()).findByRole("region", { name: "Carried over" });
    expect(within(carried).queryByRole("checkbox", { name: "Today" })).toBeNull();
    expect(within(carried).getByRole("checkbox", { name: "Yesterday" })).toBeInTheDocument();
    expect(within(section("Scheduled")).getByRole("checkbox", { name: "Today" })).toBeInTheDocument();
  });

  it("puts a todo whose block ended earlier today under Carried over, saying it was missed today", async () => {
    // The test clock reads 2:20pm: the 9am to 10am block is over, "Essay draft" (2pm to 4pm) is running.
    const morning = makeItem("morning", { type_id: "core/block", title: "Deep work", date: "2026-10-14", start_min: 540, dur_min: 60 });
    const fake = createTodoApi({
      todos: [
        makeTodo("m", { text: "Missed one", link: { item_id: "morning", date: "2026-10-14" } }),
        makeTodo("r", { text: "Running one", link: { item_id: "essay", date: "2026-10-14" } }),
      ],
      items: [...ITEMS, morning],
      occurrences: [...OCCURRENCES, makeOccurrence("morning", "2026-10-14", [540, 600], { title: "Deep work", type_id: "core/block" })],
    });
    renderApp({ api: fake.api });
    const carried = await within(sidebar()).findByRole("region", { name: "Carried over" });
    expect(within(carried).getByRole("checkbox", { name: "Missed one" })).toBeInTheDocument();
    expect(todoItem("Missed one")).toHaveTextContent("Missed in Deep work, today");
    expect(within(todoItem("Missed one")).getByRole("button", { name: "Move to inbox: Missed one" })).toBeInTheDocument();
    expect(within(section("Scheduled")).getByRole("checkbox", { name: "Running one" })).toBeInTheDocument();
    expect(todoItem("Running one")).not.toHaveTextContent("Missed");
  });

  it("explains an empty inbox and hides the other empty sections", async () => {
    setupTodoApp([]);
    expect(
      await within(sidebar()).findByText("Nothing unscheduled. Open a task block to assign todos to it."),
    ).toBeInTheDocument();
    for (const name of ["Carried over", "Scheduled", /^Done/]) {
      expect(within(sidebar()).queryByRole("heading", { name })).toBeNull();
    }
  });

  it("writes the done count of the backend and lists the recent ones in its order", async () => {
    const recent = ["Done 2", "Done 3", "Done 4", "Done 5", "Done 6"].map((text, i) =>
      makeTodo(`d${i}`, { text, done: true }),
    );
    setupTodoApp([], {
      todoGroups: async () => emptyGroups({ done_count: 7, done_recent_trees: recent.map((t) => makeNode(t)) }),
    });
    const list = await within(sidebar()).findByRole("region", { name: "Done (7)" });
    expect(within(list).getAllByRole("checkbox").map((c) => c.closest("label")?.textContent)).toEqual([
      "Done 2",
      "Done 3",
      "Done 4",
      "Done 5",
      "Done 6",
    ]);
  });

  it("names a block of another week with its date, and a carried-over one without its time", async () => {
    setupTodoApp([
      makeTodo("last", { text: "Last week", link: { item_id: "dw", date: "2026-10-06" } }),
      makeTodo("later", { text: "Next week", link: { item_id: "later", date: "2026-10-22" } }),
    ]);
    const carried = await within(sidebar()).findByRole("region", { name: "Carried over" });
    expect(within(carried).getByText(/Missed in Deep work, Tue Oct 6(?! 9am)/)).toBeInTheDocument();
    expect(
      within(section("Scheduled")).getByRole("button", { name: "Open Review, Thu Oct 22 9am" }),
    ).toHaveTextContent("Review, Thu Oct 22 9am");
  });
});

describe("sidebar todo actions", () => {
  it("adds a trimmed todo on Enter and clears the field", async () => {
    const { calls } = setupTodoApp();
    await screen.findByRole("checkbox", { name: "Book physio" });
    const input = within(sidebar()).getByRole("textbox", { name: "Add a todo" });
    await userEvent.type(input, "  Buy milk  {Enter}");
    expect(calls("addTaskLine")).toEqual([["Buy milk", null, null]]);
    expect(await within(section("Inbox")).findByRole("checkbox", { name: "Buy milk" })).toBeInTheDocument();
    expect(input).toHaveValue("");
  });

  it("shows a syntax hint under the field and ties it to the field", async () => {
    setupTodoApp();
    await screen.findByRole("checkbox", { name: "Book physio" });
    const input = within(sidebar()).getByRole("textbox", { name: "Add a todo" });
    const hint = within(sidebar()).getByText("due fri · !high · 45m");
    expect(input).toHaveAccessibleDescription("due fri · !high · 45m");
    expect(hint).toBeVisible();
  });

  it("adds a typed line whole, and the fields it names are read out of it", async () => {
    const { calls, todos } = setupTodoApp();
    await screen.findByRole("checkbox", { name: "Book physio" });
    const input = within(sidebar()).getByRole("textbox", { name: "Add a todo" });
    await userEvent.type(input, "Write report due fri !high 1h30{Enter}");
    expect(calls("addTaskLine")).toEqual([["Write report due fri !high 1h30", null, null]]);
    // The test double's today is Wednesday 14 October, so Friday is the 16th.
    expect(todos().at(-1)).toMatchObject({ text: "Write report", due: "2026-10-16", priority: "high", estimate_min: 90 });
    expect(await within(section("Inbox")).findByRole("checkbox", { name: "Write report" })).toBeInTheDocument();
  });

  it("ignores an empty or blank text", async () => {
    const { calls } = setupTodoApp();
    await screen.findByRole("checkbox", { name: "Book physio" });
    const input = within(sidebar()).getByRole("textbox", { name: "Add a todo" });
    await userEvent.type(input, "{Enter}");
    await userEvent.type(input, "   {Enter}");
    expect(calls("addTaskLine")).toEqual([]);
  });

  it("gives the text back when the todo could not be added", async () => {
    setupTodoApp(TODOS, {
      addTaskLine: async () => {
        throw new ApiError("invalid", "todo text is too long");
      },
    });
    await screen.findByRole("checkbox", { name: "Book physio" });
    const input = within(sidebar()).getByRole("textbox", { name: "Add a todo" });
    await userEvent.type(input, "Too much{Enter}");
    expect(await within(sidebar()).findByRole("alert")).toHaveTextContent("todo text is too long");
    expect(input).toHaveValue("Too much");
  });

  it("ticks a todo off and moves it to Done", async () => {
    const { calls } = setupTodoApp();
    await userEvent.click(await screen.findByRole("checkbox", { name: "Book physio" }));
    expect(calls("setTodoDone")).toEqual([["physio", true]]);
    const done = await within(sidebar()).findByRole("region", { name: "Done (2)" });
    expect(within(done).getByRole("checkbox", { name: "Book physio" })).toBeChecked();
    expect(within(section("Inbox")).queryByRole("checkbox", { name: "Book physio" })).toBeNull();
  });

  it("takes a done todo back", async () => {
    const { calls } = setupTodoApp();
    await userEvent.click(await screen.findByRole("checkbox", { name: "Old chore" }));
    expect(calls("setTodoDone")).toEqual([["old", false]]);
    expect(await within(section("Inbox")).findByRole("checkbox", { name: "Old chore" })).not.toBeChecked();
  });

  it("moves a carried-over todo to the inbox", async () => {
    const { calls } = setupTodoApp();
    await userEvent.click(await screen.findByRole("button", { name: "Move to inbox: Outline section 3" }));
    expect(calls("unlinkTodo")).toEqual([["outline"]]);
    expect(await within(section("Inbox")).findByRole("checkbox", { name: "Outline section 3" })).toBeInTheDocument();
    expect(within(sidebar()).queryByRole("heading", { name: "Carried over" })).toBeNull();
  });

  it("clears the done todos", async () => {
    const { calls } = setupTodoApp();
    await userEvent.click(await screen.findByRole("button", { name: "Clear done todos" }));
    expect(calls("clearDoneTodos")).toHaveLength(1);
    await waitFor(() => expect(within(sidebar()).queryByRole("heading", { name: /^Done/ })).toBeNull());
  });

  it("shows a refused change inline and puts the box back", async () => {
    setupTodoApp(TODOS, {
      setTodoDone: async () => {
        throw new ApiError("not_found", "no such todo");
      },
    });
    const checkbox = await screen.findByRole("checkbox", { name: "Book physio" });
    await userEvent.click(checkbox);
    expect(await within(sidebar()).findByRole("alert")).toHaveTextContent("no such todo");
    expect(checkbox).not.toBeChecked();
  });

  it("shows when the lists cannot be read", async () => {
    setupTodoApp(TODOS, {
      todoGroups: async () => {
        throw new ApiError("internal", "database is locked");
      },
    });
    expect(await within(sidebar()).findByRole("alert")).toHaveTextContent("database is locked");
  });

  it("keeps focus on the box after a change that leaves its row in place", async () => {
    setupTodoApp();
    const checkbox = await screen.findByRole("checkbox", { name: "Book physio" });
    await userEvent.type(within(sidebar()).getByRole("textbox", { name: "Add a todo" }), "More{Enter}");
    await within(section("Inbox")).findByRole("checkbox", { name: "More" });
    checkbox.focus();
    await userEvent.type(within(sidebar()).getByRole("textbox", { name: "Add a todo" }), "Again{Enter}");
    await within(section("Inbox")).findByRole("checkbox", { name: "Again" });
    expect(screen.getByRole("checkbox", { name: "Book physio" })).toBe(checkbox);
  });
});

describe("editing and deleting sidebar todos", () => {
  /** Click the todo's Edit button and return the text field of the editor it opens. */
  const startEdit = async (name: string) => {
    await userEvent.click(await screen.findByRole("button", { name: `Edit ${name}` }));
    return screen.findByRole("textbox", { name: `Text of ${name}` });
  };
  /** The fields `updateTask` gets for a todo that changed only its text. */
  const textOnly = (text: string) => ({ text, due: null, priority: null, estimate_min: null });

  it("edits through the Edit button: the field holds the text and Enter saves it trimmed, in one update", async () => {
    const { calls } = setupTodoApp();
    const input = await startEdit("Book physio");
    expect(input).toHaveValue("Book physio");
    await waitFor(() => expect(input).toHaveFocus());
    await userEvent.clear(input);
    await userEvent.type(input, "  Book dentist {Enter}");
    expect(calls("updateTask")).toEqual([["physio", textOnly("Book dentist")]]);
    expect(await within(section("Inbox")).findByRole("checkbox", { name: "Book dentist" })).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: /^Text of/ })).toBeNull();
    expect(screen.getByRole("button", { name: "Edit Book dentist" })).toHaveFocus();
  });

  it("saves when the editor is left", async () => {
    const { calls } = setupTodoApp();
    await userEvent.type(await startEdit("Book physio"), "!");
    await userEvent.click(document.body);
    await waitFor(() => expect(calls("updateTask")).toEqual([["physio", textOnly("Book physio!")]]));
    expect(await screen.findByRole("checkbox", { name: "Book physio!" })).toBeInTheDocument();
  });

  it("does not save when only moving between the editor's fields", async () => {
    const { calls } = setupTodoApp();
    await userEvent.type(await startEdit("Book physio"), "!");
    await userEvent.tab(); // to the due date, still inside the editor
    await tick();
    expect(calls("updateTask")).toEqual([]);
    expect(screen.getByRole("textbox", { name: "Text of Book physio" })).toBeInTheDocument();
  });

  it("saves only once when Enter is followed by the editor closing", async () => {
    const { calls } = setupTodoApp();
    const input = await startEdit("Book physio");
    await userEvent.type(input, "!");
    // jsdom fires no blur when the focused field is removed, so send the one a browser may,
    // in the same tick as Enter (before the saved text comes back).
    fireEvent.keyDown(input, { key: "Enter" });
    fireEvent.focusOut(input);
    await screen.findByRole("checkbox", { name: "Book physio!" });
    expect(calls("updateTask")).toHaveLength(1);
  });

  it("saves the due date, priority and estimate together with the text in one update", async () => {
    const { calls } = setupTodoApp();
    const input = await startEdit("Book physio");
    await userEvent.type(input, " now");
    fireEvent.input(screen.getByLabelText("Due"), { target: { value: "2026-10-20" } });
    await userEvent.click(screen.getByRole("radio", { name: "High" }));
    await userEvent.type(screen.getByLabelText("Estimate"), "1h 30m");
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(calls("updateTask")).toEqual([
      ["physio", { text: "Book physio now", due: "2026-10-20", priority: "high", estimate_min: 90 }],
    ]);
    expect(await screen.findByRole("checkbox", { name: "Book physio now" })).toBeInTheDocument();
    // The chips show what was saved.
    const row = todoItem("Book physio now");
    expect(within(row).getByText("Tue")).toBeInTheDocument();
    expect(within(row).getByText("1h 30m")).toBeInTheDocument();
    expect(within(row).getByText("!")).toBeInTheDocument();
  });

  it("cancels with Escape and keeps the old text", async () => {
    const { calls } = setupTodoApp();
    const input = await startEdit("Book physio");
    await userEvent.type(input, " later{Escape}");
    fireEvent.focusOut(input);
    expect(screen.queryByRole("textbox", { name: /^Text of/ })).toBeNull();
    expect(screen.getByRole("checkbox", { name: "Book physio" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Edit Book physio" })).toHaveFocus();
    await tick();
    expect(calls("updateTask")).toEqual([]);
  });

  it("marks Escape as handled so the global Escape handler skips it", async () => {
    setupTodoApp();
    const input = await startEdit("Book physio");
    expect(fireEvent.keyDown(input, { key: "Escape" })).toBe(false);
  });

  it("goes back to the old text for a blank one, without a call", async () => {
    const { calls } = setupTodoApp();
    const input = await startEdit("Book physio");
    await userEvent.clear(input);
    await userEvent.type(input, "   {Enter}");
    expect(await screen.findByRole("checkbox", { name: "Book physio" })).toBeInTheDocument();
    expect(calls("updateTask")).toEqual([]);
  });

  it("makes no call when the text is unchanged", async () => {
    const { calls } = setupTodoApp();
    await userEvent.type(await startEdit("Book physio"), "{Enter}");
    expect(screen.getByRole("checkbox", { name: "Book physio" })).toBeInTheDocument();
    expect(calls("updateTask")).toEqual([]);
  });

  it("still ticks the box on a single click on the text, without editing", async () => {
    const { calls } = setupTodoApp();
    await userEvent.click(await screen.findByText("Book physio"));
    expect(calls("setTodoDone")).toEqual([["physio", true]]);
    expect(screen.queryByRole("textbox", { name: /^Text of/ })).toBeNull();
  });

  it("edits a carried-over, a scheduled and a done todo too", async () => {
    const { calls } = setupTodoApp();
    for (const name of ["Outline section 3", "Slides", "Old chore"]) {
      await userEvent.type(await startEdit(name), "+{Enter}");
      await screen.findByRole("checkbox", { name: `${name}+` });
    }
    expect(calls("updateTask")).toEqual([
      ["outline", textOnly("Outline section 3+")],
      ["slides", textOnly("Slides+")],
      ["old", textOnly("Old chore+")],
    ]);
  });

  it("shows a refused rename inline", async () => {
    setupTodoApp(TODOS, {
      updateTask: async () => {
        throw new ApiError("invalid", "todo text is too long");
      },
    });
    await userEvent.type(await startEdit("Book physio"), "!{Enter}");
    expect(await within(sidebar()).findByRole("alert")).toHaveTextContent("todo text is too long");
    expect(screen.getByRole("checkbox", { name: "Book physio" })).toBeInTheDocument();
  });

  it("keeps the Edit, Delete and + subtask buttons reachable by Tab", async () => {
    setupTodoApp();
    const box = await screen.findByRole("checkbox", { name: "Book physio" });
    box.focus();
    await userEvent.tab();
    expect(screen.getByRole("button", { name: "Edit Book physio" })).toHaveFocus();
    await userEvent.tab();
    expect(screen.getByRole("button", { name: "Delete Book physio" })).toHaveFocus();
    await userEvent.tab();
    expect(screen.getByRole("button", { name: "Add subtask to Book physio" })).toHaveFocus();
  });

  it("deletes a todo from each section and the row goes away", async () => {
    const { calls, todos } = setupTodoApp();
    await screen.findByRole("checkbox", { name: "Book physio" });
    for (const name of ["Outline section 3", "Book physio", "Slides", "Old chore"]) {
      await userEvent.click(screen.getByRole("button", { name: `Delete ${name}` }));
      await waitFor(() => expect(screen.queryByRole("checkbox", { name })).toBeNull());
    }
    expect(calls("deleteTodo")).toEqual([["outline"], ["physio"], ["slides"], ["old"]]);
    expect(todos().map((t) => t.id)).toEqual(["reply", "intro", "expense"]);
    expect(within(sidebar()).queryByRole("heading", { name: /^Done/ })).toBeNull();
  });

  it("moves focus to the next row when a todo is deleted", async () => {
    setupTodoApp();
    await screen.findByRole("checkbox", { name: "Reply to review comments" });
    await userEvent.click(screen.getByRole("button", { name: "Delete Reply to review comments" }));
    await waitFor(() => expect(screen.queryByRole("checkbox", { name: "Reply to review comments" })).toBeNull());
    expect(screen.getByRole("checkbox", { name: "Book physio" })).toHaveFocus();
  });

  it("shows a refused delete inline and keeps the row", async () => {
    setupTodoApp(TODOS, {
      deleteTodo: async () => {
        throw new ApiError("not_found", "no such todo");
      },
    });
    await screen.findByRole("checkbox", { name: "Book physio" });
    await userEvent.click(screen.getByRole("button", { name: "Delete Book physio" }));
    expect(await within(sidebar()).findByRole("alert")).toHaveTextContent("no such todo");
    expect(screen.getByRole("checkbox", { name: "Book physio" })).toBeInTheDocument();
  });
});

describe("focus when a row goes away", () => {
  it("moves to the next row's checkbox when a todo is ticked off", async () => {
    setupTodoApp();
    const first = await screen.findByRole("checkbox", { name: "Reply to review comments" });
    await userEvent.click(first);
    await within(sidebar()).findByRole("region", { name: "Done (2)" });
    expect(screen.getByRole("checkbox", { name: "Book physio" })).toHaveFocus();
  });

  it("moves to the previous row's when the last one goes", async () => {
    setupTodoApp();
    await userEvent.click(await screen.findByRole("checkbox", { name: "Book physio" }));
    await within(sidebar()).findByRole("region", { name: "Done (2)" });
    expect(screen.getByRole("checkbox", { name: "Reply to review comments" })).toHaveFocus();
  });

  it("moves to the section heading when it was the only row", async () => {
    setupTodoApp([makeTodo("only", { text: "Only one" })]);
    await userEvent.click(await screen.findByRole("checkbox", { name: "Only one" }));
    await within(sidebar()).findByRole("region", { name: "Done (1)" });
    expect(screen.getByRole("heading", { name: "Inbox" })).toHaveFocus();
  });

  it("does the same for Remove in the panel", async () => {
    setupTodoApp();
    await userEvent.click(await screen.findByRole("button", { name: /^Essay draft, Wed/ }));
    const aside = await screen.findByRole("complementary", { name: "Item details" });
    await within(aside).findByRole("checkbox", { name: "Essay: intro pass" });
    await userEvent.click(within(aside).getByRole("button", { name: "Remove Essay: intro pass" }));
    await waitFor(() => expect(within(aside).queryByRole("checkbox", { name: "Essay: intro pass" })).toBeNull());
    expect(within(aside).getByRole("heading", { name: "Todos for this block" })).toHaveFocus();
  });
});

describe("rows of carried-over and scheduled todos keep their elements", () => {
  const scheduledNode = (id: string, title: string, date: string, start: number) =>
    makeNode(makeTodo(id, { text: id.toUpperCase(), link: { item_id: `blk-${id}`, date } }), {
      covered_by: { item_id: `blk-${id}`, date, block_title: title, block_start_min: start, block_end_min: start + 60 },
    });
  const labels = (list: HTMLElement) =>
    within(list).getAllByRole("checkbox").map((c) => c.closest("label")?.textContent);

  it("shows the backend's order, and ticking one moves focus to the next without rebuilding rows", async () => {
    // The backend sorts the trees; the sidebar shows them as they come.
    let lists = [
      scheduledNode("a", "Standup", "2026-10-14", 540),
      scheduledNode("b", "Essay draft", "2026-10-14", 840),
      scheduledNode("c", "Review", "2026-10-16", 540),
    ];
    const done = new Set<string>();
    setupTodoApp([], {
      // Fresh objects on every read, like the real backend's answers.
      todoGroups: async () =>
        structuredClone(
          emptyGroups({
            scheduled_trees: lists.filter((l) => !done.has(l.todo.id)),
            open_count: lists.length - done.size,
            done_count: done.size,
          }),
        ),
      setTodoDone: async (id) => void done.add(id),
    });
    const scheduled = await within(sidebar()).findByRole("region", { name: "Scheduled" });
    expect(labels(scheduled)).toEqual(["A", "B", "C"]);
    const [a, b, c] = within(scheduled).getAllByRole("checkbox");

    if (!a) throw new Error("no first row");
    await userEvent.click(a);
    await waitFor(() => expect(labels(section("Scheduled"))).toEqual(["B", "C"]));
    const [nowB, nowC] = within(section("Scheduled")).getAllByRole("checkbox");
    expect(nowB).toBe(b);
    expect(nowC).toBe(c);
    expect(b).toHaveFocus();
    lists = [];
  });

  it("keeps the untouched carried-over rows and focuses the original element of the next one", async () => {
    const carried = ["c1", "c2", "c3"].map((id) => makeTodo(id, { text: id, link: { item_id: "dw", date: "2026-10-13" } }));
    setupTodoApp(carried);
    const list = await within(sidebar()).findByRole("region", { name: "Carried over" });
    const [e1, e2, e3] = within(list).getAllByRole("checkbox");
    expect(e2).toBeDefined();

    await userEvent.click(screen.getByRole("button", { name: "Move to inbox: c2" }));
    await waitFor(() => expect(labels(section("Carried over"))).toEqual(["c1", "c3"]));
    const [now1, now3] = within(section("Carried over")).getAllByRole("checkbox");
    expect(now1).toBe(e1);
    expect(now3).toBe(e3);
    expect(e3).toHaveFocus();
  });
});

describe("rows keep their buttons when the lists are read again in a new minute", () => {
  afterEach(() => vi.useRealTimers());

  it("keeps focus on the button of a linked todo", async () => {
    // Only the minute clock's timers are faked, so the test sets the time and lets the app's clock tick once.
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval"] });
    let current = new Date(2026, 9, 14, 14, 20, 0);
    const fake = createTodoApi({ todos: TODOS, items: ITEMS, occurrences: OCCURRENCES, overrides: { undo: async () => ({ id: 1, label: "Add todo" }) } });
    renderApp({ api: fake.api, clock: () => current });
    await vi.advanceTimersByTimeAsync(0);
    const button = screen.getByRole("button", { name: "Open Essay draft, Wed 2pm" });
    button.focus();

    current = new Date(2026, 9, 14, 14, 21, 0);
    await vi.advanceTimersByTimeAsync(60_000); // the app's clock reaches 14:21
    const reads = fake.calls("todoGroups").length;
    fireEvent.keyDown(button, { key: "z", ctrlKey: true }); // undo, which reads the lists again
    await vi.advanceTimersByTimeAsync(0);
    expect(fake.calls("todoGroups").length).toBeGreaterThan(reads);
    expect(screen.getByRole("button", { name: "Open Essay draft, Wed 2pm" })).toBe(button);
    expect(button).toHaveFocus();
  });
});

describe("focus when a section goes away", () => {
  it("moves to the next section's heading when the last carried-over todo is ticked", async () => {
    setupTodoApp();
    await userEvent.click(await screen.findByRole("checkbox", { name: "Outline section 3" }));
    await waitFor(() => expect(within(sidebar()).queryByRole("heading", { name: "Carried over" })).toBeNull());
    expect(within(sidebar()).getByRole("heading", { name: "Inbox" })).toHaveFocus();
  });

  it("does the same when it is moved to the inbox", async () => {
    setupTodoApp();
    await userEvent.click(await screen.findByRole("button", { name: "Move to inbox: Outline section 3" }));
    await waitFor(() => expect(within(sidebar()).queryByRole("heading", { name: "Carried over" })).toBeNull());
    expect(within(sidebar()).getByRole("heading", { name: "Inbox" })).toHaveFocus();
  });

  it("falls back to the inbox heading when the last done todo is taken back", async () => {
    setupTodoApp();
    await userEvent.click(await screen.findByRole("checkbox", { name: "Old chore" }));
    await waitFor(() => expect(within(sidebar()).queryByRole("heading", { name: /^Done/ })).toBeNull());
    expect(within(sidebar()).getByRole("heading", { name: "Inbox" })).toHaveFocus();
  });
});

describe("opening a scheduled todo's block", () => {
  it("opens the occurrence in the panel and moves the view to its week", async () => {
    setupTodoApp();
    await userEvent.click(await screen.findByRole("button", { name: "Open Review, Thu Oct 22 9am" }));
    expect(await screen.findByRole("heading", { name: "Oct 19 – 25, 2026" })).toBeInTheDocument();
    const aside = await screen.findByRole("complementary", { name: "Item details" });
    await waitFor(() => expect(within(aside).getByRole("textbox", { name: "Title" })).toHaveValue("Review"));
    expect(within(aside).getByLabelText("Date")).toHaveValue("2026-10-22");
  });

  it("leaves the month view for the week", async () => {
    setupTodoApp();
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    await userEvent.click(await screen.findByRole("button", { name: "Open Essay draft, Wed 2pm" }));
    await screen.findByRole("complementary", { name: "Item details" });
    expect(screen.getByRole("radio", { name: "Week" })).toBeChecked();
  });
});

describe("refreshing with the calendar", () => {
  it("reads the lists again after a detail action that can unlink todos", async () => {
    const { calls } = setupTodoApp(TODOS, { deleteItem: async () => ({ undo_step: null }) });
    await screen.findByRole("checkbox", { name: "Book physio" });
    await userEvent.click(screen.getByRole("button", { name: /^Lunch/ }));
    await screen.findByRole("complementary", { name: "Item details" });
    const before = calls("todoGroups").length;
    await userEvent.click(await screen.findByRole("button", { name: "Delete" }));
    await waitFor(() => expect(calls("todoGroups").length).toBeGreaterThan(before));
  });

  it("reads them again after a quick-add", async () => {
    const fake = createTodoApi({
      todos: TODOS,
      items: ITEMS,
      occurrences: OCCURRENCES,
      overrides: {
        parseReadings: async () => [
          { type_id: "core/event", title: "Lunch", date: "2026-10-15", start_min: 720, dur_min: 60 },
        ],
        quickAdd: async () => ({ id: "lunch", warnings: [], undo_step: null }),
      },
    });
    renderApp({ api: fake.api });
    await screen.findByRole("checkbox", { name: "Book physio" });
    const before = fake.calls("todoGroups").length;
    await userEvent.type(screen.getByRole("combobox", { name: "Quick add" }), "lunch thu noon{Enter}");
    await waitFor(() => expect(fake.calls("todoGroups").length).toBeGreaterThan(before));
  });

  it("drops a slow answer that a newer reload has overtaken", async () => {
    const first = deferred<Awaited<ReturnType<Api["todoGroups"]>>>();
    let calls = 0;
    const fake = createTodoApi({ todos: TODOS, items: ITEMS, occurrences: OCCURRENCES });
    const real = fake.api.todoGroups.bind(fake.api);
    fake.api.todoGroups = () => (++calls === 1 ? first.promise : real());
    renderApp({ api: fake.api });
    await userEvent.type(await within(sidebar()).findByRole("textbox", { name: "Add a todo" }), "Fresh{Enter}");
    await within(section("Inbox")).findByRole("checkbox", { name: "Fresh" });
    first.resolve(emptyGroups());
    await tick();
    expect(within(section("Inbox")).getByRole("checkbox", { name: "Fresh" })).toBeInTheDocument();
  });
});
