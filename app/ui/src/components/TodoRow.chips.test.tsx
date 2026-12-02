import { render, screen, within } from "@solidjs/testing-library";
import { beforeEach, describe, expect, it } from "vitest";
import { renderTree } from "../test/renderTree";
import { makeNode, makeTodo } from "../test/todoFixtures";
import { todoItem } from "../test/todoRows";
import { TodoRow } from "./TodoRow";

beforeEach(() => localStorage.clear());

/** Today in these tests is Wednesday 14 October 2026. */
const row = (name: string) => todoItem(name);
/** The chips line of a row itself (not its children's). */
const chips = (name: string) => row(name).querySelector<HTMLElement>(":scope > .todo-chips");
/** One kind of chip of a row's own line, or `null`. */
const chip = (name: string, kind: "due" | "priority") => chips(name)?.querySelector(`.todo-chip-${kind}`) ?? null;

describe("due date todo-chip", () => {
  it("is the weekday within the coming week and the date after that", () => {
    renderTree([
      makeTodo("a", { text: "Today", due: "2026-10-14" }),
      makeTodo("b", { text: "Thursday", due: "2026-10-15" }),
      makeTodo("c", { text: "Next Tuesday", due: "2026-10-20" }),
      makeTodo("d", { text: "Next Wednesday", due: "2026-10-21" }),
    ]);
    expect(chips("Today")).toHaveTextContent("Wed");
    expect(chips("Thursday")).toHaveTextContent("Thu");
    expect(chips("Next Tuesday")).toHaveTextContent("Tue");
    expect(chips("Next Wednesday")).toHaveTextContent("Oct 21");
    expect(within(chips("Thursday") as HTMLElement).getByTitle("Due Thu Oct 15")).toBeInTheDocument();
  });

  it("is in the danger tone when overdue, but not when done or due today", () => {
    renderTree([
      makeTodo("a", { text: "Late", due: "2026-10-12" }),
      makeTodo("b", { text: "Due today", due: "2026-10-14" }),
      makeTodo("c", { text: "Late but done", due: "2026-10-12", done: true }),
    ]);
    expect(within(chips("Late") as HTMLElement).getByText(/Oct 12/)).toHaveClass("todo-chip-danger");
    expect(within(chips("Due today") as HTMLElement).getByText(/Wed/)).not.toHaveClass("todo-chip-danger");
    expect(within(chips("Late but done") as HTMLElement).getByText(/Oct 12/)).not.toHaveClass("todo-chip-danger");
  });

  it("is left out on a child when it equals the parent's effective date, and muted where it differs", () => {
    renderTree([
      makeTodo("report", { text: "Write report", due: "2026-10-16" }),
      makeTodo("draft", { text: "Draft", parent_id: "report" }),
      makeTodo("intro", { text: "Intro", parent_id: "draft" }),
      makeTodo("earlier", { text: "Own earlier date", parent_id: "report", due: "2026-10-15" }),
      makeTodo("later", { text: "Own later date", parent_id: "report", due: "2026-10-20" }),
      makeTodo("sub", { text: "Under earlier", parent_id: "earlier" }),
    ]);
    const own = within(chips("Write report") as HTMLElement).getByText(/Fri/);
    expect(own).not.toHaveClass("todo-chip-inherited");
    // The same date as the parent's says nothing new, however deep.
    expect(chip("Draft", "due")).toBeNull();
    expect(chip("Intro", "due")).toBeNull();
    // The earliest date wins, so a later own date is the parent's too.
    expect(chip("Own later date", "due")).toBeNull();
    // A different date is shown; the child's own is not muted, and a grandchild's, equal to it, is left out.
    expect(within(chips("Own earlier date") as HTMLElement).getByText(/Thu/)).not.toHaveClass("todo-chip-inherited");
    expect(chip("Under earlier", "due")).toBeNull();
  });

  it("shows an inherited date muted on a row whose parent is not drawn", () => {
    renderTree(
      [
        makeTodo("report", { text: "Write report", due: "2026-10-16" }),
        makeTodo("draft", { text: "Draft", parent_id: "report" }),
      ],
      { only: ["draft"] },
    );
    const chip = within(chips("Draft") as HTMLElement).getByText(/Fri/);
    expect(chip).toHaveClass("todo-chip-inherited");
    expect(chip).toHaveAttribute("title", "Due Fri Oct 16");
  });

  it("is shown in the danger tone when an inherited date is overdue and its parent is not drawn", () => {
    renderTree(
      [
        makeTodo("report", { text: "Write report", due: "2026-10-10" }),
        makeTodo("draft", { text: "Draft", parent_id: "report" }),
      ],
      { only: ["draft"] },
    );
    expect(within(chips("Draft") as HTMLElement).getByText(/Oct 10/)).toHaveClass("todo-chip-danger", "todo-chip-inherited");
  });
});

