import { fireEvent, render, screen } from "@solidjs/testing-library";
import { afterEach, describe, expect, it, vi } from "vitest";
import { MAX_TOASTS, TOAST_MS, type Toasts, createToasts } from "../state/toasts";
import { ToastRegion } from "./ToastRegion";

/** Render the region over fresh toast state. */
function setup() {
  let toasts!: Toasts;
  function Host() {
    toasts = createToasts();
    return <ToastRegion toasts={toasts} />;
  }
  const view = render(() => <Host />);
  return { toasts, ...view };
}

describe("ToastRegion", () => {
  it("keeps a polite live region in the page before any toast", () => {
    const { container } = setup();
    expect(container.querySelector(".toast-region")).toHaveAttribute("aria-live", "polite");
  });

  it("lists the toasts in the order they were shown, with an alert only for a failure", () => {
    const { toasts, container } = setup();
    toasts.show("Undid: Add item");
    toasts.show("Could not undo: locked", "danger");
    toasts.show("Nothing to undo");
    const shown = Array.from(container.querySelectorAll(".toast-message")).map((el) => el.textContent);
    expect(shown).toEqual(["Undid: Add item", "Could not undo: locked", "Nothing to undo"]);
    expect(screen.getAllByRole("alert")).toEqual([screen.getByText("Could not undo: locked").closest(".toast")]);
    expect(screen.getByText("Nothing to undo").closest(".toast")).not.toHaveAttribute("role");
  });

  it("gives every toast a close button that names its message and removes it", () => {
    const { toasts } = setup();
    toasts.show("Undid: Add item");
    toasts.show("Could not undo: locked", "danger");
    expect(screen.getAllByRole("button")).toHaveLength(2);
    fireEvent.click(screen.getByRole("button", { name: "Dismiss: Could not undo: locked" }));
    expect(screen.queryByText("Could not undo: locked")).toBeNull();
    expect(screen.getByText("Undid: Add item")).toBeInTheDocument();
  });

  it("moves focus to a remaining close button when one is closed from the keyboard", () => {
    const { toasts } = setup();
    toasts.show("one", "danger");
    toasts.show("two", "danger");
    const first = screen.getByRole("button", { name: "Dismiss: one" });
    first.focus();
    fireEvent.click(first);
    expect(screen.getByRole("button", { name: "Dismiss: two" })).toHaveFocus();
  });

  it("leaves focus alone when a toast is closed with the mouse", () => {
    const { toasts } = setup();
    toasts.show("one", "danger");
    toasts.show("two", "danger");
    // A mouse click has `detail` 1 (the click count); a key press has 0.
    fireEvent.click(screen.getByRole("button", { name: "Dismiss: one" }), { detail: 1 });
    expect(screen.queryByText("one")).toBeNull();
    expect(screen.getByRole("button", { name: "Dismiss: two" })).not.toHaveFocus();
  });
});

describe("ToastRegion timers", () => {
  afterEach(() => vi.useRealTimers());

  it("holds the timers while the pointer is over the toasts and lets them run on when it leaves", () => {
    vi.useFakeTimers();
    const { toasts, container } = setup();
    toasts.show("Undid: Add item");
    const region = container.querySelector(".toast-region") as HTMLElement;
    vi.advanceTimersByTime(3000);
    fireEvent.mouseOver(screen.getByText("Undid: Add item"));
    vi.advanceTimersByTime(60_000);
    expect(screen.getByText("Undid: Add item")).toBeInTheDocument();
    fireEvent.mouseLeave(region);
    vi.advanceTimersByTime(TOAST_MS - 3000 - 1);
    expect(screen.getByText("Undid: Add item")).toBeInTheDocument();
    vi.advanceTimersByTime(1);
    expect(screen.queryByText("Undid: Add item")).toBeNull();
  });

  it("holds the timers while a close button has focus", () => {
    vi.useFakeTimers();
    const { toasts } = setup();
    toasts.show("Undid: Add item");
    const button = screen.getByRole("button", { name: "Dismiss: Undid: Add item" });
    button.focus();
    vi.advanceTimersByTime(TOAST_MS * 3);
    expect(screen.getByText("Undid: Add item")).toBeInTheDocument();
    button.blur();
    vi.advanceTimersByTime(TOAST_MS);
    expect(screen.queryByText("Undid: Add item")).toBeNull();
  });

  it("lets the timers run on after a mouse close once the pointer has left", () => {
    vi.useFakeTimers();
    const { toasts, container } = setup();
    toasts.show("one");
    toasts.show("two");
    const region = container.querySelector(".toast-region") as HTMLElement;
    fireEvent.mouseOver(screen.getByText("one"));
    fireEvent.click(screen.getByRole("button", { name: "Dismiss: one" }), { detail: 1 });
    fireEvent.mouseOver(screen.getByText("two"));
    fireEvent.mouseLeave(region);
    vi.advanceTimersByTime(TOAST_MS);
    expect(screen.queryByText("two")).toBeNull();
  });

  it("lets the timers run on when the focused toast is pushed out by newer ones", () => {
    vi.useFakeTimers();
    const { toasts } = setup();
    toasts.show("first");
    screen.getByRole("button", { name: "Dismiss: first" }).focus();
    for (let n = 0; n < MAX_TOASTS; n++) toasts.show(`later ${n}`);
    expect(screen.queryByText("first")).toBeNull();
    // The removed button does not fire "focus out" here; the region must notice.
    expect(document.activeElement).toBe(document.body);
    vi.advanceTimersByTime(TOAST_MS);
    expect(screen.queryByText("later 0")).toBeNull();
  });
});

