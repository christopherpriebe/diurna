/**
 * The slash command line (D65, M6-03): the command list, the type chip and
 * picker, the habit hint, the `/todo` summary and commit, and the refetch of
 * the commands when the plugins change.
 */
import { fireEvent, screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { PARSE_DEBOUNCE_MS } from "./state/quickAdd";
import { tick } from "./test/async";
import type { QuickReading, SlashCommand } from "./lib/api";
import { createFakeApi, emptyPluginsUpdate } from "./test/fakeApi";
import { makePlugin } from "./test/fixtures";
import { pushedEvents } from "./test/pluginEvents";
import { renderApp } from "./test/renderApp";
import { COMMANDS } from "./test/slashFixtures";
import { emptyGroups } from "./test/todoFixtures";

const reading = (title: string, extra: Partial<QuickReading> = {}): QuickReading => ({
  type_id: "core/event",
  title,
  date: "2026-10-13",
  start_min: 18 * 60,
  dur_min: 60,
  ...extra,
});

const night = reading("Sleep", { type_id: "core-sleep/night", date: "2026-10-12", start_min: 1410, dur_min: 450 });

const input = () => screen.getByRole("combobox", { name: "Quick add" }) as HTMLInputElement;
const options = () => screen.queryAllByRole("option");
const summary = () => document.querySelector(".cmdline-summary");
const chip = () => screen.getByRole("button", { name: /^Type: / });

/** Render with a fake whose parse always answers `readings`, and whose slash commands are `commands`. */
function setup(readings: QuickReading[], overrides: Parameters<typeof createFakeApi>[0] = {}, commands: SlashCommand[] = COMMANDS) {
  const parseReadings = vi.fn(async (_text: string, _date: string) => readings);
  const quickAdd = vi.fn(async (_reading: QuickReading) => ({ id: "new-id", warnings: [] as string[], undo_step: null }));
  const slashCommands = vi.fn(async () => commands);
  const api = createFakeApi({ ...overrides, overrides: { parseReadings, quickAdd, slashCommands, ...overrides.overrides } });
  return { ...renderApp({ api }), parseReadings, quickAdd, slashCommands };
}

describe("the command list", () => {
  it("opens when the line starts with a slash and lists every command with its colour, description and plugin", async () => {
    setup([]);
    await userEvent.type(input(), "/");
    const list = await screen.findByRole("listbox", { name: "Commands" });
    const rows = within(list).getAllByRole("option");
    expect(rows.map((r) => r.querySelector(".cmdline-cmd-name")?.textContent)).toEqual(["/event", "/block", "/todo", "/sleep", "/run"]);
    // A type command says its label; only /todo needs a description.
    expect(rows[3]).toHaveTextContent("/sleepSleep");
    expect(rows[3]).not.toHaveTextContent("New");
    expect(rows[3]).toHaveTextContent("core-sleep");
    expect(rows[3]?.querySelector<HTMLElement>(".type-dot")?.style.background).toBe("rgb(90, 72, 196)");
    // A built-in has no plugin to name.
    expect(rows[0]).not.toHaveTextContent("core");
    expect(rows[2]).toHaveTextContent("Add a todo: due fri !high 45m");
    // The combobox pattern of the readings list is kept.
    expect(input()).toHaveAttribute("aria-expanded", "true");
    expect(input()).toHaveAttribute("aria-controls", list.id);
    expect(input()).toHaveAttribute("aria-activedescendant", rows[0]?.id);
    expect(rows.map((r) => r.getAttribute("aria-selected"))).toEqual(["true", "false", "false", "false", "false"]);
    expect(document.querySelector(".cmdline-hints")).toHaveTextContent("Tab↵complete");
  });

  it("names the plugin by its display name on the right", async () => {
    const pluginState = async () => emptyPluginsUpdate({ plugins: [makePlugin("core-sleep", "Sleep tracker"), makePlugin("running", "Running")] });
    setup([], { overrides: { pluginState } });
    await userEvent.type(input(), "/");
    await waitFor(() => expect(options()).toHaveLength(5));
    await waitFor(() => expect(options()[3]?.querySelector(".cmdline-alt-plugin")).toHaveTextContent("Sleep tracker"));
    expect(options()[4]?.querySelector(".cmdline-alt-plugin")).toHaveTextContent("Running");
  });

  it("filters by prefix on names and aliases", async () => {
    setup([]);
    await userEvent.type(input(), "/s");
    await waitFor(() => expect(options()).toHaveLength(1));
    expect(options()[0]).toHaveTextContent("/sleep");
    await userEvent.clear(input());
    await userEvent.type(input(), "/nig");
    await waitFor(() => expect(options()).toHaveLength(1));
    expect(options()[0]).toHaveTextContent("/sleep");
    await userEvent.clear(input());
    await userEvent.type(input(), "/tas");
    await waitFor(() => expect(options()[0]).toHaveTextContent("/block"));
    // Upper case counts as lower case, as the backend reads the token.
    await userEvent.clear(input());
    await userEvent.type(input(), "/RU");
    await waitFor(() => expect(options()).toHaveLength(1));
    expect(options()[0]).toHaveTextContent("/run");
  });

  it("shows no command list for a name nothing starts with, and reads the line as usual", async () => {
    setup([reading("Slep", { warnings: ["No command /slep; added as an event"] })]);
    await userEvent.type(input(), "/slep");
    await waitFor(() => expect(document.querySelector(".cmdline-warning")).toHaveTextContent("No command /slep; added as an event"));
    expect(screen.queryByRole("listbox")).toBeNull();
  });

  it("completes with Tab to the name and a space, and adds nothing", async () => {
    const { quickAdd } = setup([night]);
    await userEvent.type(input(), "/sl");
    await waitFor(() => expect(options()).toHaveLength(1));
    await userEvent.tab();
    expect(input()).toHaveValue("/sleep ");
    expect(input()).toHaveFocus();
    expect(input().selectionStart).toBe(7);
    expect(screen.queryByRole("listbox", { name: "Commands" })).toBeNull();
    await tick(PARSE_DEBOUNCE_MS * 2);
    expect(quickAdd).not.toHaveBeenCalled();
  });

  it("completes with Enter the same way and adds nothing", async () => {
    const { quickAdd } = setup([night]);
    await userEvent.type(input(), "/ru{Enter}");
    expect(input()).toHaveValue("/run ");
    await tick(PARSE_DEBOUNCE_MS * 2);
    expect(quickAdd).not.toHaveBeenCalled();
    // Now the argument is being typed: Enter adds.
    await userEvent.type(input(), "5k{Enter}");
    await waitFor(() => expect(quickAdd).toHaveBeenCalledTimes(1));
  });

  it("completes a click on a row, keeping the text after the token", async () => {
    setup([]);
    await userEvent.type(input(), "/ 11pm");
    // The caret is past the token: no list. Put it back into the token.
    expect(screen.queryByRole("listbox", { name: "Commands" })).toBeNull();
    input().setSelectionRange(1, 1);
    fireEvent.keyUp(input(), { key: "ArrowLeft" });
    const row = await screen.findByRole("option", { name: /\/sleep/ });
    await userEvent.click(row);
    expect(input()).toHaveValue("/sleep 11pm");
  });

  it("adds on Enter when the caret is not at the end of the command token, and never rewrites a typed command", async () => {
    const { quickAdd } = setup([night]);
    await userEvent.type(input(), "/sleep 11pm");
    await waitFor(() => expect(summary()).toHaveTextContent("Sleep ▾"));
    // Home, then one step right: the caret is inside the complete token.
    await userEvent.keyboard("{Home}{ArrowRight}");
    expect(screen.queryByRole("listbox", { name: "Commands" })).toBeNull();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(quickAdd).toHaveBeenCalledTimes(1));
    expect(quickAdd).toHaveBeenCalledWith(night);
  });

  it("adds on Enter with the caret at the very start of the line", async () => {
    const { quickAdd } = setup([night]);
    await userEvent.type(input(), "/sleep 11pm");
    await waitFor(() => expect(summary()).toHaveTextContent("Sleep ▾"));
    await userEvent.keyboard("{Home}");
    expect(screen.queryByRole("listbox", { name: "Commands" })).toBeNull();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(quickAdd).toHaveBeenCalledTimes(1));
    expect(input()).toHaveValue("");
  });

  it("keeps the summary and warning live regions mounted while the list is open, and empty", async () => {
    setup([reading("Slep", { warnings: ["No command /slep; added as an event"] })]);
    await userEvent.type(input(), "/s");
    await waitFor(() => expect(options()).toHaveLength(1));
    expect(summary()).toBeInTheDocument();
    expect(summary()).toHaveAttribute("aria-live", "off");
    expect(summary()).toBeEmptyDOMElement();
    const warning = document.querySelector(".cmdline-warning");
    expect(warning).toBeInTheDocument();
    expect(warning).toHaveAttribute("hidden");
    expect(warning).toBeEmptyDOMElement();
    // Once the list is gone the regions speak again.
    await userEvent.type(input(), "lep 11pm");
    await waitFor(() => expect(summary()).toHaveAttribute("aria-live", "polite"));
  });

  it("moves with the arrows, wrapping, and completes the selected command", async () => {
    setup([]);
    await userEvent.type(input(), "/");
    await waitFor(() => expect(options()).toHaveLength(5));
    await userEvent.keyboard("{ArrowDown}");
    expect(options()[1]).toHaveAttribute("aria-selected", "true");
    expect(input()).toHaveAttribute("aria-activedescendant", options()[1]?.id);
    await userEvent.keyboard("{ArrowUp}{ArrowUp}");
    expect(options()[4]).toHaveAttribute("aria-selected", "true");
    await userEvent.keyboard("{ArrowUp}{ArrowUp}{Enter}");
    expect(input()).toHaveValue("/todo ");
  });

  it("goes back to the top when the prefix changes", async () => {
    setup([]);
    await userEvent.type(input(), "/");
    await waitFor(() => expect(options()).toHaveLength(5));
    await userEvent.keyboard("{ArrowDown}{ArrowDown}");
    await userEvent.keyboard("{Backspace}/");
    expect(options()[0]).toHaveAttribute("aria-selected", "true");
  });

  it("closes with the first Escape and clears the line with the second", async () => {
    setup([]);
    await userEvent.type(input(), "/s");
    await waitFor(() => expect(options()).toHaveLength(1));
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(input()).toHaveValue("/s");
    expect(input()).toHaveFocus();
    expect(input()).toHaveAttribute("aria-expanded", "false");
    await userEvent.keyboard("{Escape}");
    expect(input()).toHaveValue("");
    expect(input()).not.toHaveFocus();
  });

  it("opens again when the text changes after Escape", async () => {
    setup([]);
    await userEvent.type(input(), "/s");
    await waitFor(() => expect(options()).toHaveLength(1));
    await userEvent.keyboard("{Escape}");
    await userEvent.keyboard("l");
    await waitFor(() => expect(options()).toHaveLength(1));
  });

  it("opens again for the same text typed after Escape twice", async () => {
    setup([]);
    await userEvent.type(input(), "/s");
    await waitFor(() => expect(options()).toHaveLength(1));
    await userEvent.keyboard("{Escape}{Escape}");
    expect(input()).toHaveValue("");
    input().focus();
    await userEvent.keyboard("/s");
    expect(input()).toHaveValue("/s");
    await waitFor(() => expect(options()).toHaveLength(1));
  });

  it("opens again when Backspace and the same letter bring back the text it was closed on", async () => {
    setup([]);
    await userEvent.type(input(), "/s");
    await waitFor(() => expect(options()).toHaveLength(1));
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("listbox")).toBeNull();
    await userEvent.keyboard("{Backspace}s");
    expect(input()).toHaveValue("/s");
    await waitFor(() => expect(options()).toHaveLength(1));
  });

  it("gives the readings back after the space", async () => {
    const readings = [night, reading("Sleep", { type_id: "core-sleep/night", start_min: 600 })];
    setup(readings);
    await userEvent.type(input(), "/sleep");
    await waitFor(() => expect(screen.getByRole("listbox", { name: "Commands" })).toBeInTheDocument());
    await userEvent.type(input(), " 11pm");
    expect(screen.queryByRole("listbox", { name: "Commands" })).toBeNull();
    const list = await screen.findByRole("listbox", { name: "Readings" });
    expect(within(list).getAllByRole("option")).toHaveLength(2);
    // Tab steps through the readings now and does not complete anything.
    await userEvent.tab();
    expect(input()).toHaveValue("/sleep 11pm");
  });

  it("is not offered when the caret is in the argument, nor for a later slash", async () => {
    setup([reading("Gym")]);
    await userEvent.type(input(), "gym /s");
    expect(screen.queryByRole("listbox")).toBeNull();
  });

  it("stays off until the commands are read", async () => {
    setup([], {}, []);
    await userEvent.type(input(), "/");
    await tick();
    expect(screen.queryByRole("listbox")).toBeNull();
  });
});