describe("priority todo-chip", () => {
  it("is ! for high and a muted low, and nothing for normal", () => {
    renderTree([
      makeTodo("a", { text: "Urgent", priority: "high" }),
      makeTodo("b", { text: "Whenever", priority: "low" }),
      makeTodo("c", { text: "Usual", priority: "normal" }),
      makeTodo("d", { text: "Unset" }),
    ]);
    expect(within(chips("Urgent") as HTMLElement).getByText("!")).toBeInTheDocument();
    expect(within(chips("Urgent") as HTMLElement).getByText("High priority")).toBeInTheDocument();
    const low = within(chips("Whenever") as HTMLElement).getByText("low");
    expect(low.closest(".todo-chip")).toHaveClass("todo-chip-low");
    expect(chips("Usual")).toBeNull();
    expect(chips("Unset")).toBeNull();
  });

  it("is left out on a child when it equals the parent's effective priority", () => {
    renderTree([
      makeTodo("a", { text: "Write report", priority: "high" }),
      makeTodo("b", { text: "Draft", parent_id: "a" }),
      makeTodo("c", { text: "Review", parent_id: "a", priority: "high" }),
      makeTodo("d", { text: "Optional", parent_id: "a", priority: "normal" }),
      makeTodo("e", { text: "Later", parent_id: "a", priority: "low" }),
      makeTodo("f", { text: "Deep", parent_id: "b" }),
    ]);
    expect(within(chips("Write report") as HTMLElement).getByText("!").closest(".todo-chip")).not.toHaveClass("todo-chip-inherited");
    expect(chip("Draft", "priority")).toBeNull();
    expect(chip("Review", "priority")).toBeNull();
    expect(chip("Deep", "priority")).toBeNull();
    // Saying "normal" under a high parent is an own choice, and shows nothing.
    expect(chip("Optional", "priority")).toBeNull();
    // A different priority is shown.
    expect(within(chips("Later") as HTMLElement).getByText("low")).toBeInTheDocument();
  });

  it("is muted on a row whose parent is not drawn", () => {
    renderTree(
      [makeTodo("a", { text: "Write report", priority: "high" }), makeTodo("b", { text: "Draft", parent_id: "a" })],
      { only: ["b"] },
    );
    const chip = within(chips("Draft") as HTMLElement).getByText("!").closest(".todo-chip");
    expect(chip).toHaveClass("todo-chip-inherited");
    expect(chip).toHaveAttribute("title", "High priority");
  });
});

