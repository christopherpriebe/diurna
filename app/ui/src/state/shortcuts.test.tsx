import { fireEvent, render } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import { type ShortcutHandlers, useShortcuts } from "./shortcuts";

function setup(onEscape?: () => boolean, enabled?: () => boolean, singleKeys?: () => boolean) {
  const handlers: ShortcutHandlers = {
    quickAdd: vi.fn(),
    search: vi.fn(),
    day: vi.fn(),
    week: vi.fn(),
    month: vi.fn(),
    prev: vi.fn(),
    next: vi.fn(),
    today: vi.fn(),
    undo: vi.fn(),
    nextProposal: vi.fn(),
    prevProposal: vi.fn(),
    acceptProposal: vi.fn(),
    editProposal: vi.fn(),
    dismissProposal: vi.fn(),
    acceptAll: vi.fn(),
    settings: vi.fn(),
    toggleTimer: vi.fn(),
    deleteItem: vi.fn(),
    nudgeEarlier: vi.fn(),
    nudgeLater: vi.fn(),
    dayEarlier: vi.fn(),
    dayLater: vi.fn(),
    shorter: vi.fn(),
    longer: vi.fn(),
    zoomIn: vi.fn(),
    zoomOut: vi.fn(),
    zoomReset: vi.fn(),
  };
  function Host() {
    useShortcuts(handlers, onEscape, enabled, singleKeys);
    return (
      <div>
        <input aria-label="field" />
        <input type="checkbox" aria-label="box" />
        <button type="button">btn</button>
      </div>
    );
  }
  const view = render(() => <Host />);
  return { handlers, ...view };
}