describe("the slash key", () => {
  it("focuses the line from the keyboard without typing a slash, and a slash typed there opens the list", async () => {
    setup([]);
    // The shortcut swallows its keypress (the event is default-prevented), so no slash lands in the field.
    expect(fireEvent.keyDown(document.body, { key: "/" })).toBe(false);
    expect(input()).toHaveFocus();
    expect(input()).toHaveValue("");
    expect(screen.queryByRole("listbox")).toBeNull();
    // The shortcut's own keypress was swallowed; this one is typed.
    await userEvent.keyboard("/");
    expect(input()).toHaveValue("/");
    expect(await screen.findByRole("listbox", { name: "Commands" })).toBeInTheDocument();
  });
});

describe("the empty line", () => {
  it("says to type a slash for commands while it has focus", async () => {
    setup([]);
    const hints = () => document.querySelector(".cmdline-hints");
    expect(hints()).not.toHaveTextContent("Type / for commands");
    input().focus();
    await waitFor(() => expect(hints()).toHaveTextContent("Type / for commands"));
    expect(hints()).toHaveTextContent("/add");
    expect(hints()).toHaveTextContent("⌘Kcommands");
  });
});

describe("the type chip", () => {
  it("starts the summary with the type, its colour dot and a caret", async () => {
    setup([night]);
    await userEvent.type(input(), "/sleep 11:30pm 7am");
    await waitFor(() => expect(summary()).toHaveTextContent("Sleep ▾ · Mon 12 · 11:30pm–7am (Tue)"));
    expect(chip()).toHaveAccessibleName("Type: Sleep");
    expect(chip()).toHaveAttribute("aria-haspopup", "listbox");
    expect(chip()).toHaveAttribute("aria-expanded", "false");
    expect(chip().querySelector<HTMLElement>(".type-dot")?.style.background).toBe("rgb(90, 72, 196)");
  });

  it("opens the type picker with a click: every type, plus Todo, the current one selected", async () => {
    setup([night]);
    await userEvent.type(input(), "/sleep 11:30pm 7am");
    await waitFor(() => expect(summary()).toHaveTextContent("Sleep ▾"));
    await userEvent.click(chip());
    const picker = await screen.findByRole("listbox", { name: "Item type" });
    expect(picker).toHaveFocus();
    const rows = within(picker).getAllByRole("option");
    expect(rows.map((r) => r.textContent)).toEqual(["Event/event", "Task block/block", "Todo/todo", "Sleep/sleep", "Run/run"]);
    expect(rows.map((r) => r.getAttribute("aria-selected"))).toEqual(["false", "false", "false", "true", "false"]);
    expect(rows[4]?.querySelector<HTMLElement>(".type-dot")?.style.background).toBe("rgb(12, 143, 110)");
    expect(chip()).toHaveAttribute("aria-expanded", "true");
    expect(input()).toHaveAttribute("aria-expanded", "false");
  });

  it("rewrites the first token to the chosen type's name and parses again", async () => {
    const { parseReadings } = setup([night]);
    await userEvent.type(input(), "/sleep 11:30pm 7am");
    await waitFor(() => expect(summary()).toHaveTextContent("Sleep ▾"));
    await userEvent.click(chip());
    await userEvent.click(within(await screen.findByRole("listbox", { name: "Item type" })).getByRole("option", { name: /^Run/ }));
    expect(input()).toHaveValue("/run 11:30pm 7am");
    expect(input()).toHaveFocus();
    expect(screen.queryByRole("listbox", { name: "Item type" })).toBeNull();
    await waitFor(() => expect(parseReadings).toHaveBeenLastCalledWith("/run 11:30pm 7am", "2026-10-14"));
  });

  it("puts a command in front of a plain line", async () => {
    const { parseReadings } = setup([reading("Gym")]);
    await userEvent.type(input(), "gym tue 6pm");
    await waitFor(() => expect(summary()).toHaveTextContent("Event ▾ · Gym"));
    await userEvent.click(chip());
    await userEvent.click(await screen.findByRole("option", { name: /^Task block/ }));
    expect(input()).toHaveValue("/block gym tue 6pm");
    await waitFor(() => expect(parseReadings).toHaveBeenLastCalledWith("/block gym tue 6pm", "2026-10-14"));
  });

  it("removes the token when Event is chosen", async () => {
    setup([night]);
    await userEvent.type(input(), "/sleep 11:30pm 7am");
    await waitFor(() => expect(summary()).toHaveTextContent("Sleep ▾"));
    await userEvent.click(chip());
    await userEvent.click(await screen.findByRole("option", { name: /^Event/ }));
    expect(input()).toHaveValue("11:30pm 7am");
  });

  it("keeps /event in front of a title that starts with a slash", async () => {
    setup([night]);
    await userEvent.type(input(), "/sleep /run notes");
    await waitFor(() => expect(summary()).toHaveTextContent("Sleep ▾"));
    await userEvent.click(chip());
    await userEvent.click(await screen.findByRole("option", { name: /^Event/ }));
    expect(input()).toHaveValue("/event /run notes");
  });

  it("turns a line into a todo", async () => {
    setup([night]);
    await userEvent.type(input(), "/sleep report due fri");
    await waitFor(() => expect(summary()).toHaveTextContent("Sleep ▾"));
    await userEvent.click(chip());
    await userEvent.click(await screen.findByRole("option", { name: /^Todo/ }));
    expect(input()).toHaveValue("/todo report due fri");
  });

  it("opens with Alt+ArrowDown in the field, moves with the arrows and picks with Enter", async () => {
    const { parseReadings } = setup([night]);
    await userEvent.type(input(), "/sleep 11:30pm 7am");
    await waitFor(() => expect(summary()).toHaveTextContent("Sleep ▾"));
    await userEvent.keyboard("{Alt>}{ArrowDown}{/Alt}");
    const picker = await screen.findByRole("listbox", { name: "Item type" });
    expect(picker).toHaveFocus();
    // Opens on the current type.
    expect(picker).toHaveAttribute("aria-activedescendant", within(picker).getByRole("option", { name: /^Sleep/ }).id);
    await userEvent.keyboard("{ArrowDown}{Enter}");
    expect(input()).toHaveValue("/run 11:30pm 7am");
    expect(input()).toHaveFocus();
    await waitFor(() => expect(parseReadings).toHaveBeenLastCalledWith("/run 11:30pm 7am", "2026-10-14"));
  });

  it("points the chip at the picker it opened, and gives focus back to the field when the chip closes it", async () => {
    setup([night]);
    await userEvent.type(input(), "/sleep 11pm");
    await waitFor(() => expect(summary()).toHaveTextContent("Sleep ▾"));
    expect(chip()).not.toHaveAttribute("aria-controls");
    await userEvent.click(chip());
    const picker = await screen.findByRole("listbox", { name: "Item type" });
    expect(chip()).toHaveAttribute("aria-controls", picker.id);
    await userEvent.click(chip());
    expect(screen.queryByRole("listbox", { name: "Item type" })).toBeNull();
    expect(input()).toHaveFocus();
    expect(chip()).not.toHaveAttribute("aria-controls");
  });

  it("swallows plain keys so the page's shortcuts do not fire under the picker, and jumps to a type by its first letter", async () => {
    setup([night]);
    await userEvent.type(input(), "/sleep 11pm");
    await waitFor(() => expect(summary()).toHaveTextContent("Sleep ▾"));
    await userEvent.keyboard("{Alt>}{ArrowDown}{/Alt}");
    const picker = await screen.findByRole("listbox", { name: "Item type" });
    const active = () => picker.getAttribute("aria-activedescendant");
    const row = (name: RegExp) => within(picker).getByRole("option", { name }).id;
    // `d` is the Day view's shortcut, `w` Week's, `/` the command line's: none acts.
    await userEvent.keyboard("d");
    expect(screen.getByRole("radio", { name: "Week" })).toBeChecked();
    await userEvent.keyboard("m");
    expect(screen.getByRole("radio", { name: "Week" })).toBeChecked();
    await userEvent.keyboard("/");
    expect(input()).toHaveValue("/sleep 11pm");
    // A letter that starts a label jumps to it; a letter that starts none stays where it is.
    await userEvent.keyboard("r");
    expect(active()).toBe(row(/^Run/));
    await userEvent.keyboard("e");
    expect(active()).toBe(row(/^Event/));
    await userEvent.keyboard("x");
    expect(active()).toBe(row(/^Event/));
    await userEvent.keyboard("T");
    expect(active()).toBe(row(/^Task block/));
    await userEvent.keyboard("t");
    expect(active()).toBe(row(/^Todo/));
  });

  it("opens with Alt+ArrowDown on an empty line, to start one with a type", async () => {
    setup([]);
    input().focus();
    await userEvent.keyboard("{Alt>}{ArrowDown}{/Alt}");
    const picker = await screen.findByRole("listbox", { name: "Item type" });
    await userEvent.keyboard("{End}{Enter}");
    expect(input()).toHaveValue("/run ");
    expect(picker).not.toBeInTheDocument();
  });

  it("closes with Escape, back to the field and without touching the line", async () => {
    setup([night]);
    await userEvent.type(input(), "/sleep 11pm");
    await waitFor(() => expect(summary()).toHaveTextContent("Sleep ▾"));
    await userEvent.keyboard("{Alt>}{ArrowDown}{/Alt}");
    await screen.findByRole("listbox", { name: "Item type" });
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("listbox", { name: "Item type" })).toBeNull();
    expect(input()).toHaveFocus();
    expect(input()).toHaveValue("/sleep 11pm");
  });

  it("closes when the chip is clicked again or the focus goes elsewhere", async () => {
    setup([night]);
    await userEvent.type(input(), "/sleep 11pm");
    await waitFor(() => expect(summary()).toHaveTextContent("Sleep ▾"));
    await userEvent.click(chip());
    await screen.findByRole("listbox", { name: "Item type" });
    await userEvent.click(chip());
    expect(screen.queryByRole("listbox", { name: "Item type" })).toBeNull();
    await userEvent.click(chip());
    await screen.findByRole("listbox", { name: "Item type" });
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    expect(screen.queryByRole("listbox", { name: "Item type" })).toBeNull();
  });

  it("does nothing before the commands are read", async () => {
    setup([reading("Gym")], {}, []);
    await userEvent.type(input(), "gym");
    await waitFor(() => expect(summary()).toHaveTextContent("Event ▾ · Gym"));
    await userEvent.click(chip());
    expect(screen.queryByRole("listbox")).toBeNull();
  });
});