describe("estimate chips", () => {
  it("writes a leaf's estimate as minutes or hours and minutes", () => {
    renderTree([
      makeTodo("a", { text: "Quick", estimate_min: 45 }),
      makeTodo("b", { text: "Long", estimate_min: 90 }),
      makeTodo("c", { text: "Hours", estimate_min: 120 }),
    ]);
    expect(chips("Quick")).toHaveTextContent("45m");
    expect(chips("Long")).toHaveTextContent("1h 30m");
    expect(chips("Hours")).toHaveTextContent("2h");
  });

  it("puts the guess against the parts on a todo with open parts", () => {
    renderTree([
      makeTodo("a", { text: "Write report", estimate_min: 180 }),
      makeTodo("b", { text: "Draft", parent_id: "a", estimate_min: 120 }),
      makeTodo("c", { text: "Review", parent_id: "a", estimate_min: 60 }),
    ]);
    expect(chips("Write report")).toHaveTextContent("Guess 3h → Parts 3h");
    expect(chips("Write report")).not.toHaveTextContent("Splitting found");
    expect(chips("Draft")).toHaveTextContent("2h");
  });

  it("notes when the parts come to 25% more than the guess", () => {
    renderTree([
      makeTodo("a", { text: "Write report", estimate_min: 180 }),
      makeTodo("b", { text: "Draft", parent_id: "a", estimate_min: 150 }),
      makeTodo("c", { text: "Review", parent_id: "a", estimate_min: 75 }),
    ]);
    expect(chips("Write report")).toHaveTextContent("Guess 3h → Parts 3h 45m");
    const note = within(chips("Write report") as HTMLElement).getByText("+25%").closest(".todo-chip");
    expect(note).toHaveClass("todo-chip-warn");
    expect(note).toHaveAttribute("title", "Splitting found 25% more work than your guess");
    expect(note).toHaveTextContent("Splitting found 25% more work than your guess");
  });

  it("does not note a total just under 25% more", () => {
    renderTree([
      makeTodo("a", { text: "Write report", estimate_min: 180 }),
      makeTodo("b", { text: "Draft", parent_id: "a", estimate_min: 224 }),
    ]);
    expect(chips("Write report")).not.toHaveTextContent("Splitting found");
  });

  it("says how many parts have no estimate", () => {
    renderTree([
      makeTodo("a", { text: "Write report", estimate_min: 180 }),
      makeTodo("b", { text: "Draft", parent_id: "a", estimate_min: 60 }),
      makeTodo("c", { text: "Review", parent_id: "a" }),
      makeTodo("d", { text: "Send", parent_id: "a" }),
      makeTodo("e", { text: "Single", estimate_min: 30 }),
      makeTodo("f", { text: "Parent", estimate_min: 30 }),
      makeTodo("g", { text: "Only part", parent_id: "f" }),
    ]);
    expect(chips("Write report")).toHaveTextContent("Guess 3h → Parts 1h");
    const note = within(chips("Write report") as HTMLElement).getByText("2 unestimated").closest(".todo-chip");
    expect(note).toHaveClass("todo-chip-warn");
    expect(note).toHaveAttribute("title", "2 parts have no estimate");
    expect(chips("Parent")).toHaveTextContent("Guess 30m");
    expect(within(chips("Parent") as HTMLElement).getByText("1 unestimated").closest(".todo-chip")).toHaveAttribute(
      "title",
      "1 part has no estimate",
    );
    expect(chips("Single")).not.toHaveTextContent("unestimated");
  });

  it("shows a done parent's own estimate when no part is open", () => {
    renderTree([
      makeTodo("a", { text: "Write report", estimate_min: 180, done: true }),
      makeTodo("b", { text: "Draft", parent_id: "a", estimate_min: 120, done: true }),
    ]);
    expect(chips("Write report")).toHaveTextContent("3h");
    expect(chips("Write report")).not.toHaveTextContent("Guess");
  });
});

describe("subtasks done todo-chip", () => {
  it("counts the direct children done and in all", () => {
    renderTree([
      makeTodo("a", { text: "Write report" }),
      makeTodo("b", { text: "Draft", parent_id: "a", done: true }),
      makeTodo("c", { text: "Review", parent_id: "a" }),
      makeTodo("d", { text: "Send", parent_id: "a" }),
      makeTodo("e", { text: "Notes", parent_id: "c" }),
    ]);
    expect(within(chips("Write report") as HTMLElement).getByText("1/3")).toBeInTheDocument();
    expect(within(chips("Write report") as HTMLElement).getByText("1 of 3 subtasks done")).toBeInTheDocument();
    expect(within(chips("Review") as HTMLElement).getByText("0/1")).toBeInTheDocument();
    expect(chips("Send")).toBeNull();
  });
});

