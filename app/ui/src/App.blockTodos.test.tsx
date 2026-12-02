import { screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { ApiError, type Todo } from "./lib/api";
import { deferred } from "./test/async";
import { renderApp } from "./test/renderApp";
import { ITEMS, OCCURRENCES, TODOS, section, setupTodoApp, sidebar } from "./test/todoApp";
import { createTodoApi, makeTodo } from "./test/todoApi";

describe("the panel's list keeps its rows", () => {
  const twoTodos = [
    makeTodo("a", { text: "First", link: { item_id: "essay", date: "2026-10-14" } }),
    makeTodo("b", { text: "Second", link: { item_id: "essay", date: "2026-10-14" } }),
  ];
  const openEssay = async () => {
    await userEvent.click(await screen.findByRole("button", { name: /^Essay draft, Wed/ }));
    const aside = await screen.findByRole("complementary", { name: "Item details" });
    await within(aside).findByRole("checkbox", { name: "Second" });
    return aside;
  };

  it("keeps the element and its focus when a todo is ticked", async () => {
    setupTodoApp(twoTodos);
    const aside = await openEssay();
    const first = within(aside).getByRole("checkbox", { name: "First" });
    await userEvent.click(first);
    await waitFor(() => expect(first).toBeChecked());
    expect(within(aside).getByRole("checkbox", { name: "First" })).toBe(first);
    expect(first).toHaveFocus();
  });

  it("moves focus to the next row when Remove takes a todo away", async () => {
    setupTodoApp(twoTodos);
    const aside = await openEssay();
    await userEvent.click(within(aside).getByRole("button", { name: "Remove First" }));
    await waitFor(() => expect(within(aside).queryByRole("checkbox", { name: "First" })).toBeNull());
    expect(within(aside).getByRole("checkbox", { name: "Second" })).toHaveFocus();
  });
});

describe("Todos for this block", () => {
  const openBlock = async (name: RegExp) => {
    await userEvent.click(await screen.findByRole("button", { name }));
    const aside = await screen.findByRole("complementary", { name: "Item details" });
    return within(aside).findByRole("heading", { name: "Todos for this block" }).then(() => aside);
  };
  /** Click the Edit button of a todo in the panel and return the text field it opens. */
  const startEdit = async (aside: HTMLElement, name: string) => {
    await userEvent.click(await within(aside).findByRole("button", { name: `Edit ${name}` }));
    return within(aside).getByRole("textbox", { name: `Text of ${name}` });
  };

  it("lists the todos linked to the block, done or not", async () => {
    setupTodoApp([...TODOS, makeTodo("fin", { text: "Finished here", done: true, link: { item_id: "dw", date: "2026-10-13" } })]);
    const aside = await openBlock(/^Deep work, Tue/);
    const list = within(aside).getByRole("region", { name: "Todos for this block" });
    await within(list).findByRole("checkbox", { name: "Outline section 3" });
    expect(within(list).getByRole("checkbox", { name: "Finished here" })).toBeChecked();
    expect(within(list).getAllByRole("checkbox")).toHaveLength(2);
    expect(within(list).getByRole("button", { name: "Remove Outline section 3" })).toHaveTextContent("Remove");
  });

  it("says so when there are none", async () => {
    setupTodoApp([]);
    const aside = await openBlock(/^Deep work, Fri/);
    expect(await within(aside).findByText("No todos yet.")).toBeInTheDocument();
  });

  it("is not there for an event", async () => {
    const { calls } = setupTodoApp();
    await userEvent.click(await screen.findByRole("button", { name: /^Lunch/ }));
    const aside = await screen.findByRole("complementary", { name: "Item details" });
    await waitFor(() => expect(within(aside).getByRole("textbox", { name: "Title" })).toHaveValue("Lunch"));
    expect(within(aside).queryByRole("heading", { name: "Todos for this block" })).toBeNull();
    expect(within(aside).queryByRole("textbox", { name: "Add a todo to this block" })).toBeNull();
    expect(calls("todosForOccurrence")).toEqual([]);
  });

  it("adds a trimmed todo linked to the block and shows it in both lists", async () => {
    const { calls } = setupTodoApp();
    const aside = await openBlock(/^Deep work, Fri/);
    await userEvent.type(within(aside).getByRole("textbox", { name: "Add a todo to this block" }), " Prep notes {Enter}");
    expect(calls("addTaskLine")).toEqual([["Prep notes", null, { item_id: "fri", date: "2026-10-16" }]]);
    expect(await within(aside).findByRole("checkbox", { name: "Prep notes" })).toBeInTheDocument();
    expect(await within(section("Scheduled")).findByRole("checkbox", { name: "Prep notes" })).toBeInTheDocument();
  });

  it("shows the syntax hint under the block's field and sends the whole line", async () => {
    const { calls, todos } = setupTodoApp();
    const aside = await openBlock(/^Deep work, Fri/);
    const field = within(aside).getByRole("textbox", { name: "Add a todo to this block" });
    expect(field).toHaveAccessibleDescription("due fri · !high · 45m");
    await userEvent.type(field, "Prep notes due mon !low 45m{Enter}");
    expect(calls("addTaskLine")).toEqual([["Prep notes due mon !low 45m", null, { item_id: "fri", date: "2026-10-16" }]]);
    expect(todos().at(-1)).toMatchObject({ text: "Prep notes", due: "2026-10-19", priority: "low", estimate_min: 45 });
    expect(await within(aside).findByRole("checkbox", { name: "Prep notes" })).toBeInTheDocument();
  });

  it("ignores a blank text", async () => {
    const { calls } = setupTodoApp();
    const aside = await openBlock(/^Deep work, Fri/);
    await userEvent.type(within(aside).getByRole("textbox", { name: "Add a todo to this block" }), "  {Enter}");
    expect(calls("addTaskLine")).toEqual([]);
  });

  it("ticks a linked todo off, in the panel and the sidebar", async () => {
    const { calls } = setupTodoApp();
    const aside = await openBlock(/^Deep work, Fri/);
    await userEvent.click(await within(aside).findByRole("checkbox", { name: "Expense report" }));
    expect(calls("setTodoDone")).toEqual([["expense", true]]);
    await waitFor(() => expect(within(aside).getByRole("checkbox", { name: "Expense report" })).toBeChecked());
    expect(await within(sidebar()).findByRole("region", { name: "Done (2)" })).toBeInTheDocument();
  });

  it("removes a todo from the block, back into the inbox", async () => {
    const { calls } = setupTodoApp();
    const aside = await openBlock(/^Deep work, Fri/);
    await userEvent.click(await within(aside).findByRole("button", { name: "Remove Expense report" }));
    expect(calls("unlinkTodo")).toEqual([["expense"]]);
    await waitFor(() => expect(within(aside).queryByRole("checkbox", { name: "Expense report" })).toBeNull());
    expect(await within(section("Inbox")).findByRole("checkbox", { name: "Expense report" })).toBeInTheDocument();
  });

  it("edits a linked todo in the panel and the sidebar follows", async () => {
    const { calls } = setupTodoApp();
    const aside = await openBlock(/^Deep work, Fri/);
    await userEvent.type(await startEdit(aside, "Expense report"), " Q3{Enter}");
    expect(calls("updateTask")).toEqual([
      ["expense", { text: "Expense report Q3", due: null, priority: null, estimate_min: null }],
    ]);
    expect(await within(aside).findByRole("checkbox", { name: "Expense report Q3" })).toBeInTheDocument();
    expect(await within(section("Scheduled")).findByRole("checkbox", { name: "Expense report Q3" })).toBeInTheDocument();
  });

  it("cancels and ignores blank or unchanged text in the panel", async () => {
    const { calls } = setupTodoApp();
    const aside = await openBlock(/^Deep work, Fri/);
    await userEvent.type(await startEdit(aside, "Expense report"), "x{Escape}");
    await userEvent.type(await startEdit(aside, "Expense report"), "{Enter}");
    const input = await startEdit(aside, "Expense report");
    await userEvent.clear(input);
    await userEvent.type(input, " {Enter}");
    expect(within(aside).getByRole("checkbox", { name: "Expense report" })).toBeInTheDocument();
    expect(calls("updateTask")).toEqual([]);
  });

  it("deletes a linked todo from the panel and the sidebar", async () => {
    const { calls, todos } = setupTodoApp();
    const aside = await openBlock(/^Deep work, Fri/);
    await userEvent.click(await within(aside).findByRole("button", { name: "Delete Expense report" }));
    expect(calls("deleteTodo")).toEqual([["expense"]]);
    await waitFor(() => expect(within(aside).queryByRole("checkbox", { name: "Expense report" })).toBeNull());
    expect(todos().map((t) => t.id)).not.toContain("expense");
    await waitFor(() => expect(within(section("Scheduled")).queryByRole("checkbox", { name: "Expense report" })).toBeNull());
    expect(await within(aside).findByText("No todos yet.")).toBeInTheDocument();
  });

  it("moves an inbox todo to the block with the select", async () => {
    const { calls } = setupTodoApp();
    const aside = await openBlock(/^Deep work, Fri/);
    const select = await within(aside).findByRole("combobox", { name: "Move from inbox" });
    expect(within(select).getAllByRole("option").map((o) => o.textContent)).toEqual([
      "Move from inbox…",
      "Reply to review comments",
      "Book physio",
      "Outline section 3", // carried over: its block has passed, so it can be placed again
    ]);
    await userEvent.selectOptions(select, "Book physio");
    expect(calls("linkTodo")).toEqual([["physio", "fri", "2026-10-16"]]);
    expect(await within(aside).findByRole("checkbox", { name: "Book physio" })).toBeInTheDocument();
    await waitFor(() => expect(select).toHaveValue(""));
    expect(within(select).queryByRole("option", { name: "Book physio" })).toBeNull();
  });

  it("offers no select when the inbox is empty", async () => {
    setupTodoApp([makeTodo("s", { text: "Expense report", link: { item_id: "fri", date: "2026-10-16" } })]);
    const aside = await openBlock(/^Deep work, Fri/);
    await within(aside).findByRole("checkbox", { name: "Expense report" });
    expect(within(aside).queryByRole("combobox", { name: "Move from inbox" })).toBeNull();
  });

  it("shows a refused write in the panel", async () => {
    setupTodoApp(TODOS, {
      addTaskLine: async () => {
        throw new ApiError("invalid", "refused");
      },
    });
    const aside = await openBlock(/^Deep work, Fri/);
    await userEvent.type(within(aside).getByRole("textbox", { name: "Add a todo to this block" }), "x{Enter}");
    expect(await within(aside).findByRole("alert")).toHaveTextContent("refused");
  });

  it("never shows another block's todos while the new block's are read", async () => {
    const slow = deferred<Todo[]>();
    const fake = createTodoApi({ todos: TODOS, items: ITEMS, occurrences: OCCURRENCES });
    const read = fake.api.todosForOccurrence.bind(fake.api);
    fake.api.todosForOccurrence = (id, date) => (id === "fri" ? slow.promise : read(id, date));
    renderApp({ api: fake.api });
    await userEvent.click(await screen.findByRole("button", { name: /^Deep work, Tue/ }));
    const aside = await screen.findByRole("complementary", { name: "Item details" });
    await within(aside).findByRole("checkbox", { name: "Outline section 3" });
    await userEvent.click(screen.getByRole("button", { name: /^Deep work, Fri/ }));
    await within(aside).findByRole("heading", { name: "Todos for this block" });
    await waitFor(() => expect(within(aside).getByRole("textbox", { name: "Title" })).toHaveValue("Deep work"));
    expect(within(aside).queryByRole("checkbox", { name: "Outline section 3" })).toBeNull();
    slow.resolve([makeTodo("expense", { text: "Expense report", link: { item_id: "fri", date: "2026-10-16" } })]);
    expect(await within(aside).findByRole("checkbox", { name: "Expense report" })).toBeInTheDocument();
  });
});