describe("the habit hint", () => {
  const hint = () => document.querySelector(".cmdline-habit");

  it("says what the slash form would make, quietly: not a reading, not a warning", async () => {
    const { quickAdd } = setup([reading("Sleep", { start_min: 1380 })]);
    await userEvent.type(input(), "sleep 11pm 7am");
    await waitFor(() => expect(hint()).toHaveTextContent("/sleep makes it a Sleep"));
    expect(hint()).not.toHaveAttribute("role");
    expect(hint()).not.toHaveAttribute("aria-live");
    expect(document.querySelector(".cmdline-warning")).toBeEmptyDOMElement();
    expect(screen.queryByRole("listbox")).toBeNull();
    // Enter still adds the event the line reads as.
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(quickAdd).toHaveBeenCalledWith(expect.objectContaining({ type_id: "core/event" })));
  });

  it("knows the other commands' names, and the block alias", async () => {
    setup([reading("Task")]);
    await userEvent.type(input(), "task essay");
    await waitFor(() => expect(hint()).toHaveTextContent("/block makes it a Task block"));
    await userEvent.clear(input());
    await userEvent.type(input(), "run, errands");
    await waitFor(() => expect(hint()).toHaveTextContent("/run makes it a Run"));
    await userEvent.clear(input());
    await userEvent.type(input(), "todo call mum");
    await waitFor(() => expect(hint()).toHaveTextContent("/todo adds it as a todo"));
  });

  it("is not shown for other words, the event word, or a line that has a command", async () => {
    setup([reading("Gym")]);
    await userEvent.type(input(), "gym sleep 6pm");
    await waitFor(() => expect(summary()).toHaveTextContent("Gym"));
    expect(hint()).toBeNull();
    await userEvent.clear(input());
    await userEvent.type(input(), "event standup");
    await waitFor(() => expect(summary()).toHaveTextContent("Gym"));
    expect(hint()).toBeNull();
    await userEvent.clear(input());
    await userEvent.type(input(), "/sleep 11pm");
    await waitFor(() => expect(summary()).toHaveTextContent("Gym"));
    expect(hint()).toBeNull();
  });
});

