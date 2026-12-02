import { screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import { mockNarrow, restoreMatchMedia } from "./test/narrow";
import { setupTodoApp, sidebar } from "./test/todoApp";

describe("narrow window: the todo drawer", () => {
  afterEach(() => {
    restoreMatchMedia();
  });

  const todosButton = () => within(screen.getByRole("banner")).getByRole("button", { name: /^Todos/ });
  const drawerOpen = () => sidebar().classList.contains("open");

  it("has no Todos button in a wide window", () => {
    setupTodoApp();
    expect(within(screen.getByRole("banner")).queryByRole("button", { name: /^Todos/ })).toBeNull();
  });

  it("shows the open count on the Todos button and opens the drawer, which the close button closes", async () => {
    mockNarrow();
    setupTodoApp();
    await waitFor(() => expect(todosButton()).toHaveTextContent("Todos (6)"));
    expect(todosButton()).toHaveAttribute("aria-expanded", "false");
    expect(drawerOpen()).toBe(false);

    await userEvent.click(todosButton());
    expect(drawerOpen()).toBe(true);
    expect(todosButton()).toHaveAttribute("aria-expanded", "true");
    await waitFor(() => expect(within(sidebar()).getByRole("button", { name: "Close todos" })).toHaveFocus());

    await userEvent.click(within(sidebar()).getByRole("button", { name: "Close todos" }));
    expect(drawerOpen()).toBe(false);
    expect(todosButton()).toHaveAttribute("aria-expanded", "false");
  });

  it("writes plain Todos without open todos", async () => {
    mockNarrow();
    setupTodoApp([]);
    expect(todosButton()).toHaveTextContent(/^Todos$/);
  });

  it("closes with the close button, giving focus back to the Todos button", async () => {
    mockNarrow();
    setupTodoApp();
    await userEvent.click(todosButton());
    await userEvent.click(within(sidebar()).getByRole("button", { name: "Close todos" }));
    expect(drawerOpen()).toBe(false);
    expect(todosButton()).toHaveFocus();
  });

  it("closes when the scrim is clicked", async () => {
    mockNarrow();
    const { container } = setupTodoApp();
    await userEvent.click(todosButton());
    const scrim = container.querySelector(".scrim");
    expect(scrim).not.toBeNull();
    if (scrim) await userEvent.click(scrim);
    expect(drawerOpen()).toBe(false);
    expect(container.querySelector(".scrim")).toBeNull();
  });

  it("closes the drawer on a todo's block jump", async () => {
    mockNarrow();
    setupTodoApp();
    await userEvent.click(todosButton());
    await userEvent.click(await screen.findByRole("button", { name: "Open Essay draft, Wed 2pm" }));
    expect(drawerOpen()).toBe(false);
    expect(await screen.findByRole("complementary", { name: "Item details" })).toBeInTheDocument();
  });

  it("Escape leaves a field first, then closes the drawer, then the panel", async () => {
    mockNarrow();
    setupTodoApp();
    await userEvent.click(await screen.findByRole("button", { name: /^Essay draft/ }));
    await screen.findByRole("complementary", { name: "Item details" });
    await userEvent.click(todosButton());
    await waitFor(() => expect(within(sidebar()).getByRole("button", { name: "Close todos" })).toHaveFocus());
    const input = within(sidebar()).getByRole("textbox", { name: "Add a todo" });
    await userEvent.click(input);
    expect(input).toHaveFocus();

    await userEvent.keyboard("{Escape}");
    expect(input).not.toHaveFocus();
    expect(drawerOpen()).toBe(true);

    await userEvent.keyboard("{Escape}");
    expect(drawerOpen()).toBe(false);
    expect(screen.getByRole("complementary", { name: "Item details" })).toBeInTheDocument();

    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("complementary", { name: "Item details" })).toBeNull();
  });

  it("is modal while open: the calendar and the panel are inert and shortcuts do nothing", async () => {
    mockNarrow();
    const { container } = setupTodoApp();
    await userEvent.click(await screen.findByRole("button", { name: /^Essay draft/ }));
    await screen.findByRole("complementary", { name: "Item details" });
    // jsdom has no `inert` attribute reflection; Solid sets the property, which is what a browser reflects.
    const inert = (el: Element | null) => (el as (HTMLElement & { inert?: boolean }) | null)?.inert === true;
    const column = container.querySelector(".column");
    const aside = () => screen.getByRole("complementary", { name: "Item details" });
    expect(inert(column)).toBe(false);

    await userEvent.click(todosButton());
    expect(inert(column)).toBe(true);
    expect(inert(aside())).toBe(true);
    expect(inert(sidebar())).toBe(false);

    const title = screen.getByRole("heading", { level: 1 }).textContent;
    await userEvent.keyboard("m"); // would switch to the month view
    await userEvent.keyboard("{ArrowRight}"); // would step the day
    expect(screen.getByRole("heading", { level: 1 }).textContent).toBe(title);
    expect(screen.queryByRole("table", { name: "Month" })).toBeNull();

    await userEvent.keyboard("{Escape}");
    expect(inert(column)).toBe(false);
    expect(inert(aside())).toBe(false);
    await userEvent.keyboard("{ArrowRight}");
    expect(screen.getByRole("heading", { level: 1 }).textContent).not.toBe(title);
  });

  it("forgets an open drawer when the window grows wide", async () => {
    const setNarrow = mockNarrow();
    setupTodoApp();
    await userEvent.click(todosButton());
    setNarrow(false);
    await waitFor(() => expect(drawerOpen()).toBe(false));
    setNarrow(true);
    await waitFor(() => expect(todosButton()).toBeInTheDocument());
    expect(drawerOpen()).toBe(false);
  });
});
