import { fireEvent, render, screen } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { Show, createSignal } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import { TODAY, makeNode, makeTodo } from "../test/todoFixtures";
import { TodoRow } from "./TodoRow";

/** A row for a todo with the text `text`; `props` override the rest. */
const row = (text: string, props: Partial<Parameters<typeof TodoRow>[0]> = {}) => (
  <TodoRow node={makeNode(makeTodo("a", { text }))} today={TODAY} onDone={() => undefined} {...props} />
);

/** A row for a todo with the text `text` and one subtask; `props` override the rest. */
const rowWithPart = (text: string, props: Partial<Parameters<typeof TodoRow>[0]> = {}) =>
  row(text, { node: makeNode(makeTodo("a", { text }), { children: [makeNode(makeTodo("b", { text: "Part", parent_id: "a" }))] }), ...props });

describe("TodoRow editing", () => {
  it("keeps what was typed when a reload changes the todo's text under the open editor", async () => {
    const [text, setText] = createSignal("Book physio");
    render(() => (
      <TodoRow node={makeNode(makeTodo("a", { text: text() }))} today={TODAY} onDone={() => undefined} onUpdate={() => undefined} />
    ));
    await userEvent.click(screen.getByRole("button", { name: "Edit Book physio" }));
    const input = await screen.findByRole("textbox", { name: /^Text of/ });
    await userEvent.type(input, "!");
    setText("Book physio (synced)");
    expect(input).toHaveValue("Book physio!");
  });

  it("saves the typed fields when the row goes away while its editor is open", async () => {
    const onUpdate = vi.fn();
    const [shown, setShown] = createSignal(true);
    render(() => <Show when={shown()}>{row("Book physio", { onUpdate })}</Show>);
    await userEvent.click(screen.getByRole("button", { name: "Edit Book physio" }));
    await userEvent.type(await screen.findByRole("textbox", { name: /^Text of/ }), "!");
    setShown(false);
    expect(onUpdate).toHaveBeenCalledExactlyOnceWith({
      text: "Book physio!",
      due: null,
      priority: null,
      estimate_min: null,
    });
  });

  it("saves nothing on removal when the editor was not changed", async () => {
    const onUpdate = vi.fn();
    const [shown, setShown] = createSignal(true);
    render(() => <Show when={shown()}>{row("Book physio", { onUpdate })}</Show>);
    await userEvent.click(screen.getByRole("button", { name: "Edit Book physio" }));
    await screen.findByRole("textbox", { name: /^Text of/ });
    setShown(false);
    expect(onUpdate).not.toHaveBeenCalled();
  });

  it("hides the Edit button while its editor is open", async () => {
    render(() => row("Book physio", { onUpdate: () => undefined }));
    await userEvent.click(screen.getByRole("button", { name: "Edit Book physio" }));
    expect(screen.queryByRole("button", { name: "Edit Book physio" })).toBeNull();
  });

  it("opens the editor for a new subtask from + subtask and adds it on Enter", async () => {
    const onAddChild = vi.fn();
    const onExpand = vi.fn();
    render(() => row("Write report", { onAddChild, onExpand }));
    await userEvent.click(screen.getByRole("button", { name: "Add subtask to Write report" }));
    expect(onExpand).toHaveBeenCalledOnce();
    const input = await screen.findByRole("textbox", { name: "Text of the new subtask of Write report" });
    expect(input).toHaveValue("");
    await userEvent.type(input, "Draft intro{Enter}");
    expect(onAddChild).toHaveBeenCalledExactlyOnceWith({
      text: "Draft intro",
      due: null,
      priority: null,
      estimate_min: null,
    });
    expect(screen.queryByRole("group", { name: /subtask/ })).toBeNull();
    expect(screen.getByRole("button", { name: "Add subtask to Write report" })).toHaveFocus();
  });

  it("adds no subtask for a blank text", async () => {
    const onAddChild = vi.fn();
    render(() => row("Write report", { onAddChild }));
    await userEvent.click(screen.getByRole("button", { name: "Add subtask to Write report" }));
    await userEvent.type(await screen.findByRole("textbox", { name: /^Text of/ }), "  {Enter}");
    expect(onAddChild).not.toHaveBeenCalled();
    expect(screen.queryByRole("group", { name: /subtask/ })).toBeNull();
  });
});

