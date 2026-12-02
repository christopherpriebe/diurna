import { render, screen, waitFor } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { createSignal } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import { AddTodoInput } from "./AddTodoInput";
import { Checkbox } from "./Checkbox";

describe("Checkbox", () => {
  it("is named by its label and reports the state the click asked for", async () => {
    const onChange = vi.fn();
    render(() => (
      <Checkbox checked={false} onChange={onChange}>
        Book physio
      </Checkbox>
    ));
    await userEvent.click(screen.getByRole("checkbox", { name: "Book physio" }));
    expect(onChange).toHaveBeenCalledWith(true);
  });

  it("shows only what its owner says: a refused click leaves it as it was", async () => {
    render(() => (
      <Checkbox checked={false} onChange={() => undefined}>
        Stay
      </Checkbox>
    ));
    const box = screen.getByRole("checkbox", { name: "Stay" });
    await userEvent.click(box);
    expect(box).not.toBeChecked();
  });

  it("follows the owner once it accepts", async () => {
    const [checked, setChecked] = createSignal(false);
    render(() => (
      <Checkbox checked={checked()} onChange={setChecked}>
        Go
      </Checkbox>
    ));
    const box = screen.getByRole("checkbox", { name: "Go" });
    await userEvent.click(box);
    await waitFor(() => expect(box).toBeChecked());
    await userEvent.click(box);
    await waitFor(() => expect(box).not.toBeChecked());
  });
});

describe("AddTodoInput", () => {
  it("adds the trimmed text on Enter and empties the field", async () => {
    const onAdd = vi.fn(async () => true);
    render(() => <AddTodoInput label="Add a todo" onAdd={onAdd} />);
    const input = screen.getByRole("textbox", { name: "Add a todo" });
    expect(input).toHaveAttribute("placeholder", "Add a todo");
    await userEvent.type(input, "  Call Sam  {Enter}");
    expect(onAdd).toHaveBeenCalledExactlyOnceWith("Call Sam");
    expect(input).toHaveValue("");
  });

  it("ignores Enter on blank text and keeps what was typed", async () => {
    const onAdd = vi.fn(async () => true);
    render(() => <AddTodoInput label="Add a todo" onAdd={onAdd} />);
    const input = screen.getByRole("textbox", { name: "Add a todo" });
    await userEvent.type(input, "   {Enter}");
    expect(onAdd).not.toHaveBeenCalled();
    expect(input).toHaveValue("   ");
  });

  it("does not send the same text twice while it is being added", async () => {
    let finish!: (ok: boolean) => void;
    const onAdd = vi.fn(() => new Promise<boolean>((r) => (finish = r)));
    render(() => <AddTodoInput label="Add a todo" onAdd={onAdd} />);
    const input = screen.getByRole("textbox", { name: "Add a todo" });
    await userEvent.type(input, "Once{Enter}{Enter}");
    expect(onAdd).toHaveBeenCalledTimes(1);
    finish(true);
  });

  it("gives the text back when it was not added, unless something else was typed", async () => {
    let finish!: (ok: boolean) => void;
    const onAdd = vi.fn(() => new Promise<boolean>((r) => (finish = r)));
    render(() => <AddTodoInput label="Add a todo" onAdd={onAdd} />);
    const input = screen.getByRole("textbox", { name: "Add a todo" });
    await userEvent.type(input, "First{Enter}");
    finish(false);
    await waitFor(() => expect(input).toHaveValue("First"));

    await userEvent.type(input, "{Enter}");
    await userEvent.type(input, "Second");
    finish(false);
    await Promise.resolve();
    expect(input).toHaveValue("Second");
  });
});
