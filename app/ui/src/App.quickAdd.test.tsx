import { fireEvent, screen, waitFor } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { PARSE_DEBOUNCE_MS } from "./state/quickAdd";
import { tick } from "./test/async";
import { ApiError, type QuickReading } from "./lib/api";
import { createFakeApi } from "./test/fakeApi";
import { renderApp } from "./test/renderApp";

const reading = (title: string, extra: Partial<QuickReading> = {}): QuickReading => ({
  type_id: "core/event",
  title,
  date: "2026-10-13",
  start_min: 18 * 60,
  dur_min: 60,
  ...extra,
});

const input = () => screen.getByRole("combobox", { name: "Quick add" });
const preview = () => document.querySelector<HTMLElement>('[data-testid="quick-preview"]');
const heading = () => screen.getByRole("heading", { level: 1 }).textContent;

/** Render with a fake whose parse always answers `readings`. */
function setup(readings: QuickReading[], overrides: Parameters<typeof createFakeApi>[0] = {}) {
  const parseReadings = vi.fn(async () => readings);
  const quickAdd = vi.fn(async (_reading: QuickReading) => ({ id: "new-id", warnings: [], undo_step: null }));
  const api = createFakeApi({ ...overrides, overrides: { parseReadings, quickAdd, ...overrides.overrides } });
  return { ...renderApp({ api }), parseReadings, quickAdd };
}

describe("idle command line", () => {
  it("is labelled, shows the examples and the shortcut hints, and no preview", () => {
    setup([]);
    expect(input()).toHaveAttribute(
      "placeholder",
      "gym tue 6pm 1h · /block essay 9-11am · /sleep 11:30pm 7am · /todo report due fri",
    );
    expect(document.querySelector(".cmdline-hints")).toHaveTextContent("add");
    expect(document.querySelector(".cmdline-hints")).toHaveTextContent("commands");
    expect(preview()).toBeNull();
  });

  it("does not parse empty input", async () => {
    const { parseReadings } = setup([]);
    await userEvent.type(input(), "a");
    await userEvent.clear(input());
    await tick(PARSE_DEBOUNCE_MS * 2);
    expect(parseReadings).not.toHaveBeenCalled();
  });
});

describe("+todos", () => {
  const block = reading("Work", { type_id: "core/block", start_min: 540, dur_min: 90, open: true });

  it("says in the summary that the block is open for todos", async () => {
    setup([block]);
    await userEvent.type(input(), "/block Work +todos");
    await waitFor(() =>
      expect(document.querySelector(".cmdline-summary")).toHaveTextContent("Task block ▾ · Work · Tue 13 · 9–10:30am · open for todos"),
    );
  });

  it("adds the reading with open set", async () => {
    const { quickAdd } = setup([block]);
    await userEvent.type(input(), "/block Work +todos{Enter}");
    await waitFor(() => expect(quickAdd).toHaveBeenCalledTimes(1));
    expect(quickAdd.mock.calls[0]?.[0]).toMatchObject({ type_id: "core/block", open: true });
  });

  it("shows the warning of a reading that ignored it, and no 'open for todos'", async () => {
    setup([reading("Gym", { open: false, warnings: ["Only a block can be open for todos, so +todos was ignored"] })]);
    await userEvent.type(input(), "gym +todos");
    await waitFor(() => expect(document.querySelector(".cmdline-warning")).toHaveTextContent("Only a block can be open for todos"));
    // A live region, so the warning is announced when it appears.
    expect(document.querySelector(".cmdline-warning")).toHaveAttribute("aria-live", "polite");
    expect(document.querySelector(".cmdline-summary")).not.toHaveTextContent("open for todos");
  });
});