describe("/todo", () => {
  const todo = reading("Draft report due fri !high 45m", {
    type_id: "",
    date: "2026-10-14",
    start_min: 0,
    dur_min: 0,
    todo: { text: "Draft report", due: "2026-10-16", priority: "high", estimate_min: 45 },
  });

  it("shows the todo chip and the fields the line gave, and draws nothing on the grid", async () => {
    setup([todo]);
    await userEvent.type(input(), "/todo Draft report due fri !high 45m");
    await waitFor(() => expect(summary()).toHaveTextContent("Todo ▾ · Draft report · due Fri 16 · high priority · 45m"));
    expect(chip()).toHaveAccessibleName("Type: Todo");
    expect(chip().querySelector(".type-dot")).toBeNull();
    expect(document.querySelector('[data-testid="quick-preview"]')).toBeNull();
  });

  it("offers Undo for the step the add recorded", async () => {
    const quickAdd = vi.fn(async (_reading: QuickReading) => ({ id: "t1", warnings: [] as string[], undo_step: 9 }));
    const undoStep = vi.fn(async (step: number) => ({ id: step, label: "Add todo" }));
    setup([todo], { overrides: { quickAdd, undoStep } });
    await userEvent.type(input(), "/todo Draft report due fri !high 45m");
    await waitFor(() => expect(summary()).toHaveTextContent("Draft report"));
    await userEvent.keyboard("{Enter}");
    const toast = (await screen.findByText("Added to the inbox: Draft report")).closest(".toast") as HTMLElement;
    await userEvent.click(within(toast).getByRole("button", { name: /^Undo:/ }));
    expect(await screen.findByText("Undid: Add todo")).toBeInTheDocument();
    expect(undoStep).toHaveBeenCalledExactlyOnceWith(9);
  });

  it("adds the todo on Enter, tells the warnings and reloads the todos", async () => {
    const todoGroups = vi.fn(async () => emptyGroups());
    const warned = { ...todo, warnings: ["+todos only opens a task block; it is a word of the todo here"] };
    const quickAdd = vi.fn(async (_reading: QuickReading) => ({ id: "t1", warnings: ["Not a date: due someday"], undo_step: null }));
    const { api } = setup([warned], { overrides: { todoGroups, quickAdd } });
    await userEvent.type(input(), "/todo Draft report due fri !high 45m +todos");
    await waitFor(() => expect(document.querySelector(".cmdline-warning")).toHaveTextContent("+todos only opens a task block"));
    const loads = todoGroups.mock.calls.length;
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(quickAdd).toHaveBeenCalledExactlyOnceWith(warned));
    await waitFor(() => expect(todoGroups.mock.calls.length).toBeGreaterThan(loads));
    expect(await screen.findByText("Not a date: due someday")).toBeInTheDocument();
    expect(screen.getByText("Added to the inbox: Draft report")).toBeInTheDocument();
    // The add recorded no step (`undo_step` null): a plain toast, no Undo.
    expect(screen.queryByRole("button", { name: /^Undo:/ })).toBeNull();
    expect(input()).toHaveValue("");
    // Only a todo was added: the calendar is not moved to a day.
    expect(api.occurrenceCalls).toHaveLength(1);
    expect(screen.queryByRole("complementary", { name: "Item details" })).toBeNull();
  });
});

