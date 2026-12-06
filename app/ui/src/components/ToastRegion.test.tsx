import { fireEvent, render, screen, waitFor } from "@solidjs/testing-library";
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

describe("ToastRegion action", () => {
  afterEach(() => vi.useRealTimers());

  it("shows an Undo button on a toast that has an action and not on one that has none", () => {
    const { toasts } = setup();
    toasts.show("Accepted: Run", "neutral", { label: "Undo", run: vi.fn() });
    toasts.show("Could not save", "danger");
    expect(screen.getAllByRole("button", { name: /^Undo:/ })).toHaveLength(1);
    expect(screen.getByText("Accepted: Run").closest(".toast")).toContainElement(screen.getByRole("button", { name: /^Undo:/ }));
    expect(screen.getByText("Could not save").closest(".toast")?.querySelectorAll("button")).toHaveLength(1);
  });

  it("puts the action before the close button", () => {
    const { toasts } = setup();
    toasts.show("Accepted: Run", "neutral", { label: "Undo", run: vi.fn() });
    const buttons = Array.from(screen.getByText("Accepted: Run").closest(".toast")?.querySelectorAll("button") ?? []);
    expect(buttons.map((b) => b.getAttribute("aria-label") ?? b.textContent)).toEqual(["Undo: Accepted: Run", "Dismiss: Accepted: Run"]);
  });

  it("runs the action and dismisses the toast when it is pressed", () => {
    const { toasts } = setup();
    const run = vi.fn();
    toasts.show("Accepted: Run", "neutral", { label: "Undo", run });
    toasts.show("other");
    fireEvent.click(screen.getByRole("button", { name: /^Undo:/ }));
    expect(run).toHaveBeenCalledOnce();
    expect(screen.queryByText("Accepted: Run")).toBeNull();
    expect(screen.getByText("other")).toBeInTheDocument();
  });

  it("keeps the toast when the action says it could not start", () => {
    const { toasts } = setup();
    const run = vi.fn(() => false);
    toasts.show("Accepted: Run", "neutral", { label: "Undo", run });
    fireEvent.click(screen.getByRole("button", { name: /^Undo:/ }));
    expect(run).toHaveBeenCalledOnce();
    expect(screen.getByText("Accepted: Run")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^Undo:/ })).toBeInTheDocument();
  });

  it("holds the timers while the action has focus", () => {
    vi.useFakeTimers();
    const { toasts } = setup();
    toasts.show("Accepted: Run", "neutral", { label: "Undo", run: vi.fn() });
    const button = screen.getByRole("button", { name: /^Undo:/ });
    button.focus();
    vi.advanceTimersByTime(TOAST_MS * 3);
    expect(screen.getByText("Accepted: Run")).toBeInTheDocument();
    button.blur();
    vi.advanceTimersByTime(TOAST_MS);
    expect(screen.queryByText("Accepted: Run")).toBeNull();
  });

  it("moves focus to a remaining toast's close button when the action is pressed from the keyboard", () => {
    const { toasts } = setup();
    toasts.show("one", "danger");
    toasts.show("two", "neutral", { label: "Undo", run: vi.fn() });
    const undo = screen.getByRole("button", { name: /^Undo:/ });
    undo.focus();
    fireEvent.click(undo); // detail 0: a key press
    expect(screen.getByRole("button", { name: "Dismiss: one" })).toHaveFocus();
  });
});

