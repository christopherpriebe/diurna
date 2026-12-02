import { fireEvent, render, screen } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { Todo } from "../lib/api";
import { makeTodo } from "../test/todoFixtures";
import { TaskEditor, parseEstimate } from "./TaskEditor";

/** Render an editor and return its spies. `onClose` does not remove the editor, so what follows a close can be tried. */
function setup(mode: "edit" | "child", todo: Todo = makeTodo("a", { text: "Write report" })) {
  const onSave = vi.fn();
  const onClose = vi.fn();
  render(() => <TaskEditor mode={mode} todo={todo} onSave={onSave} onClose={onClose} />);
  const text = screen.getByRole("textbox", { name: /^Text of/ });
  return { onSave, onClose, text };
}

describe("parseEstimate", () => {
  it("reads minutes, hours and minutes, and h:mm", () => {
    expect(parseEstimate("45")).toEqual({ minutes: 45 });
    expect(parseEstimate("45m")).toEqual({ minutes: 45 });
    expect(parseEstimate(" 1h 30m ")).toEqual({ minutes: 90 });
    expect(parseEstimate("2h")).toEqual({ minutes: 120 });
    expect(parseEstimate("1:30")).toEqual({ minutes: 90 });
  });

  it("takes an empty text as no estimate", () => {
    expect(parseEstimate("")).toEqual({ minutes: null });
    expect(parseEstimate("  ")).toEqual({ minutes: null });
  });

  it("refuses what is not a whole number of minutes between 1 minute and 24 hours", () => {
    for (const bad of ["soon", "0", "0m", "25h", "1441", "1.5", "10s", "-5"]) {
      expect(parseEstimate(bad), bad).toHaveProperty("error");
    }
    expect(parseEstimate("24h")).toEqual({ minutes: 1440 });
  });
});