describe("typing", () => {
  it("debounces the parse and shows the summary in a polite live region", async () => {
    const { parseReadings } = setup([reading("Gym")]);
    await userEvent.type(input(), "gym tue 6pm");
    await waitFor(() => expect(document.querySelector(".cmdline-summary")).toHaveTextContent("Event ▾ · Gym · Tue 13 · 6–7pm"));
    expect(parseReadings).toHaveBeenCalledTimes(1);
    expect(parseReadings).toHaveBeenCalledWith("gym tue 6pm", "2026-10-14");
    expect(document.querySelector(".cmdline-summary")).toHaveAttribute("aria-live", "polite");
    expect(screen.getByText("add").closest(".cmdline-hint")).toHaveTextContent("↵add");
  });

  it("shows a dashed, aria-hidden preview in the column of the reading", async () => {
    setup([reading("Gym")]);
    await userEvent.type(input(), "gym");
    await waitFor(() => expect(preview()).not.toBeNull());
    const box = preview() as HTMLElement;
    expect(box).toHaveAttribute("aria-hidden", "true");
    expect(box.closest(".wk-col")).toHaveAttribute("data-date", "2026-10-13");
    expect(box.style.top).toBe(`${18 * 36}px`);
    expect(box.style.height).toBe("36px");
    expect(box).toHaveTextContent("Gym");
    expect(document.querySelectorAll('[data-testid="quick-preview"]')).toHaveLength(1);
  });

  it("shows only the start time in a short preview", async () => {
    setup([reading("Call", { dur_min: 15 })]);
    await userEvent.type(input(), "call");
    await waitFor(() => expect(preview()).not.toBeNull());
    expect(preview()).toHaveTextContent("Call6pm");
    expect(preview()).not.toHaveTextContent("Preview");
  });

  it("removes the preview when the input is emptied", async () => {
    setup([reading("Gym")]);
    await userEvent.type(input(), "gym");
    await waitFor(() => expect(preview()).not.toBeNull());
    await userEvent.clear(input());
    expect(preview()).toBeNull();
    expect(document.querySelector(".cmdline-hints")).toHaveTextContent("commands");
  });

  it("draws the preview in the day view and not in the month view", async () => {
    setup([reading("Gym")]);
    await userEvent.type(input(), "gym");
    await waitFor(() => expect(preview()).not.toBeNull());
    await userEvent.click(screen.getByRole("radio", { name: "Day" }));
    // The day view shows the selected day (Wed 14), so a Tue reading is off screen.
    expect(preview()).toBeNull();
    await userEvent.click(screen.getByRole("radio", { name: "Week" }));
    expect(preview()).not.toBeNull();
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    expect(preview()).toBeNull();
  });

  it("does not trigger global shortcuts while typing", async () => {
    setup([]);
    await userEvent.type(input(), "wmdn/t");
    expect(input()).toHaveValue("wmdn/t");
    expect(screen.getByRole("radio", { name: "Week" })).toBeChecked();
    expect(heading()).toBe("Oct 12 – 18, 2026");
  });
});

describe("Tab cycling", () => {
  const three = [reading("A"), reading("B", { start_min: 600 }), reading("C", { date: "2026-10-15" })];

  it("steps through the readings, forward and back, and moves the preview", async () => {
    setup(three);
    await userEvent.type(input(), "x");
    await waitFor(() => expect(preview()).not.toBeNull());
    const hint = () => document.querySelector(".cmdline-hints");
    expect(hint()).toHaveTextContent("Tab↓2 more readings");
    await userEvent.tab();
    expect(input()).toHaveFocus();
    expect(document.querySelector(".cmdline-summary")).toHaveTextContent("Event ▾ · B ·");
    expect((preview() as HTMLElement).style.top).toBe(`${600 * 0.6}px`);
    await userEvent.tab();
    expect(document.querySelector(".cmdline-summary")).toHaveTextContent("Event ▾ · C · Thu 15");
    expect((preview() as HTMLElement).closest(".wk-col")).toHaveAttribute("data-date", "2026-10-15");
    await userEvent.tab({ shift: true });
    expect(document.querySelector(".cmdline-summary")).toHaveTextContent("Event ▾ · B ·");
    await userEvent.tab();
    await userEvent.tab();
    expect(document.querySelector(".cmdline-summary")).toHaveTextContent("Event ▾ · A ·");
  });

  it("lets Tab leave the field when there is only one reading", async () => {
    setup([reading("A")]);
    await userEvent.type(input(), "x");
    await waitFor(() => expect(preview()).not.toBeNull());
    expect(document.querySelector(".cmdline-hints")).not.toHaveTextContent("more reading");
    const proceeded = fireEvent.keyDown(input(), { key: "Tab" });
    expect(proceeded).toBe(true);
  });

  it("says 'reading' for exactly one other", async () => {
    setup([reading("A"), reading("B")]);
    await userEvent.type(input(), "x");
    await waitFor(() => expect(document.querySelector(".cmdline-hints")).toHaveTextContent("1 more reading"));
    expect(document.querySelector(".cmdline-hints")).not.toHaveTextContent("1 more readings");
  });
});