describe("ToastRegion keeps the toasts it has", () => {
  it("leaves an older toast's DOM, and the focus on its close button, alone when a newer toast with an action comes", () => {
    const { toasts } = setup();
    toasts.show("Could not save", "danger");
    toasts.show("Moved Deep work to 9:15am", "neutral", { label: "Undo", run: vi.fn() });
    const alert = screen.getByText("Could not save").closest(".toast");
    const older = screen.getByText("Moved Deep work to 9:15am").closest(".toast");
    const close = screen.getByRole("button", { name: "Dismiss: Could not save" });
    close.focus();
    toasts.show("Resized Deep work to 2h 15m", "neutral", { label: "Undo", run: vi.fn() });
    expect(screen.getByText("Could not save").closest(".toast")).toBe(alert);
    expect(screen.getByText("Moved Deep work to 9:15am").closest(".toast")).toBe(older);
    expect(screen.getByRole("button", { name: "Dismiss: Could not save" })).toBe(close);
    expect(close).toHaveFocus();
    // The older toast lost its Undo, as before; the newest has it.
    expect(older?.querySelector(".toast-action")).toBeNull();
    expect(screen.getAllByRole("button", { name: /^Undo:/ })).toHaveLength(1);
  });

  it("leaves every toast's DOM alone when the Undo buttons are taken off", () => {
    const { toasts } = setup();
    toasts.show("one", "danger");
    toasts.show("two", "neutral", { label: "Undo", run: vi.fn() });
    const nodes = ["one", "two"].map((m) => screen.getByText(m).closest(".toast"));
    toasts.clearActions();
    expect(["one", "two"].map((m) => screen.getByText(m).closest(".toast"))).toEqual(nodes);
    ["one", "two"].forEach((m, at) => expect(screen.getByText(m).closest(".toast")).toBe(nodes[at]));
    expect(screen.queryByRole("button", { name: /^Undo:/ })).toBeNull();
  });
});

describe("ToastRegion when a message is shown again", () => {
  it("moves focus to the close button of the toast that replaces the one that had it", () => {
    const { toasts } = setup();
    toasts.show("Started timer: Deep work");
    screen.getByRole("button", { name: "Dismiss: Started timer: Deep work" }).focus();
    toasts.show("Started timer: Deep work");
    const close = screen.getByRole("button", { name: "Dismiss: Started timer: Deep work" });
    expect(screen.getAllByRole("button")).toHaveLength(1);
    expect(close).toHaveFocus();
  });

  it("leaves focus alone when the replaced toast did not have it", () => {
    const { toasts } = setup();
    toasts.show("Started timer: Deep work");
    toasts.show("other");
    screen.getByRole("button", { name: "Dismiss: other" }).focus();
    toasts.show("Started timer: Deep work");
    expect(screen.getByRole("button", { name: "Dismiss: other" })).toHaveFocus();
  });
});

describe("ToastRegion names and hints", () => {
  it("names the action with its label first and the message after it", () => {
    const { toasts } = setup();
    toasts.show("Moved Deep work to 9:15am", "neutral", { label: "Undo", run: vi.fn() });
    expect(screen.getByRole("button", { name: "Undo: Moved Deep work to 9:15am" })).toHaveTextContent("Undo");
  });

  it("tells a keyboard user the undo key, in text that is not drawn, and on the button", () => {
    const { toasts, container } = setup();
    toasts.show("Moved Deep work to 9:15am", "neutral", { label: "Undo", run: vi.fn() });
    toasts.show("Plain");
    const hint = container.querySelector(".toast .visually-hidden");
    expect(hint?.textContent).toMatch(/^Undo shortcut: (⌘Z|Ctrl\+Z)$/);
    expect(container.querySelectorAll(".toast .visually-hidden")).toHaveLength(1);
    expect(screen.getByRole("button", { name: /^Undo:/ }).getAttribute("aria-keyshortcuts")).toMatch(/^(Meta|Control)\+Z$/);
  });
});