describe("useShortcuts", () => {
  it("calls the proposal handlers", () => {
    const { handlers } = setup();
    fireEvent.keyDown(document.body, { key: "g" });
    fireEvent.keyDown(document.body, { key: "G", shiftKey: true });
    fireEvent.keyDown(document.body, { key: "a" });
    fireEvent.keyDown(document.body, { key: "A", shiftKey: true });
    fireEvent.keyDown(document.body, { key: "e" });
    fireEvent.keyDown(document.body, { key: "x" });
    for (const name of ["nextProposal", "prevProposal", "acceptProposal", "acceptAll", "editProposal", "dismissProposal"] as const) {
      expect(handlers[name], name).toHaveBeenCalledOnce();
    }
  });

  it("calls the handler and prevents the default", () => {
    const { handlers } = setup();
    const notPrevented = fireEvent.keyDown(document.body, { key: "w" });
    expect(handlers.week).toHaveBeenCalledOnce();
    expect(notPrevented).toBe(false);
  });

  it("handles every key", () => {
    const { handlers } = setup();
    for (const k of ["/", "n", "f", "d", "w", "m", "ArrowLeft", "ArrowRight", "t"]) {
      fireEvent.keyDown(document.body, { key: k });
    }
    expect(handlers.quickAdd).toHaveBeenCalledTimes(2);
    expect(handlers.search).toHaveBeenCalledOnce();
    expect(handlers.day).toHaveBeenCalledOnce();
    expect(handlers.month).toHaveBeenCalledOnce();
    expect(handlers.prev).toHaveBeenCalledOnce();
    expect(handlers.next).toHaveBeenCalledOnce();
    expect(handlers.today).toHaveBeenCalledOnce();
  });

  it("works from a focused button", () => {
    const { handlers, getByRole } = setup();
    fireEvent.keyDown(getByRole("button"), { key: "m" });
    expect(handlers.month).toHaveBeenCalledOnce();
  });

  it("ignores keys typed into a field and leaves them alone", () => {
    const { handlers, getByRole } = setup();
    const notPrevented = fireEvent.keyDown(getByRole("textbox"), { key: "d" });
    expect(handlers.day).not.toHaveBeenCalled();
    expect(notPrevented).toBe(true);
  });

  it("ignores modified keys but opens search on ⌘K from a field", () => {
    const { handlers, getByRole } = setup();
    fireEvent.keyDown(document.body, { key: "t", ctrlKey: true });
    fireEvent.keyDown(document.body, { key: "t", metaKey: true });
    fireEvent.keyDown(document.body, { key: "t", altKey: true });
    expect(handlers.today).not.toHaveBeenCalled();
    fireEvent.keyDown(getByRole("textbox"), { key: "k", metaKey: true });
    expect(handlers.search).toHaveBeenCalledOnce();
  });

  it("blurs a field on Escape", () => {
    const { getByRole } = setup();
    const input = getByRole("textbox");
    input.focus();
    expect(input).toHaveFocus();
    fireEvent.keyDown(input, { key: "Escape" });
    expect(input).not.toHaveFocus();
  });

  it("acts on plain keys and Escape while a checkbox has focus", () => {
    const onEscape = vi.fn(() => true);
    const { handlers, getByRole } = setup(onEscape);
    const box = getByRole("checkbox");
    box.focus();
    expect(fireEvent.keyDown(box, { key: "w" })).toBe(false);
    expect(handlers.week).toHaveBeenCalledOnce();
    fireEvent.keyDown(box, { key: "Escape" });
    expect(onEscape).toHaveBeenCalledOnce();
    expect(box).toHaveFocus();
  });

  it("calls onEscape outside fields and prevents the default only when it handled the key", () => {
    const onEscape = vi.fn(() => true);
    setup(onEscape);
    expect(fireEvent.keyDown(document.body, { key: "Escape" })).toBe(false);
    expect(onEscape).toHaveBeenCalledOnce();
    onEscape.mockReturnValue(false);
    expect(fireEvent.keyDown(document.body, { key: "Escape" })).toBe(true);
  });

  it("does not call onEscape for the Escape that leaves a field", () => {
    const onEscape = vi.fn(() => true);
    const { getByRole } = setup(onEscape);
    const input = getByRole("textbox");
    input.focus();
    fireEvent.keyDown(input, { key: "Escape" });
    expect(onEscape).not.toHaveBeenCalled();
  });

  it("undoes with Ctrl+Z, except in a field where the field's own undo works", () => {
    const { handlers, getByRole } = setup();
    expect(fireEvent.keyDown(document.body, { key: "z", ctrlKey: true })).toBe(false);
    expect(handlers.undo).toHaveBeenCalledOnce();
    expect(fireEvent.keyDown(getByRole("textbox"), { key: "z", ctrlKey: true })).toBe(true);
    expect(handlers.undo).toHaveBeenCalledOnce();
  });

  it("undoes once for a held key: auto-repeat events are swallowed", () => {
    const { handlers } = setup();
    fireEvent.keyDown(document.body, { key: "z", ctrlKey: true });
    expect(fireEvent.keyDown(document.body, { key: "z", ctrlKey: true, repeat: true })).toBe(false);
    fireEvent.keyDown(document.body, { key: "z", ctrlKey: true, repeat: true });
    expect(handlers.undo).toHaveBeenCalledOnce();
  });

  it("skips events another handler already handled", () => {
    const { handlers, getByRole } = setup();
    const button = getByRole("button");
    button.addEventListener("keydown", (e) => e.preventDefault());
    fireEvent.keyDown(button, { key: "ArrowRight" });
    expect(handlers.next).not.toHaveBeenCalled();
  });

  it("stops listening when the host unmounts", () => {
    const { handlers, unmount } = setup();
    unmount();
    fireEvent.keyDown(document.body, { key: "w" });
    expect(handlers.week).not.toHaveBeenCalled();
  });

  it("ignores every shortcut but search, undo and Escape while disabled", () => {
    let enabled = false;
    const onEscape = vi.fn(() => true);
    const { handlers } = setup(onEscape, () => enabled);
    for (const k of ["/", "w", "ArrowRight", "t"]) fireEvent.keyDown(document.body, { key: k });
    expect(Object.values(handlers).every((h) => (h as ReturnType<typeof vi.fn>).mock.calls.length === 0)).toBe(true);
    fireEvent.keyDown(document.body, { key: "k", metaKey: true }); // the palette closes the drawer itself
    expect(handlers.search).toHaveBeenCalledOnce();
    fireEvent.keyDown(document.body, { key: "z", metaKey: true }); // undo acts on data, not on what the drawer covers
    expect(handlers.undo).toHaveBeenCalledOnce();
    fireEvent.keyDown(document.body, { key: "," }); // the Settings screen can always be left again
    expect(handlers.settings).toHaveBeenCalledOnce();
    fireEvent.keyDown(document.body, { key: "Escape" });
    expect(onEscape).toHaveBeenCalledOnce();
    enabled = true;
    fireEvent.keyDown(document.body, { key: "w" });
    expect(handlers.week).toHaveBeenCalledOnce();
  });

  it("ignores the single-character keys while the preference is off, and follows it when it changes (D109)", () => {
    const [on, setOn] = createSignal(false);
    const { handlers } = setup(undefined, undefined, on);
    for (const k of ["n", "f", "d", "w", "m", "t", "g", ",", "=", "0", "s", "Delete"]) fireEvent.keyDown(document.body, { key: k });
    fireEvent.keyDown(document.body, { key: "G", shiftKey: true });
    for (const [name, handler] of Object.entries(handlers)) expect(handler, name).not.toHaveBeenCalled();
    // The combinations and the view-stepping arrows still work.
    fireEvent.keyDown(document.body, { key: "k", ctrlKey: true });
    fireEvent.keyDown(document.body, { key: "z", metaKey: true });
    fireEvent.keyDown(document.body, { key: ",", metaKey: true });
    fireEvent.keyDown(document.body, { key: "ArrowDown", altKey: true });
    fireEvent.keyDown(document.body, { key: "ArrowRight" });
    expect(handlers.search).toHaveBeenCalledOnce();
    expect(handlers.undo).toHaveBeenCalledOnce();
    expect(handlers.settings).toHaveBeenCalledOnce();
    expect(handlers.nudgeLater).toHaveBeenCalledOnce();
    expect(handlers.next).toHaveBeenCalledOnce();
    setOn(true);
    fireEvent.keyDown(document.body, { key: "n" });
    expect(handlers.quickAdd).toHaveBeenCalledOnce();
  });

  it("calls the day handlers for Alt with ← and →, and prevents the browser's own history keys", () => {
    const { handlers } = setup();
    expect(fireEvent.keyDown(document.body, { key: "ArrowLeft", altKey: true })).toBe(false);
    expect(fireEvent.keyDown(document.body, { key: "ArrowRight", altKey: true })).toBe(false);
    expect(handlers.dayEarlier).toHaveBeenCalledOnce();
    expect(handlers.dayLater).toHaveBeenCalledOnce();
    expect(handlers.prev).not.toHaveBeenCalled();
    expect(handlers.next).not.toHaveBeenCalled();
  });
});