describe("Alternatives", () => {
  const options = () => screen.queryAllByRole("option");
  const plugin = (title: string, extra: Partial<QuickReading> = {}) =>
    reading(title, { plugin: "sample", summary: `Sample task: ${title}`, plan: [{ key: "effort", value: { number: 5 } }], ...extra });
  const mixed = () => [plugin("Review"), reading("Review"), reading("Review", { start_min: 600 })];

  it("lists the readings with the selected one marked and the plugin that made one", async () => {
    setup(mixed());
    await userEvent.type(input(), "/sample review");
    await waitFor(() => expect(options()).toHaveLength(3));
    expect(screen.getByRole("listbox", { name: "Readings" })).toBeInTheDocument();
    expect(options()[0]).toHaveTextContent("Sample task: Review · Tue 13 · 6–7pm");
    expect(options()[0]).toHaveTextContent("sample");
    expect(options()[1]).toHaveTextContent("Review · Event · Tue 13");
    expect(options()[1]).not.toHaveTextContent("sample");
    expect(options().map((o) => o.getAttribute("aria-selected"))).toEqual(["true", "false", "false"]);
    expect(input()).toHaveAttribute("aria-activedescendant", options()[0]?.id);
    expect(input()).toHaveAttribute("aria-controls", screen.getByRole("listbox").id);
  });

  it("is a combobox that says whether its list is open", async () => {
    setup(mixed());
    expect(input()).toHaveAttribute("aria-haspopup", "listbox");
    expect(input()).toHaveAttribute("aria-autocomplete", "list");
    expect(input()).toHaveAttribute("aria-expanded", "false");
    expect(input()).not.toHaveAttribute("aria-controls");
    await userEvent.type(input(), "x");
    await waitFor(() => expect(options()).toHaveLength(3));
    expect(input()).toHaveAttribute("aria-expanded", "true");
    expect(input()).toHaveAttribute("aria-controls", screen.getByRole("listbox").id);
  });

  it("silences the summary's live region while the list is open", async () => {
    setup(mixed());
    const summary = () => document.querySelector(".cmdline-summary");
    await userEvent.type(input(), "x");
    await waitFor(() => expect(options()).toHaveLength(3));
    // The combobox announces the active option; the summary would repeat it.
    expect(summary()).toHaveAttribute("aria-live", "off");
    input().blur();
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull());
    expect(summary()).toHaveAttribute("aria-live", "polite");
  });

  it("shows the list only while the field has focus", async () => {
    setup(mixed());
    await userEvent.type(input(), "x");
    await waitFor(() => expect(options()).toHaveLength(3));
    input().blur();
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull());
    expect(input()).toHaveAttribute("aria-expanded", "false");
    expect(input()).not.toHaveAttribute("aria-activedescendant");
    // The selection and the preview stay; the list comes back with the focus.
    expect(document.querySelector(".cmdline-summary")).toHaveTextContent("Sample task: Review");
    input().focus();
    await waitFor(() => expect(options()).toHaveLength(3));
    expect(options()[0]).toHaveAttribute("aria-selected", "true");
  });

  it("scrolls the selected option into view", async () => {
    const scroll = vi.fn();
    Element.prototype.scrollIntoView = scroll;
    setup(mixed());
    await userEvent.type(input(), "x");
    await waitFor(() => expect(options()).toHaveLength(3));
    scroll.mockClear();
    await userEvent.keyboard("{ArrowDown}");
    await waitFor(() => expect(scroll).toHaveBeenCalled());
    expect(scroll).toHaveBeenLastCalledWith({ block: "nearest" });
    expect(scroll.mock.contexts.at(-1)).toBe(options()[1]);
  });

  it("has no list for a single reading", async () => {
    setup([reading("A")]);
    await userEvent.type(input(), "x");
    await waitFor(() => expect(preview()).not.toBeNull());
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(input()).not.toHaveAttribute("aria-activedescendant");
  });

  it("moves the selection with the down and up arrows, wrapping, and the preview follows", async () => {
    setup(mixed());
    await userEvent.type(input(), "x");
    await waitFor(() => expect(options()).toHaveLength(3));
    await userEvent.keyboard("{ArrowDown}");
    expect(options()[1]).toHaveAttribute("aria-selected", "true");
    expect(input()).toHaveAttribute("aria-activedescendant", options()[1]?.id);
    await userEvent.keyboard("{ArrowDown}");
    expect((preview() as HTMLElement).style.top).toBe(`${600 * 0.6}px`);
    await userEvent.keyboard("{ArrowDown}");
    expect(options()[0]).toHaveAttribute("aria-selected", "true");
    await userEvent.keyboard("{ArrowUp}");
    expect(options()[2]).toHaveAttribute("aria-selected", "true");
    expect(input()).toHaveFocus();
  });

  it("selects with Tab and Shift+Tab as well, and with a click", async () => {
    setup(mixed());
    await userEvent.type(input(), "x");
    await waitFor(() => expect(options()).toHaveLength(3));
    await userEvent.tab();
    expect(options()[1]).toHaveAttribute("aria-selected", "true");
    await userEvent.tab({ shift: true });
    expect(options()[0]).toHaveAttribute("aria-selected", "true");
    await userEvent.click(options()[2] as HTMLElement);
    expect(options()[2]).toHaveAttribute("aria-selected", "true");
    expect(input()).toHaveFocus();
  });

  it("leaves the arrows alone when there is nothing to choose", async () => {
    setup([reading("A")]);
    await userEvent.type(input(), "x");
    await waitFor(() => expect(preview()).not.toBeNull());
    expect(fireEvent.keyDown(input(), { key: "ArrowDown" })).toBe(true);
  });

  it("adds the selected reading, with the plugin and plan fields of a plugin's", async () => {
    const { quickAdd } = setup(mixed());
    await userEvent.type(input(), "/sample review");
    await waitFor(() => expect(options()).toHaveLength(3));
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(quickAdd).toHaveBeenCalledTimes(1));
    expect(quickAdd).toHaveBeenLastCalledWith(
      expect.objectContaining({ plugin: "sample", plan: [{ key: "effort", value: { number: 5 } }], summary: "Sample task: Review" }),
    );

    await userEvent.type(input(), "/sample review");
    await waitFor(() => expect(options()).toHaveLength(3));
    await userEvent.keyboard("{ArrowDown}{Enter}");
    await waitFor(() => expect(quickAdd).toHaveBeenCalledTimes(2));
    expect(quickAdd.mock.calls[1]?.[0]).toMatchObject({ title: "Review" });
    expect(quickAdd.mock.calls[1]?.[0]).not.toHaveProperty("plugin");
  });
});