describe("ToastRegion focus after the last toast (D109)", () => {
  /** A button outside the region that has focus when the keyboard user goes into it. */
  function outsideButton() {
    const button = document.createElement("button");
    button.textContent = "elsewhere";
    document.body.append(button);
    return button;
  }
  /** A grid box of an occurrence, as `findOccurrence` finds it. */
  function box(itemId: string, date: string) {
    const el = document.createElement("button");
    el.dataset.itemId = itemId;
    el.dataset.date = date;
    document.body.append(el);
    return el;
  }
  afterEach(() => document.body.querySelectorAll("body > button, body > main").forEach((el) => el.remove()));

  it("goes back to where the user came from when the only toast is closed from the keyboard", () => {
    const { toasts } = setup();
    const before = outsideButton();
    toasts.show("Deleted Deep work", "danger");
    before.focus();
    screen.getByRole("button", { name: "Dismiss: Deleted Deep work" }).focus();
    expect(before).not.toHaveFocus();
    fireEvent.click(screen.getByRole("button", { name: "Dismiss: Deleted Deep work" })); // a key press
    expect(before).toHaveFocus();
  });

  it("goes to the calendar when there is nowhere the user came from", () => {
    const { toasts } = setup();
    const main = document.createElement("main");
    main.tabIndex = -1;
    document.body.append(main);
    toasts.show("Deleted Deep work", "danger");
    screen.getByRole("button", { name: "Dismiss: Deleted Deep work" }).focus();
    fireEvent.click(screen.getByRole("button", { name: "Dismiss: Deleted Deep work" }));
    expect(main).toHaveFocus();
  });

  it("goes to the restored occurrence after Undo when the action knows it", async () => {
    const { toasts } = setup();
    const before = outsideButton();
    const restored = box("dw", "2026-10-13");
    toasts.show("Moved Deep work to 9:15am", "neutral", { label: "Undo", run: vi.fn(), restores: { itemId: "dw", date: "2026-10-13" } });
    before.focus();
    screen.getByRole("button", { name: /^Undo:/ }).focus();
    fireEvent.click(screen.getByRole("button", { name: /^Undo:/ }));
    await waitFor(() => expect(restored).toHaveFocus());
  });

  it("waits for the undo to finish when the action returns a promise, and then finds the occurrence", async () => {
    const { toasts } = setup();
    const before = outsideButton();
    let finish: () => void = () => {};
    const run = vi.fn(() => new Promise<void>((resolve) => (finish = resolve)));
    toasts.show("Deleted Deep work", "neutral", { label: "Undo", run, restores: { itemId: "dw", date: "2026-10-13" } });
    before.focus();
    screen.getByRole("button", { name: /^Undo:/ }).focus();
    fireEvent.click(screen.getByRole("button", { name: /^Undo:/ }));
    expect(screen.queryByText("Deleted Deep work")).toBeNull();
    // The deleted item's box comes back with the reload that the undo ends with.
    const restored = box("dw", "2026-10-13");
    finish();
    await waitFor(() => expect(restored).toHaveFocus());
  });

  it("leaves focus alone when the user has moved on before the undo finished", async () => {
    const { toasts } = setup();
    const before = outsideButton();
    const other = outsideButton();
    let finish: () => void = () => {};
    toasts.show("Deleted Deep work", "neutral", {
      label: "Undo",
      run: () => new Promise<void>((resolve) => (finish = resolve)),
      restores: { itemId: "dw", date: "2026-10-13" },
    });
    before.focus();
    screen.getByRole("button", { name: /^Undo:/ }).focus();
    fireEvent.click(screen.getByRole("button", { name: /^Undo:/ }));
    other.focus();
    box("dw", "2026-10-13");
    finish();
    await Promise.resolve();
    await Promise.resolve();
    expect(other).toHaveFocus();
  });

  it("goes back to where the user came from when Undo does not know the occurrence", () => {
    const { toasts } = setup();
    const before = outsideButton();
    toasts.show("Accepted: Run", "neutral", { label: "Undo", run: vi.fn() });
    before.focus();
    screen.getByRole("button", { name: /^Undo:/ }).focus();
    fireEvent.click(screen.getByRole("button", { name: /^Undo:/ }));
    expect(before).toHaveFocus();
  });

  it("does not move focus after a mouse click", () => {
    const { toasts } = setup();
    const before = outsideButton();
    toasts.show("Deleted Deep work", "danger");
    before.focus();
    fireEvent.click(screen.getByRole("button", { name: "Dismiss: Deleted Deep work" }), { detail: 1 });
    expect(before).toHaveFocus();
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

