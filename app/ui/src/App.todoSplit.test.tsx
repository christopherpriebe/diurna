import { screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { ApiError, type Todo } from "./lib/api";
import { renderApp } from "./test/renderApp";
import { ITEMS, OCCURRENCES, section } from "./test/todoApp";
import { createTodoApi, makeTodo } from "./test/todoApi";
import { findTodoItem, todoItem } from "./test/todoRows";

beforeEach(() => localStorage.clear());

/** A two hour leaf, one at the 90 minute default, a short one and a parent whose parts are short, all in the inbox; one more linked to the Essay block of today. */
const TODOS: Todo[] = [
  makeTodo("research", { text: "Research the topic", estimate_min: 120 }),
  makeTodo("email", { text: "Send the email", estimate_min: 30 }),
  makeTodo("review", { text: "Review the notes", estimate_min: 90 }),
  makeTodo("report", { text: "Write report", estimate_min: 300 }),
  makeTodo("draft", { text: "Draft", parent_id: "report", estimate_min: 45 }),
  makeTodo("intro", { text: "Intro pass", estimate_min: 150, link: { item_id: "essay", date: "2026-10-14" } }),
];

function setup(splitThreshold?: number | null) {
  const fake = createTodoApi({ todos: TODOS, items: ITEMS, occurrences: OCCURRENCES, splitThreshold });
  return { ...fake, ...renderApp({ api: fake.api }) };
}

const TOO_LONG = "Too long — split into subtasks";
const chipsOf = (row: HTMLElement) => row.querySelector<HTMLElement>(":scope > .todo-chips");

describe("the Too long chip in the sidebar", () => {
  it("shows on a leaf over the threshold, with Split…, and not on short leaves or parents", async () => {
    setup();
    const inbox = section("Inbox");
    const research = await findTodoItem("Research the topic");
    expect(chipsOf(research)).toHaveTextContent(TOO_LONG);
    expect(within(research).getByRole("button", { name: "Split Research the topic into subtasks" })).toHaveTextContent("Split…");
    // Exactly at the threshold is fine; so is a short leaf, and a parent whose estimate is a long guess.
    expect(chipsOf(todoItem("Review the notes"))).not.toHaveTextContent("Too long");
    expect(chipsOf(todoItem("Send the email"))).not.toHaveTextContent("Too long");
    expect(chipsOf(todoItem("Write report", within(inbox)))).not.toHaveTextContent("Too long");
    expect(within(todoItem("Write report", within(inbox))).queryByRole("button", { name: /^Split Write report/ })).toBeNull();
  });

  it("opens a new-child editor with Split…; saving creates the child and the chip goes", async () => {
    const { calls } = setup();
    const research = await findTodoItem("Research the topic");
    await userEvent.click(within(research).getByRole("button", { name: "Split Research the topic into subtasks" }));
    const text = await screen.findByRole("textbox", { name: "Text of the new subtask of Research the topic" });
    expect(text).toHaveFocus();
    await userEvent.type(text, "Read the sources{Enter}");
    expect(calls("addTask")).toEqual([
      [{ text: "Read the sources", due: null, priority: null, estimate_min: null }, "research", null],
    ]);
    const child = await findTodoItem("Read the sources", within(todoItem("Research the topic")));
    expect(child).toBeInTheDocument();
    // The todo is a parent now: no warning, and no Split….
    await waitFor(() => expect(todoItem("Research the topic")).not.toHaveTextContent("Too long"));
    expect(within(todoItem("Research the topic")).queryByRole("button", { name: /^Split / })).toBeNull();
  });

  it("creates nothing when the Split… editor is cancelled, the chip stays and Split… has focus again", async () => {
    const { calls } = setup();
    const research = await findTodoItem("Research the topic");
    await userEvent.click(within(research).getByRole("button", { name: "Split Research the topic into subtasks" }));
    await userEvent.keyboard("{Escape}");
    expect(calls("addTask")).toEqual([]);
    expect(chipsOf(todoItem("Research the topic"))).toHaveTextContent(TOO_LONG);
    await waitFor(() =>
      expect(within(todoItem("Research the topic")).getByRole("button", { name: "Split Research the topic into subtasks" })).toHaveFocus(),
    );
  });

  it("gives focus back to + subtask when that button opened the editor", async () => {
    setup();
    const research = await findTodoItem("Research the topic");
    await userEvent.click(within(research).getByRole("button", { name: "Add subtask to Research the topic" }));
    await userEvent.keyboard("{Escape}");
    await waitFor(() =>
      expect(within(todoItem("Research the topic")).getByRole("button", { name: "Add subtask to Research the topic" })).toHaveFocus(),
    );
  });

  it("goes when the estimate is lowered", async () => {
    setup();
    await userEvent.click(await screen.findByRole("button", { name: "Edit Research the topic" }));
    const estimate = screen.getByLabelText("Estimate");
    await userEvent.clear(estimate);
    await userEvent.type(estimate, "1h{Enter}");
    await waitFor(() => expect(todoItem("Research the topic")).not.toHaveTextContent("Too long"));
  });

  it("is hidden when the threshold is off", async () => {
    setup(null);
    await findTodoItem("Research the topic");
    expect(screen.queryByText(TOO_LONG)).toBeNull();
  });

  it("uses the stored threshold: 20 minutes flags the 30 minute leaf too", async () => {
    setup(20);
    await findTodoItem("Send the email");
    expect(chipsOf(todoItem("Send the email"))).toHaveTextContent(TOO_LONG);
    expect(chipsOf(todoItem("Research the topic"))).toHaveTextContent(TOO_LONG);
  });
});

describe("the Too long chip in the panel", () => {
  it("shows on a linked leaf and Split… adds the child under it", async () => {
    const { calls } = setup();
    await userEvent.click(await screen.findByRole("button", { name: /^Essay draft, Wed/ }));
    const aside = await screen.findByRole("complementary", { name: "Item details" });
    const row = await findTodoItem("Intro pass", within(aside));
    expect(chipsOf(row)).toHaveTextContent(TOO_LONG);
    await userEvent.click(within(row).getByRole("button", { name: "Split Intro pass into subtasks" }));
    await userEvent.type(await screen.findByRole("textbox", { name: /^Text of the new subtask/ }), "Pick the angle{Enter}");
    expect(calls("addTask")).toEqual([
      [{ text: "Pick the angle", due: null, priority: null, estimate_min: null }, "intro", null],
    ]);
    await waitFor(() => expect(todoItem("Intro pass", within(aside))).not.toHaveTextContent("Too long"));
  });
});

describe("Settings → General → Todos", () => {
  const openGeneral = async () => {
    await userEvent.click(await screen.findByRole("button", { name: "Settings" }));
    const nav = await screen.findByRole("navigation", { name: "Settings sections" });
    await userEvent.click(within(nav).getByRole("button", { name: "General" }));
    return screen.findByRole("region", { name: "Todos" });
  };

  it("shows the stored value and writes a new one through the api", async () => {
    const { calls } = setup(90);
    await findTodoItem("Research the topic");
    const todos = await openGeneral();
    const field = within(todos).getByRole("textbox", { name: "Split todos longer than" });
    await waitFor(() => expect(field).toHaveValue("1h 30m"));
    await userEvent.clear(field);
    await userEvent.type(field, "3h{Enter}");
    await waitFor(() => expect(calls("setTodoSplitThreshold")).toEqual([[180]]));
    await waitFor(() => expect(field).toHaveValue("3h"));
  });

  it("refuses an unreadable or out-of-range value without calling the api", async () => {
    const { calls } = setup(90);
    await findTodoItem("Research the topic");
    const todos = await openGeneral();
    const field = within(todos).getByRole("textbox", { name: "Split todos longer than" });
    for (const typed of ["soon", "5m", "9h"]) {
      await userEvent.clear(field);
      await userEvent.type(field, `${typed}{Enter}`);
      expect(await within(todos).findByRole("alert")).toBeInTheDocument();
    }
    expect(calls("setTodoSplitThreshold")).toEqual([]);
  });

  it("turns the chips off with the switch", async () => {
    const { calls } = setup(120);
    await findTodoItem("Research the topic");
    expect(screen.getByText(TOO_LONG, { selector: "span[aria-hidden]" })).toBeInTheDocument();
    const todos = await openGeneral();
    await userEvent.click(within(todos).getByRole("switch", { name: "Split long todos" }));
    await waitFor(() => expect(calls("setTodoSplitThreshold")).toEqual([[null]]));
    expect(within(todos).getByRole("textbox", { name: "Split todos longer than" })).toBeDisabled();
    // Back on the calendar the chips are gone.
    await userEvent.click(screen.getByRole("button", { name: /Back to calendar/ }));
    await findTodoItem("Research the topic");
    expect(screen.queryByText(TOO_LONG)).toBeNull();
  });

  it("switches on again with the value it had before it was turned off", async () => {
    const { calls } = setup(120);
    await findTodoItem("Research the topic");
    const todos = await openGeneral();
    const toggle = within(todos).getByRole("switch", { name: "Split long todos" });
    await userEvent.click(toggle);
    await waitFor(() => expect(toggle).not.toBeChecked());
    await userEvent.click(toggle);
    await waitFor(() => expect(calls("setTodoSplitThreshold")).toEqual([[null], [120]]));
    await waitFor(() => expect(within(todos).getByRole("textbox", { name: "Split todos longer than" })).toHaveValue("2h"));
  });

  it("puts the stored value back at once, before the settings are read again, and says so when saving fails", async () => {
    // The first read (the start) answers; later ones never do, so only the revert itself can restore the field.
    let reads = 0;
    const fake = createTodoApi({
      todos: TODOS,
      items: ITEMS,
      occurrences: OCCURRENCES,
      overrides: {
        todoSettings: async () => (++reads === 1 ? { split_threshold_min: 90 } : new Promise<never>(() => {})),
        setTodoSplitThreshold: async () => {
          throw new ApiError("internal", "disk full");
        },
      },
    });
    renderApp({ api: fake.api });
    await findTodoItem("Research the topic");
    const todos = await openGeneral();
    const field = within(todos).getByRole("textbox", { name: "Split todos longer than" });
    await userEvent.clear(field);
    await userEvent.type(field, "2h{Enter}");
    expect(await within(todos).findByRole("alert")).toHaveTextContent("disk full");
    await waitFor(() => expect(field).toHaveValue("1h 30m"));
  });
});
