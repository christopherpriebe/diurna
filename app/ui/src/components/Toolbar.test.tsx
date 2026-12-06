import { cleanup, fireEvent, render, screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";
import type { ViewMode } from "../lib/view";
import { Toolbar, type ToolbarProps } from "./Toolbar";

function renderBar(extra: Partial<ToolbarProps> = {}) {
  const handlers = {
    onModeChange: vi.fn(),
    onPrev: vi.fn(),
    onToday: vi.fn(),
    onNext: vi.fn(),
    onSearch: vi.fn(),
  };
  render(() => <Toolbar title="Oct 12 – 18, 2026" mode="week" {...handlers} {...extra} />);
  return handlers;
}

describe("<Toolbar/>", () => {
  it("shows the title", () => {
    renderBar({ title: "October 2026" });
    expect(screen.getByRole("heading", { name: "October 2026" })).toBeInTheDocument();
  });

  it.each(["day", "week", "month"] as ViewMode[])("names the step buttons after the %s mode", (mode) => {
    renderBar({ mode });
    expect(screen.getByRole("button", { name: `Previous ${mode}` })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: `Next ${mode}` })).toBeInTheDocument();
  });

  it("wires previous, Today, next and Search", () => {
    const h = renderBar();
    fireEvent.click(screen.getByRole("button", { name: "Previous week" }));
    fireEvent.click(screen.getByRole("button", { name: "Today" }));
    fireEvent.click(screen.getByRole("button", { name: "Next week" }));
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    expect(h.onPrev).toHaveBeenCalledOnce();
    expect(h.onToday).toHaveBeenCalledOnce();
    expect(h.onNext).toHaveBeenCalledOnce();
    expect(h.onSearch).toHaveBeenCalledOnce();
  });

  it("shows the shortcuts where they are used", () => {
    renderBar();
    const today = screen.getByRole("button", { name: "Today" });
    expect(within(today).getByText("T")).toHaveClass("kbd");
    expect(today).toHaveAttribute("aria-keyshortcuts", "t");
    expect(screen.getByRole("button", { name: "Previous week" })).toHaveAttribute("aria-keyshortcuts", "ArrowLeft");
    expect(screen.getByRole("button", { name: "Next week" })).toHaveAttribute("aria-keyshortcuts", "ArrowRight");
    for (const [name, key] of [["Day", "D"], ["Week", "W"], ["Month", "M"]] as const) {
      expect(within(screen.getByRole("radio", { name })).getByText(key)).toHaveClass("kbd");
    }
  });

  it("names the zoom keys as aria-keyshortcuts values: = and Plus (the + key cannot be written as +), and -", () => {
    renderBar({ onZoomIn: vi.fn(), onZoomOut: vi.fn() });
    expect(screen.getByRole("button", { name: "Zoom in" })).toHaveAttribute("aria-keyshortcuts", "= Plus");
    expect(screen.getByRole("button", { name: "Zoom out" })).toHaveAttribute("aria-keyshortcuts", "-");
  });

  it("has a view switch with the current mode checked", () => {
    renderBar({ mode: "month" });
    const group = screen.getByRole("radiogroup", { name: "View" });
    expect(within(group).getByRole("radio", { name: "Month" })).toBeChecked();
  });

  it("reports a picked mode", () => {
    const h = renderBar();
    fireEvent.click(screen.getByRole("radio", { name: "Day" }));
    expect(h.onModeChange).toHaveBeenCalledWith("day");
  });

  it("offers only Day and Month when narrow", () => {
    renderBar({ narrow: true, mode: "day" });
    expect(screen.getAllByRole("radio").map((r) => r.textContent)).toEqual(["DayD", "MonthM"]);
    expect(screen.getByRole("radio", { name: "Day" })).toBeChecked();
  });

  it("offers all three modes when wide", () => {
    renderBar();
    expect(screen.getAllByRole("radio")).toHaveLength(3);
  });

  describe("Todos button", () => {
    it("is only there in a narrow window that wires it", () => {
      renderBar({ narrow: false, onTodos: vi.fn() });
      expect(screen.queryByRole("button", { name: /^Todos/ })).toBeNull();
      cleanup();
      renderBar({ narrow: true });
      expect(screen.queryByRole("button", { name: /^Todos/ })).toBeNull();
    });

    it("shows the open count, reports its state and opens the drawer", () => {
      const onTodos = vi.fn();
      renderBar({ narrow: true, onTodos, openTodos: 3, todosOpen: true });
      const button = screen.getByRole("button", { name: "Todos (3)" });
      expect(button).toHaveAttribute("aria-expanded", "true");
      expect(button).toHaveAttribute("aria-controls", "sidebar");
      fireEvent.click(button);
      expect(onTodos).toHaveBeenCalledOnce();
    });

    it("drops the count when nothing is open", () => {
      renderBar({ narrow: true, onTodos: vi.fn(), openTodos: 0 });
      expect(screen.getByRole("button", { name: "Todos" })).toHaveAttribute("aria-expanded", "false");
    });
  });
});