describe("Enter", () => {
  it("adds the current reading, clears, reloads and moves to its day", async () => {
    const { api, quickAdd } = setup([reading("A"), reading("Later", { date: "2026-10-22" })]);
    await userEvent.type(input(), "x");
    await waitFor(() => expect(preview()).not.toBeNull());
    await userEvent.tab();
    await waitFor(() => expect(api.occurrenceCalls).toHaveLength(1));
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(quickAdd).toHaveBeenCalledExactlyOnceWith(reading("Later", { date: "2026-10-22" })));
    await waitFor(() => expect(input()).toHaveValue(""));
    expect(preview()).toBeNull();
    expect(heading()).toBe("Oct 19 – 25, 2026");
    await waitFor(() => expect(api.occurrenceCalls.at(-1)).toEqual({ from: "2026-10-19", to: "2026-10-26" }));
  });

  it("reloads the visible range when the item lands in the same week", async () => {
    const { api, quickAdd } = setup([reading("A")]);
    await userEvent.type(input(), "x");
    await waitFor(() => expect(preview()).not.toBeNull());
    await waitFor(() => expect(api.occurrenceCalls).toHaveLength(1));
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(quickAdd).toHaveBeenCalledOnce());
    await waitFor(() => expect(api.occurrenceCalls).toHaveLength(2));
    await tick();
    expect(api.occurrenceCalls).toHaveLength(2); // the initial load and exactly one reload
    expect(heading()).toBe("Oct 12 – 18, 2026");
  });

  it("adds what is on screen when Enter follows typing immediately", async () => {
    const { quickAdd } = setup([reading("Fast")]);
    await userEvent.type(input(), "fast{Enter}");
    await waitFor(() => expect(quickAdd).toHaveBeenCalledExactlyOnceWith(reading("Fast")));
  });

  it("shows an error inline and keeps the text when adding fails", async () => {
    const failing = vi.fn(async () => {
      throw new ApiError("invalid", "duration must be positive");
    });
    setup([reading("A")], { overrides: { quickAdd: failing } });
    await userEvent.type(input(), "x");
    await waitFor(() => expect(preview()).not.toBeNull());
    await userEvent.keyboard("{Enter}");
    expect(await screen.findByRole("alert")).toHaveTextContent("duration must be positive");
    expect(input()).toHaveValue("x");
    expect(failing).toHaveBeenCalledOnce();
    expect(screen.getByRole("main")).toBeInTheDocument();
  });

  it("shows a parse error inline", async () => {
    setup([], {
      overrides: {
        parseReadings: async () => {
          throw new ApiError("internal", "parser unavailable");
        },
      },
    });
    await userEvent.type(input(), "x");
    expect(await screen.findByRole("alert")).toHaveTextContent("parser unavailable");
    expect(preview()).toBeNull();
  });
});

describe("Escape", () => {
  it("clears the line and leaves the field", async () => {
    setup([reading("A")]);
    await userEvent.type(input(), "gym");
    await waitFor(() => expect(preview()).not.toBeNull());
    await userEvent.keyboard("{Escape}");
    expect(input()).toHaveValue("");
    expect(input()).not.toHaveFocus();
    expect(preview()).toBeNull();
  });
});

describe("shortcut", () => {
  it("focuses the field from the keyboard", () => {
    setup([]);
    fireEvent.keyDown(document.body, { key: "/" });
    expect(input()).toHaveFocus();
  });
});