describe("the commands follow the plugins", () => {
  const withPlugins = (revision: number, plugins: ReturnType<typeof makePlugin>[]) => emptyPluginsUpdate({ revision, plugins });

  it("reads them at start and again when a plugin is switched off, paused, healed or installed", async () => {
    const source = pushedEvents();
    const slashCommands = vi.fn(async () => COMMANDS);
    renderApp({ api: createFakeApi({ overrides: { slashCommands } }), pluginEvents: source.events });
    await waitFor(() => expect(slashCommands).toHaveBeenCalledTimes(1));
    const running = makePlugin("running", "Running");
    const emit = async (update: ReturnType<typeof withPlugins>, calls: number) => {
      source.emit(update);
      await waitFor(() => expect(slashCommands).toHaveBeenCalledTimes(calls));
    };
    // Installed.
    await emit(withPlugins(1, [running]), 2);
    // Switched off.
    await emit(withPlugins(2, [{ ...running, enabled: false }]), 3);
    // On again, then paused: a pause does not bump the plugin epoch, only the list says so.
    await emit(withPlugins(3, [running]), 4);
    await emit(withPlugins(4, [{ ...running, health: { state: "paused", error: "out of fuel", consecutive_failures: 3 } }]), 5);
    // Healed.
    await emit(withPlugins(5, [running]), 6);
    // An upgrade in place: a new version, a renamed type, a parser added.
    await emit(withPlugins(6, [{ ...running, version: "0.2.0" }]), 7);
    const type = (label: string) => ({ id: "running/run", label, color: "#000", layer: "block" as const, default_minutes: 45, fields: [] });
    const provides = (label: string) => ({ ...running.provides, item_types: [type(label)] });
    await emit(withPlugins(7, [{ ...running, version: "0.2.0", provides: provides("Run") }]), 8);
    await emit(withPlugins(8, [{ ...running, version: "0.2.0", provides: provides("Jog") }]), 9);
    await emit(withPlugins(9, [{ ...running, version: "0.2.0", provides: provides("Jog"), hooks: ["parse"] }]), 10);
    // A list that says the same changes nothing, even when other parts of the update differ.
    source.emit(withPlugins(10, [{ ...running, version: "0.2.0", provides: provides("Jog"), hooks: ["parse"], call_micros: 99 }]));
    await tick();
    expect(slashCommands).toHaveBeenCalledTimes(10);
  });

  it("drops the commands of a plugin that was switched off from the list", async () => {
    const source = pushedEvents();
    const running = makePlugin("running", "Running");
    let off = false;
    const slashCommands = vi.fn(async () => (off ? COMMANDS.filter((c) => c.plugin !== "running") : COMMANDS));
    renderApp({ api: createFakeApi({ overrides: { slashCommands } }), pluginEvents: source.events });
    await userEvent.type(input(), "/ru");
    await waitFor(() => expect(options()).toHaveLength(1));
    source.emit(withPlugins(1, [running]));
    await waitFor(() => expect(slashCommands).toHaveBeenCalledTimes(2));
    off = true;
    source.emit(withPlugins(2, [{ ...running, enabled: false }]));
    await waitFor(() => expect(screen.queryAllByRole("option")).toHaveLength(0));
    expect(input()).toHaveValue("/ru");
  });

  it("keeps the commands it has when a read fails", async () => {
    const source = pushedEvents();
    let fail = false;
    const slashCommands = vi.fn(async () => {
      if (fail) throw new Error("no answer");
      return COMMANDS;
    });
    renderApp({ api: createFakeApi({ overrides: { slashCommands } }), pluginEvents: source.events });
    await waitFor(() => expect(slashCommands).toHaveBeenCalledTimes(1));
    fail = true;
    source.emit(withPlugins(1, [makePlugin("running", "Running")]));
    await waitFor(() => expect(slashCommands).toHaveBeenCalledTimes(2));
    await userEvent.type(input(), "/");
    await waitFor(() => expect(options()).toHaveLength(5));
  });
});

describe("the reserved-command hint", () => {
  const hint = () => document.querySelector(".cmdline-habit");

  it("says where /go goes, beside the core's warning, and Enter still adds the event", async () => {
    const { quickAdd } = setup([reading("fri", { warnings: ["No command /go; added as an event"] })]);
    await userEvent.type(input(), "/go fri");
    await waitFor(() => expect(hint()).toHaveTextContent(/^(⌘|Ctrl\+)K goes to dates and places$/));
    expect(hint()).not.toHaveAttribute("role");
    await waitFor(() => expect(document.querySelector(".cmdline-warning")).toHaveTextContent("No command /go; added as an event"));
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(quickAdd).toHaveBeenCalledTimes(1));
    expect(quickAdd).toHaveBeenCalledWith(expect.objectContaining({ type_id: "core/event", title: "fri" }));
  });

  it("is gone for a plain line", async () => {
    setup([reading("go fri")]);
    await userEvent.type(input(), "go fri");
    await waitFor(() => expect(summary()).toHaveTextContent("go fri"));
    expect(hint()).toBeNull();
  });
});