describe("the chip line", () => {
  it("holds everything on one line in the order due, priority, estimate or guess and parts, subtasks done", () => {
    renderTree([
      makeTodo("a", { text: "Write report", due: "2026-10-16", priority: "high", estimate_min: 180 }),
      makeTodo("b", { text: "Draft", parent_id: "a", estimate_min: 150 }),
      makeTodo("c", { text: "Review", parent_id: "a" }),
      makeTodo("d", { text: "Send", parent_id: "a", estimate_min: 75 }),
    ]);
    const kinds = [...(chips("Write report")?.children ?? [])].map((c) => c.className.replace(/\s?todo-chip-(danger|inherited|low)/g, ""));
    expect(kinds).toEqual([
      "todo-chip todo-chip-due",
      "todo-chip todo-chip-priority",
      "todo-chip todo-chip-estimate",
      "todo-chip todo-chip-warn", // +25%
      "todo-chip todo-chip-warn", // 1 unestimated
      "todo-chip todo-chip-count",
    ]);
    expect(row("Write report").querySelectorAll(":scope > .todo-chips")).toHaveLength(1);
  });

  it("names the todo an inherited value comes from in the tooltip and hidden text only", () => {
    const report = makeTodo("report", { text: "Write report", due: "2026-10-16", priority: "high" });
    const draft = makeTodo("draft", { text: "Draft", parent_id: "report" });
    const node = makeNode(draft, { effective_due: "2026-10-16", effective_priority: "high" });
    render(() => <TodoRow node={node} today="2026-10-14" ancestors={[report]} onDone={() => undefined} />);
    const due = screen.getByTitle("Due Fri Oct 16 (from Write report)");
    expect(due).toHaveTextContent("Due Fri (from Write report)");
    expect(within(due).getByText("(from Write report)")).toHaveClass("visually-hidden");
    expect(screen.getByTitle("High priority (from Write report)")).toBeInTheDocument();
  });
});

describe("Too long chip", () => {
  const tooLongChip = (name: string) => chips(name)?.querySelector(".todo-chip-warn") ?? null;

  it("is on an open leaf whose estimate is over the threshold, and says to split it", () => {
    renderTree([makeTodo("a", { text: "Long", estimate_min: 91 }), makeTodo("b", { text: "At the limit", estimate_min: 90 })], {
      splitThreshold: 90,
    });
    expect(tooLongChip("Long")).toHaveTextContent("Too long — split into subtasks");
    expect(tooLongChip("Long")).toHaveAttribute("title", "Too long: split this todo into subtasks");
    expect(tooLongChip("At the limit")).toBeNull();
  });

  it("is never on a parent with open parts, a done todo or a todo without an estimate", () => {
    renderTree(
      [
        makeTodo("p", { text: "Parent", estimate_min: 600 }),
        makeTodo("c", { text: "Open part", parent_id: "p", estimate_min: 30 }),
        makeTodo("d", { text: "Done long", estimate_min: 600, done: true }),
        makeTodo("n", { text: "No estimate" }),
      ],
      { splitThreshold: 90 },
    );
    expect(tooLongChip("Parent")).toBeNull();
    expect(tooLongChip("Done long")).toBeNull();
    expect(chips("No estimate")).toBeNull();
  });

  it("is on a parent whose parts are all done again, as a leaf", () => {
    renderTree(
      [makeTodo("p", { text: "Parent", estimate_min: 200 }), makeTodo("c", { text: "Finished part", parent_id: "p", done: true, estimate_min: 20 })],
      { splitThreshold: 90 },
    );
    expect(tooLongChip("Parent")).toHaveTextContent("Too long");
  });

  it("is off when the threshold is off", () => {
    renderTree([makeTodo("a", { text: "Long", estimate_min: 600 })], { splitThreshold: null });
    expect(tooLongChip("Long")).toBeNull();
  });
});
