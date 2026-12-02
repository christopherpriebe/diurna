import { screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import type { Assignment } from "./lib/api";
import { tick } from "./test/async";
import { renderApp } from "./test/renderApp";
import { ITEMS, OCCURRENCES, TODOS, section } from "./test/todoApp";
import { createTodoApi } from "./test/todoApi";
import { emptyFillPlan, makeBlockLoad } from "./test/todoFixtures";

beforeEach(() => localStorage.clear());

const DEEP_LOAD = makeBlockLoad("dw", "2026-10-13", { title: "Deep work", linked_done: 2, linked_open: 2, open: false });
const FRI_LOAD = makeBlockLoad("fri", "2026-10-16", { title: "Deep work", start_min: 540, end_min: 660, linked_done: 2, linked_open: 3 });

const proposal = (todoId: string): Assignment => ({ todo_id: todoId, item_id: "fri", date: "2026-10-16", minutes: 30, late: false });

function setup(plan = emptyFillPlan({ assignments: [proposal("reply"), proposal("physio")], blocks: [FRI_LOAD] })) {
  const fake = createTodoApi({ todos: TODOS, items: ITEMS, occurrences: OCCURRENCES, plan, blockLoads: [DEEP_LOAD, FRI_LOAD] });
  return { ...fake, ...renderApp({ api: fake.api }) };
}

const fridayBox = () => screen.findByRole("button", { name: /^Deep work, Fri/ });

describe("block load on the grid", () => {
  it("adds done/total and the proposed rows to the second line, and says both in the box's name", async () => {
    setup();
    const box = await fridayBox();
    await waitFor(() => expect(within(box).getByTestId("block-tally")).toHaveTextContent("2/5 +2"));
    expect(box).toHaveAccessibleName("Deep work, Fri 9–11am, planned, 2 of 5 todos done, 2 proposed");
    // The time stays on the line.
    expect(box).toHaveTextContent("9–11am");
  });

  it("shows only the figures that exist", async () => {
    setup(emptyFillPlan());
    const box = await fridayBox();
    await waitFor(() => expect(within(box).getByTestId("block-tally")).toHaveTextContent(/^2\/5$/));
    expect(box).toHaveAccessibleName("Deep work, Fri 9–11am, planned, 2 of 5 todos done");
  });

  it("leaves a block without todos and a plain event alone", async () => {
    setup(emptyFillPlan());
    await fridayBox();
    const lunch = await screen.findByRole("button", { name: /^Lunch/ });
    expect(within(lunch).queryByTestId("block-tally")).toBeNull();
    // A block without a load (no todo linked, none proposed) says nothing.
    const draft = await screen.findByRole("button", { name: /^Essay draft/ });
    expect(within(draft).queryByTestId("block-tally")).toBeNull();
    expect(draft).not.toHaveAccessibleName(/todos/);
  });

  it("follows a todo action: completing a todo reads the loads again", async () => {
    const { setBlockLoads, calls } = setup(emptyFillPlan());
    const box = await fridayBox();
    await waitFor(() => expect(within(box).getByTestId("block-tally")).toHaveTextContent("2/5"));
    const before = calls("blockLoads").length;
    setBlockLoads([DEEP_LOAD, { ...FRI_LOAD, linked_done: 3, linked_open: 2 }]);
    await userEvent.click(within(section("Scheduled")).getByRole("checkbox", { name: "Expense report" }));
    await waitFor(() => expect(within(box).getByTestId("block-tally")).toHaveTextContent("3/5"));
    expect(calls("blockLoads").length).toBeGreaterThan(before);
  });
});

describe("todos in blocks in the week stats", () => {
  it("counts done and linked leaves across the week's blocks", async () => {
    setup(emptyFillPlan());
    const stats = await screen.findByRole("region", { name: "This week" });
    expect(await within(stats).findByText("4 / 9")).toBeInTheDocument();
    expect(within(stats).getAllByRole("term").map((t) => t.textContent)).toEqual(["Task blocks", "Todos in blocks"]);
    expect(within(stats).getByText(/4 of 9 todos in blocks done/)).toBeInTheDocument();
  });

  it("has no row when no todo is linked to a block", async () => {
    const fake = createTodoApi({ todos: [], items: ITEMS, occurrences: OCCURRENCES });
    renderApp({ api: fake.api });
    const stats = await screen.findByRole("region", { name: "This week" });
    // The row would appear once the read is in: wait for the read to finish before looking.
    await waitFor(() => expect(fake.calls("blockLoads").length).toBeGreaterThan(0));
    await tick();
    expect(within(stats).getByText("Task blocks")).toBeInTheDocument();
    expect(within(stats).queryByText("Todos in blocks")).toBeNull();
  });
});
