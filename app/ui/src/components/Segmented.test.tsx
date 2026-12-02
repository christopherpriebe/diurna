import { fireEvent, render, screen } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { createSignal } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import { Segmented } from "./Segmented";

const OPTIONS = [
  { value: "day", label: "Day", hint: "D", shortcut: "d" },
  { value: "week", label: "Week", hint: "W" },
  { value: "month", label: "Month" },
] as const;

/** A controlled Segmented, like the toolbar uses it. */
function renderControlled(initial: "day" | "week" | "month", onChange = vi.fn()) {
  return render(() => {
    const [value, setValue] = createSignal<"day" | "week" | "month">(initial);
    return (
      <Segmented
        aria-label="View"
        options={OPTIONS}
        value={value()}
        onChange={(v) => {
          setValue(v);
          onChange(v);
        }}
      />
    );
  });
}

describe("<Segmented/>", () => {
  it("is a radio group of radios with the chosen one checked", () => {
    renderControlled("week");
    expect(screen.getByRole("radiogroup", { name: "View" })).toBeInTheDocument();
    expect(screen.getAllByRole("radio")).toHaveLength(3);
    expect(screen.getByRole("radio", { name: "Week" })).toBeChecked();
    expect(screen.getByRole("radio", { name: "Day" })).not.toBeChecked();
  });

  it("names a radio by its label, not by the key cap", () => {
    renderControlled("week");
    const day = screen.getByRole("radio", { name: "Day" });
    expect(day).toHaveTextContent("DayD");
    expect(day).toHaveAttribute("aria-keyshortcuts", "d");
    expect(screen.getByRole("radio", { name: "Month" }).querySelector(".kbd")).toBeNull();
  });

  it("keeps only the chosen radio in the tab order", () => {
    renderControlled("week");
    expect(screen.getByRole("radio", { name: "Week" })).toHaveAttribute("tabindex", "0");
    expect(screen.getByRole("radio", { name: "Day" })).toHaveAttribute("tabindex", "-1");
    expect(screen.getByRole("radio", { name: "Month" })).toHaveAttribute("tabindex", "-1");
  });

  it("chooses on click", async () => {
    const onChange = vi.fn();
    renderControlled("week", onChange);
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    expect(onChange).toHaveBeenCalledWith("month");
    expect(screen.getByRole("radio", { name: "Month" })).toBeChecked();
  });

  it("moves and chooses with the arrow keys, wrapping at the ends", async () => {
    const onChange = vi.fn();
    renderControlled("week", onChange);
    const week = screen.getByRole("radio", { name: "Week" });
    week.focus();
    await userEvent.keyboard("{ArrowRight}");
    expect(onChange).toHaveBeenLastCalledWith("month");
    expect(screen.getByRole("radio", { name: "Month" })).toHaveFocus();
    await userEvent.keyboard("{ArrowRight}");
    expect(onChange).toHaveBeenLastCalledWith("day");
    expect(screen.getByRole("radio", { name: "Day" })).toHaveFocus();
    await userEvent.keyboard("{ArrowLeft}");
    expect(onChange).toHaveBeenLastCalledWith("month");
    await userEvent.keyboard("{ArrowUp}");
    expect(onChange).toHaveBeenLastCalledWith("week");
    await userEvent.keyboard("{ArrowDown}");
    expect(onChange).toHaveBeenLastCalledWith("month");
  });

  it("jumps to the ends with Home and End", async () => {
    const onChange = vi.fn();
    renderControlled("week", onChange);
    screen.getByRole("radio", { name: "Week" }).focus();
    await userEvent.keyboard("{End}");
    expect(onChange).toHaveBeenLastCalledWith("month");
    await userEvent.keyboard("{Home}");
    expect(onChange).toHaveBeenLastCalledWith("day");
  });

  it("stops handled keys from bubbling and leaves other keys alone", () => {
    renderControlled("week");
    const seen = vi.fn();
    document.addEventListener("keydown", seen);
    const week = screen.getByRole("radio", { name: "Week" });
    fireEvent.keyDown(week, { key: "ArrowRight" });
    expect(seen).not.toHaveBeenCalled();
    fireEvent.keyDown(screen.getByRole("radio", { name: "Month" }), { key: "x" });
    fireEvent.keyDown(screen.getByRole("radio", { name: "Month" }), { key: "ArrowRight", metaKey: true });
    expect(seen).toHaveBeenCalledTimes(2);
    document.removeEventListener("keydown", seen);
  });

  it("leaves nothing checked for an unmatched value and puts the first option in the tab order", async () => {
    render(() => <Segmented aria-label="Type" options={OPTIONS} value={"" as "day"} onChange={() => {}} />);
    expect(screen.queryByRole("radio", { checked: true })).toBeNull();
    await userEvent.tab();
    expect(screen.getByRole("radio", { name: "Day" })).toHaveFocus();
  });

  it("disables every option", async () => {
    const onChange = vi.fn();
    render(() => <Segmented aria-label="Type" options={OPTIONS} value="day" onChange={onChange} disabled />);
    for (const radio of screen.getAllByRole("radio")) expect(radio).toBeDisabled();
    await userEvent.click(screen.getByRole("radio", { name: "Week" }));
    expect(onChange).not.toHaveBeenCalled();
  });

  it("calls onClear for Delete and Backspace, and advertises the keys", () => {
    const onClear = vi.fn();
    render(() => <Segmented aria-label="Type" options={OPTIONS} value="day" onChange={() => {}} onClear={onClear} />);
    expect(screen.getByRole("radiogroup")).toHaveAttribute("aria-keyshortcuts", "Delete Backspace");
    fireEvent.keyDown(screen.getByRole("radio", { name: "Day" }), { key: "Delete" });
    fireEvent.keyDown(screen.getByRole("radio", { name: "Day" }), { key: "Backspace" });
    expect(onClear).toHaveBeenCalledTimes(2);
  });

  it("does not wrap past the ends with wrap off", () => {
    const onChange = vi.fn();
    render(() => <Segmented aria-label="Type" options={OPTIONS} value="month" onChange={onChange} wrap={false} />);
    fireEvent.keyDown(screen.getByRole("radio", { name: "Month" }), { key: "ArrowRight" });
    expect(onChange).not.toHaveBeenCalled();
    fireEvent.keyDown(screen.getByRole("radio", { name: "Month" }), { key: "ArrowLeft" });
    expect(onChange).toHaveBeenCalledWith("week");
  });

  it("as a scale marks every step up to the chosen one as reached", () => {
    render(() => <Segmented aria-label="Effort" variant="scale" options={OPTIONS} value="week" onChange={() => {}} />);
    expect(screen.getByRole("radiogroup")).toHaveClass("segmented-scale");
    const reached = screen.getAllByRole("radio").map((r) => r.getAttribute("data-reached"));
    expect(reached).toEqual(["true", "true", null]);
  });
});