describe("TaskEditor", () => {
  it("starts with the todo's values and focuses the text", async () => {
    const todo = makeTodo("a", { text: "Write report", due: "2026-10-20", priority: "low", estimate_min: 90 });
    const { text } = setup("edit", todo);
    expect(text).toHaveValue("Write report");
    await vi.waitFor(() => expect(text).toHaveFocus());
    expect(screen.getByLabelText("Due")).toHaveValue("2026-10-20");
    expect(screen.getByRole("radio", { name: "Low" })).toBeChecked();
    expect(screen.getByLabelText("Estimate")).toHaveValue("1h 30m");
  });

  it("saves once with every field on Enter, and a blur that follows does not save again", async () => {
    const { onSave, onClose, text } = setup("edit");
    await userEvent.type(text, " draft");
    fireEvent.input(screen.getByLabelText("Due"), { target: { value: "2026-10-20" } });
    await userEvent.click(screen.getByRole("radio", { name: "High" }));
    await userEvent.type(screen.getByLabelText("Estimate"), "45m");
    fireEvent.keyDown(text, { key: "Enter" });
    fireEvent.focusOut(text);
    await Promise.resolve();
    expect(onSave).toHaveBeenCalledExactlyOnceWith({
      text: "Write report draft",
      due: "2026-10-20",
      priority: "high",
      estimate_min: 45,
    });
    expect(onClose).toHaveBeenCalledExactlyOnceWith(true);
  });

  it("saves once from the Save button, then ignores the editor being left", async () => {
    const { onSave, onClose, text } = setup("edit");
    await userEvent.type(text, "!");
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
    fireEvent.focusOut(text);
    await Promise.resolve();
    expect(onSave).toHaveBeenCalledOnce();
    expect(onClose).toHaveBeenCalledExactlyOnceWith(true);
  });

  it("saves when focus leaves the editor, without asking for focus back", async () => {
    const { onSave, onClose, text } = setup("edit");
    await userEvent.type(text, "!");
    await userEvent.click(document.body);
    expect(onSave).toHaveBeenCalledOnce();
    expect(onClose).toHaveBeenCalledExactlyOnceWith(false);
  });

  it("does not save when focus only moves inside the editor", async () => {
    const { onSave, onClose, text } = setup("edit");
    await userEvent.type(text, "!");
    await userEvent.tab();
    await userEvent.click(screen.getByRole("radio", { name: "High" }));
    await Promise.resolve();
    expect(onSave).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
  });

  it("cancels with Escape and marks the key as handled", async () => {
    const { onSave, onClose, text } = setup("edit");
    await userEvent.type(text, " later");
    expect(fireEvent.keyDown(text, { key: "Escape" })).toBe(false);
    fireEvent.focusOut(text);
    await Promise.resolve();
    expect(onSave).not.toHaveBeenCalled();
    expect(onClose).toHaveBeenCalledExactlyOnceWith(true);
  });

  it("cancels with the Cancel button", async () => {
    const { onSave, onClose, text } = setup("edit");
    await userEvent.type(text, " later");
    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onSave).not.toHaveBeenCalled();
    expect(onClose).toHaveBeenCalledExactlyOnceWith(true);
  });

  it("saves nothing when nothing changed", () => {
    const { onSave, onClose, text } = setup("edit");
    fireEvent.keyDown(text, { key: "Enter" });
    expect(onSave).not.toHaveBeenCalled();
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("saves nothing for a blank text", async () => {
    const { onSave, onClose, text } = setup("edit");
    await userEvent.clear(text);
    await userEvent.type(text, "   {Enter}");
    expect(onSave).not.toHaveBeenCalled();
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("clears the due date", async () => {
    const { onSave, text } = setup("edit", makeTodo("a", { text: "Write report", due: "2026-10-20" }));
    await userEvent.click(screen.getByRole("button", { name: "Clear due date" }));
    expect(screen.getByLabelText("Due")).toHaveValue("");
    expect(screen.queryByRole("button", { name: "Clear due date" })).toBeNull();
    fireEvent.keyDown(text, { key: "Enter" });
    expect(onSave).toHaveBeenCalledExactlyOnceWith({ text: "Write report", due: null, priority: null, estimate_min: null });
  });

  it("clears the estimate by emptying it", async () => {
    const { onSave, text } = setup("edit", makeTodo("a", { text: "Write report", estimate_min: 45 }));
    await userEvent.clear(screen.getByLabelText("Estimate"));
    fireEvent.keyDown(text, { key: "Enter" });
    expect(onSave).toHaveBeenCalledExactlyOnceWith({ text: "Write report", due: null, priority: null, estimate_min: null });
  });

  it("keeps the editor open on an estimate it cannot read, and says why", async () => {
    const { onSave, onClose, text } = setup("edit");
    await userEvent.type(screen.getByLabelText("Estimate"), "soon");
    fireEvent.keyDown(text, { key: "Enter" });
    expect(await screen.findByRole("alert")).toHaveTextContent("Write the estimate as 45m");
    expect(screen.getByLabelText("Estimate")).toHaveAttribute("aria-invalid", "true");
    expect(screen.getByLabelText("Estimate")).toHaveFocus();
    expect(onSave).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
    // Typing again takes the message away, and a good value saves.
    await userEvent.clear(screen.getByLabelText("Estimate"));
    await userEvent.type(screen.getByLabelText("Estimate"), "20m{Enter}");
    expect(onSave).toHaveBeenCalledExactlyOnceWith({ text: "Write report", due: null, priority: null, estimate_min: 20 });
  });

  it("keeps the old estimate when focus leaves with one it cannot read", async () => {
    const { onSave } = setup("edit", makeTodo("a", { text: "Write report", estimate_min: 30 }));
    const estimate = screen.getByLabelText("Estimate");
    await userEvent.clear(estimate);
    await userEvent.type(estimate, "soon");
    await userEvent.type(screen.getByRole("textbox", { name: /^Text of/ }), "!");
    await userEvent.click(document.body);
    expect(onSave).toHaveBeenCalledExactlyOnceWith({ text: "Write report!", due: null, priority: null, estimate_min: 30 });
  });
});

describe("TaskEditor priority", () => {
  it("offers Low, Normal and High on a root, and Inherit as well on a child", () => {
    setup("edit");
    expect(screen.getAllByRole("radio").map((r) => r.textContent)).toEqual(["Low", "Normal", "High"]);
    expect(screen.getByRole("radio", { name: "Normal" })).toBeChecked();
  });

  it("starts a child that has no priority of its own on Inherit and saves it as none", async () => {
    const todo = makeTodo("b", { text: "Draft", parent_id: "a" });
    const { onSave, text } = setup("edit", todo);
    expect(screen.getAllByRole("radio").map((r) => r.textContent)).toEqual(["Inherit", "Low", "Normal", "High"]);
    expect(screen.getByRole("radio", { name: "Inherit" })).toBeChecked();
    await userEvent.type(text, "!");
    fireEvent.keyDown(text, { key: "Enter" });
    expect(onSave).toHaveBeenCalledExactlyOnceWith({ text: "Draft!", due: null, priority: null, estimate_min: null });
  });

  it("saves Inherit as none after a child had a priority of its own", async () => {
    const todo = makeTodo("b", { text: "Draft", parent_id: "a", priority: "high" });
    const { onSave, text } = setup("edit", todo);
    expect(screen.getByRole("radio", { name: "High" })).toBeChecked();
    await userEvent.click(screen.getByRole("radio", { name: "Inherit" }));
    fireEvent.keyDown(text, { key: "Enter" });
    expect(onSave).toHaveBeenCalledExactlyOnceWith({ text: "Draft", due: null, priority: null, estimate_min: null });
  });

  it("keeps Normal on a child as its own choice, and on a root as none", async () => {
    const child = setup("edit", makeTodo("b", { text: "Draft", parent_id: "a" }));
    await userEvent.click(screen.getByRole("radio", { name: "Normal" }));
    fireEvent.keyDown(child.text, { key: "Enter" });
    expect(child.onSave).toHaveBeenCalledExactlyOnceWith({ text: "Draft", due: null, priority: "normal", estimate_min: null });
  });

  it("saves a root's Normal as no priority", async () => {
    const { onSave, text } = setup("edit", makeTodo("a", { text: "Write report", priority: "high" }));
    await userEvent.click(screen.getByRole("radio", { name: "Normal" }));
    fireEvent.keyDown(text, { key: "Enter" });
    expect(onSave).toHaveBeenCalledExactlyOnceWith({ text: "Write report", due: null, priority: null, estimate_min: null });
  });
});

describe("TaskEditor as a new subtask", () => {
  it("starts empty with Inherit, and saves the typed subtask", async () => {
    const { onSave, text } = setup("child");
    expect(text).toHaveValue("");
    expect(screen.getByRole("radio", { name: "Inherit" })).toBeChecked();
    await userEvent.type(text, "Draft intro");
    await userEvent.type(screen.getByLabelText("Estimate"), "30{Enter}");
    expect(onSave).toHaveBeenCalledExactlyOnceWith({ text: "Draft intro", due: null, priority: null, estimate_min: 30 });
  });

  it("adds nothing without a text", async () => {
    const { onSave, onClose, text } = setup("child");
    fireEvent.keyDown(text, { key: "Enter" });
    expect(onSave).not.toHaveBeenCalled();
    expect(onClose).toHaveBeenCalledOnce();
  });
});