describe("TodoRow keys", () => {
  it("does not let the calendar's arrow shortcuts see the keys it handles", async () => {
    const onIndent = vi.fn();
    const seen = vi.fn();
    document.addEventListener("keydown", seen);
    render(() => row("Book physio", { onIndent }));
    const box = screen.getByRole("checkbox", { name: "Book physio" });
    box.focus();
    expect(fireEvent.keyDown(box, { key: "ArrowRight", altKey: true })).toBe(false);
    expect(onIndent).toHaveBeenCalledOnce();
    expect(seen).not.toHaveBeenCalled();
    document.removeEventListener("keydown", seen);
  });

  it("lets an arrow pass when the row has nothing to do with it", () => {
    render(() => row("Book physio"));
    const box = screen.getByRole("checkbox", { name: "Book physio" });
    expect(fireEvent.keyDown(box, { key: "ArrowLeft" })).toBe(true);
    expect(fireEvent.keyDown(box, { key: "ArrowRight", altKey: true })).toBe(true);
  });
});

describe("TodoRow indent and outdent buttons", () => {
  it("offers each button only when its move is allowed, named after the todo", () => {
    const { unmount } = render(() => row("Book physio"));
    expect(screen.queryByRole("button", { name: /^(In|Out)dent / })).toBeNull();
    unmount();
    render(() => row("Book physio", { onIndent: () => undefined }));
    expect(screen.getByRole("button", { name: "Indent Book physio" })).toHaveAttribute("aria-keyshortcuts", "Alt+ArrowRight");
    expect(screen.queryByRole("button", { name: "Outdent Book physio" })).toBeNull();
  });

  it("calls the handlers on click", async () => {
    const onIndent = vi.fn();
    const onOutdent = vi.fn();
    render(() => row("Book physio", { onIndent, onOutdent }));
    await userEvent.click(screen.getByRole("button", { name: "Outdent Book physio" }));
    expect(onOutdent).toHaveBeenCalledOnce();
    expect(onIndent).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Indent Book physio" }));
    expect(onIndent).toHaveBeenCalledOnce();
  });

  it("keeps the buttons out of the tab order, like the twisty", () => {
    render(() => row("Book physio", { onIndent: () => undefined, onOutdent: () => undefined }));
    for (const name of ["Indent Book physio", "Outdent Book physio"]) {
      expect(screen.getByRole("button", { name })).toHaveAttribute("tabindex", "-1");
    }
  });

  it("lists only the keys that do something on the row in the checkbox's aria-keyshortcuts", () => {
    const keys = () => screen.getByRole("checkbox", { name: "Book physio" }).getAttribute("aria-keyshortcuts");
    const plain = render(() => row("Book physio"));
    expect(keys()).toBeNull(); // a root without children that cannot move
    plain.unmount();
    const moving = render(() => row("Book physio", { onIndent: () => undefined, onOutdent: () => undefined, parent: { effective_due: null, effective_priority: "normal" } }));
    expect(keys()).toBe("ArrowLeft Alt+ArrowRight Alt+ArrowLeft"); // it has a parent to go up to
    moving.unmount();
    const parent = render(() => rowWithPart("Book physio", { expanded: true, onOutdent: () => undefined }));
    expect(keys()).toBe("ArrowRight ArrowLeft Alt+ArrowLeft"); // it can collapse, and expands (goes in) with →
    parent.unmount();
    render(() => rowWithPart("Book physio", { expanded: false }));
    expect(keys()).toBe("ArrowRight"); // collapsed root: only → does something
  });
});
