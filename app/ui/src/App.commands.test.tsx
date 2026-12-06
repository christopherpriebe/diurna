import { screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ApiError } from "./lib/api";
import { deferred, tick } from "./test/async";
import {
  PREVIEW_WAIT,
  geometry,
  liveSummary,
  openPalette,
  previewOf,
  previewPane,
  resultOf,
  rowSummary,
  running,
  selectRun,
  setupCommands,
  summaryReads,
  typeInPalette,
} from "./test/commandApp";
import { itemHit, page } from "./test/searchHits";
import { box, palette, pressSearch } from "./test/searchApp";

beforeEach(() => {
  Element.prototype.scrollIntoView = vi.fn();
});
afterEach(() => {
  Reflect.deleteProperty(Element.prototype, "scrollIntoView");
});

const option = (name: string | RegExp) => screen.getByRole("option", { name });
const optionNames = () => within(screen.getByRole("dialog", { name: "Search" })).queryAllByRole("option").map((o) => o.getAttribute("aria-label"));

describe("listing the commands", () => {
  it("lists the commands of the plugins under a Commands heading, each with its plugin's name", async () => {
    setupCommands();
    await openPalette();
    const group = screen.getByRole("group", { name: "Commands" });
    expect(within(group).getAllByRole("option").map((o) => o.getAttribute("aria-label"))).toEqual([
      "Running: Plan next week's runs",
      "Running: Add tag",
    ]);
    expect(within(option("Running: Add tag")).getByText("Running")).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("Search titles, notes and todos, or run a command.");
  });

  it("finds a command by its label and its keywords, highlighting the label", async () => {
    setupCommands();
    await openPalette();
    await userEvent.type(box(), "label"); // a keyword of Add tag
    expect(optionNames()).toEqual(["Running: Add tag"]);
    await userEvent.clear(box());
    await userEvent.type(box(), "next");
    expect(optionNames()).toEqual(["Running: Plan next week's runs"]);
    expect(option(/Plan next/).querySelector("mark")).toHaveTextContent("next");
  });

  it("does not say nothing matches while a command does, and says it when nothing does", async () => {
    const { search } = setupCommands();
    await openPalette();
    await userEvent.type(box(), "tag");
    await waitFor(() => expect(search).toHaveBeenCalledWith("tag"));
    await tick();
    expect(screen.queryByText(/Nothing matches/)).toBeNull();
    await userEvent.clear(box());
    await userEvent.type(box(), "zzz");
    expect(await screen.findByText("Nothing matches “zzz”.")).toBeInTheDocument();
  });

  it("offers a command on an item only while an occurrence is selected, and acts on that occurrence", async () => {
    const { previewCommand } = setupCommands();
    await typeInPalette("current");
    expect(optionNames()).toEqual([]);
    await userEvent.keyboard("{Escape}");
    await selectRun();
    await typeInPalette("current");
    expect(optionNames()).toEqual(["Geometry Dash: Make this the current level"]);
    await waitFor(() => expect(previewCommand).toHaveBeenCalledExactlyOnceWith("gd", "current", { item_id: "run1", date: "2026-10-13" }));
  });

  it("gives a command on a day the day in view, and one on nothing no target", async () => {
    const { previewCommand } = setupCommands();
    await openPalette();
    await waitFor(() => expect(previewCommand).toHaveBeenCalledWith("running", "week", { date: "2026-10-14" }));
    await userEvent.keyboard("{ArrowDown}");
    await waitFor(() => expect(previewCommand).toHaveBeenCalledWith("running", "tag", null));
  });

  it("does not list the commands of a plugin that is off or paused", async () => {
    const off = { ...running(), enabled: false };
    const paused = { ...geometry(), health: { state: "paused" as const, error: "out of fuel", consecutive_failures: 3 } };
    const { previewCommand } = setupCommands({ plugins: [off, paused] });
    await pressSearch();
    await userEvent.type(box(), "tag");
    await tick(PREVIEW_WAIT);
    expect(screen.queryAllByRole("option")).toHaveLength(0);
    expect(previewCommand).not.toHaveBeenCalled();
  });

  it("lists the reserved upgrade command only when a search finds it, under its manifest label", async () => {
    setupCommands();
    await openPalette();
    expect(optionNames()).not.toContain("Geometry Dash: Migrate level runs");
    await userEvent.type(box(), "upgrade");
    expect(optionNames()).toEqual(["Geometry Dash: Migrate level runs"]);
  });

  it("lets a typed Enter open the first hit when no command is about it (a keyword is found from its start, not from its inside)", async () => {
    const { runCommand, search } = setupCommands();
    search.mockResolvedValue(page([itemHit("run1", { title: "Easy run", title_match: { start: 0, end: 4 } })]));
    // "uneasy" is a keyword of Add tag: "easy" is inside it, not at its start.
    await typeInPalette("easy");
    await userEvent.keyboard("{Enter}"); // before the hits came: it means the first hit
    expect(await screen.findByRole("complementary", { name: "Item details" })).toBeInTheDocument();
    expect(palette()).toBeNull();
    await tick(PREVIEW_WAIT);
    expect(runCommand).not.toHaveBeenCalled();
  });

  it("opens the first hit on Enter once the hits are there, with no command listed for the text", async () => {
    const { runCommand, search } = setupCommands();
    search.mockResolvedValue(page([itemHit("run1", { title: "Easy run", title_match: { start: 0, end: 4 } })]));
    await typeInPalette("easy");
    await screen.findByRole("option", { name: /Easy run/ });
    expect(optionNames().filter((n) => n?.includes(":"))).toEqual([]);
    await userEvent.keyboard("{Enter}");
    expect(await screen.findByRole("complementary", { name: "Item details" })).toBeInTheDocument();
    expect(runCommand).not.toHaveBeenCalled();
  });

  it("lets a typed Enter on one letter open the first hit, though a label has it", async () => {
    const { runCommand, search } = setupCommands();
    search.mockResolvedValue(page([itemHit("run1", { title: "Easy run", title_match: { start: 0, end: 1 } })]));
    await typeInPalette("a"); // "Add tag" has an "a"
    expect(optionNames().filter((n) => n?.includes(":"))).toEqual([]);
    await userEvent.keyboard("{Enter}");
    expect(await screen.findByRole("complementary", { name: "Item details" })).toBeInTheDocument();
    await tick(PREVIEW_WAIT);
    expect(runCommand).not.toHaveBeenCalled();
  });

  it("does not list a plugin's commands for its name: \"run\" finds the labels with \"runs\" and not Add tag", async () => {
    setupCommands();
    await typeInPalette("run");
    expect(optionNames()).toEqual([
      "Geometry Dash: Migrate level runs",
      "Running: Plan next week's runs",
      "Running settings",
    ]);
    await userEvent.clear(box());
    await userEvent.type(box(), "geometry");
    expect(optionNames()).toEqual(["Geometry Dash settings"]);
  });

  it("prompts for commands and says so in the field only when some are on offer", async () => {
    setupCommands();
    await openPalette();
    expect(box()).toHaveAttribute("placeholder", "Search or run a command");
    expect(screen.getByRole("status")).toHaveTextContent("Search titles, notes and todos, or run a command.");
  });

  it("keeps the combobox pattern: the active descendant is the active command, which the arrows move", async () => {
    setupCommands();
    await openPalette();
    const first = option("Running: Plan next week's runs");
    expect(box()).toHaveAttribute("aria-expanded", "true");
    expect(box()).toHaveAttribute("aria-activedescendant", first.id);
    expect(first).toHaveAttribute("aria-selected", "true");
    await userEvent.keyboard("{ArrowDown}");
    expect(box()).toHaveAttribute("aria-activedescendant", option("Running: Add tag").id);
    await userEvent.keyboard("{ArrowDown}"); // stops at the last
    expect(box()).toHaveAttribute("aria-activedescendant", option("Running: Add tag").id);
    expect(liveSummary()).toHaveAttribute("aria-live", "polite");
    expect(liveSummary()).toHaveAttribute("aria-atomic", "true");
  });
});

describe("the preview", () => {
  it("shows the plugin's summary on the active row, to the right, and reads it from a live region", async () => {
    setupCommands({ preview: async () => previewOf("2 runs · 35 km") });
    await openPalette();
    await summaryReads("2 runs · 35 km");
    expect(rowSummary(option("Running: Plan next week's runs"))).toHaveTextContent("2 runs · 35 km");
    expect(rowSummary(option("Running: Add tag"))).toBeEmptyDOMElement(); // only the active row says what it would do
    expect(box()).toHaveAttribute("aria-describedby", liveSummary().id);
    // The summary is not repeated in the details pane.
    expect(previewPane()).not.toHaveTextContent("2 runs");
  });

  it("shows the detail lines under the list, not as options and not live", async () => {
    setupCommands({ preview: async () => previewOf("2 runs", "t1", ["Sat: long run", "Tue: easy run"]) });
    await openPalette();
    await summaryReads("2 runs");
    const pane = previewPane();
    expect(within(pane).getAllByRole("listitem").map((li) => li.textContent)).toEqual(["Sat: long run", "Tue: easy run"]);
    expect(pane).not.toHaveAttribute("aria-live");
    expect(within(pane).queryAllByRole("option")).toHaveLength(0);
    expect(optionNames()).toHaveLength(2);
  });

  it("asks once for the command the arrows come to rest on, not for each one passed", async () => {
    const { previewCommand } = setupCommands();
    await openPalette();
    await userEvent.keyboard("{ArrowDown}{ArrowUp}{ArrowDown}");
    await summaryReads("Summary of tag");
    expect(previewCommand.mock.calls.map((c) => c[1])).toEqual(["tag"]);
  });

  it("asks again for a command only after the palette was closed (cached while it is open)", async () => {
    const { previewCommand } = setupCommands();
    await openPalette();
    await summaryReads("Summary of week");
    await userEvent.keyboard("{ArrowDown}");
    await summaryReads("Summary of tag");
    await userEvent.keyboard("{ArrowUp}");
    await summaryReads("Summary of week");
    expect(previewCommand).toHaveBeenCalledTimes(2);
    await userEvent.keyboard("{Escape}");
    await openPalette();
    await summaryReads("Summary of week");
    expect(previewCommand).toHaveBeenCalledTimes(3);
  });

  it("ignores an answer for a command that is no longer the active one", async () => {
    const slow = deferred<ReturnType<typeof previewOf>>();
    const { previewCommand } = setupCommands({
      preview: (_p, command) => (command === "week" ? slow.promise : Promise.resolve(previewOf("Tag summary"))),
    });
    await openPalette();
    await waitFor(() => expect(previewCommand).toHaveBeenCalledWith("running", "week", expect.anything()));
    await userEvent.keyboard("{ArrowDown}");
    await summaryReads("Tag summary");
    slow.resolve(previewOf("Week summary"));
    await tick();
    expect(liveSummary()).not.toHaveTextContent("Week summary");
    expect(liveSummary()).toHaveTextContent("Tag summary");
    expect(rowSummary(option("Running: Plan next week's runs"))).toBeEmptyDOMElement();
  });

  it("shows a refusal as the plugin's message in the details, and Enter does not run the command", async () => {
    const { runCommand } = setupCommands({
      preview: async () => {
        throw new ApiError("invalid", "Select a GD session with a level first.");
      },
    });
    await openPalette();
    const note = await within(previewPane()).findByText("Select a GD session with a level first.");
    expect(note).toHaveAttribute("aria-live", "polite");
    expect(note).toHaveAttribute("aria-atomic", "true");
    expect(liveSummary()).toHaveTextContent("");
    await userEvent.keyboard("{Enter}");
    await tick();
    expect(runCommand).not.toHaveBeenCalled();
    expect(palette()).toBeInTheDocument();
  });

  it("shows a failed preview as an error and recovers on the next command", async () => {
    setupCommands({
      preview: async (_p, command) => {
        if (command === "week") throw new ApiError("internal", "plugin `running` failed");
        return previewOf("Tag summary");
      },
    });
    await openPalette();
    expect(await within(previewPane()).findByText("plugin `running` failed")).toHaveClass("palette-preview-error");
    await userEvent.keyboard("{ArrowDown}");
    await summaryReads("Tag summary");
    expect(within(previewPane()).queryByText("plugin `running` failed")).toBeNull();
  });

  it("asks again for a command whose preview failed, instead of keeping the failure", async () => {
    let failures = 1;
    const { previewCommand } = setupCommands({
      preview: async (_p, command) => {
        if (command === "week" && failures-- > 0) throw new ApiError("internal", "flaky");
        return previewOf(`Summary of ${command}`);
      },
    });
    await openPalette();
    await within(previewPane()).findByText("flaky");
    await userEvent.keyboard("{ArrowDown}");
    await summaryReads("Summary of tag");
    await userEvent.keyboard("{ArrowUp}");
    await summaryReads("Summary of week");
    expect(previewCommand.mock.calls.map((c) => c[1])).toEqual(["week", "tag", "week"]);
  });

  it("is empty while a search hit is active", async () => {
    const { search } = setupCommands();
    search.mockResolvedValue(page([itemHit("run1", { title: "Tag along", title_match: { start: 0, end: 3 } })]));
    await typeInPalette("tag");
    await screen.findByRole("option", { name: /Tag along/ });
    await userEvent.keyboard("{ArrowDown}");
    expect(previewPane().textContent).toBe("");
    expect(liveSummary().textContent).toBe("");
  });

  it("shows the hint for Tab only while a command is active", async () => {
    setupCommands();
    await openPalette();
    expect(within(screen.getByRole("dialog", { name: "Search" })).getByText("preview first")).toBeInTheDocument();
    await userEvent.type(box(), "zzz");
    expect(screen.queryByText("preview first")).toBeNull();
  });

  it("moves focus to the details on Tab, and back to the field on Tab again or an arrow", async () => {
    const { previewCommand } = setupCommands({ preview: async () => previewOf("2 runs", "t1", ["Sat: long run"]) });
    await openPalette();
    await userEvent.keyboard("{Tab}");
    await waitFor(() => expect(previewPane()).toHaveFocus());
    expect(previewCommand).toHaveBeenCalledTimes(1);
    expect(previewPane()).toHaveTextContent("Sat: long run");
    await userEvent.keyboard("{Tab}");
    expect(box()).toHaveFocus();
    await userEvent.keyboard("{Tab}");
    await waitFor(() => expect(previewPane()).toHaveFocus());
    await userEvent.keyboard("{ArrowDown}");
    expect(box()).toHaveFocus();
    expect(box()).toHaveAttribute("aria-activedescendant", option("Running: Add tag").id);
  });

  it("keeps focus in the field when the active command changed while Tab waited for the preview", async () => {
    const slow = deferred<ReturnType<typeof previewOf>>();
    const { previewCommand } = setupCommands({
      preview: (_p, command) => (command === "week" ? slow.promise : Promise.resolve(previewOf("Tag summary", "t2", ["Tag line"]))),
    });
    await openPalette();
    await userEvent.keyboard("{Tab}");
    await waitFor(() => expect(previewCommand).toHaveBeenCalledWith("running", "week", expect.anything()));
    await userEvent.keyboard("{ArrowDown}");
    await summaryReads("Tag summary");
    slow.resolve(previewOf("Week summary", "t1", ["Week line"]));
    await tick();
    expect(box()).toHaveFocus();
    expect(previewPane()).toHaveTextContent("Tag line");
  });

  it("sends a typed character from the details back to the field and appends it, but leaves Space to scroll the details", async () => {
    setupCommands({ preview: async () => previewOf("2 runs", "t1", ["Sat: long run"]) });
    await openPalette();
    await userEvent.keyboard("{Tab}");
    await waitFor(() => expect(previewPane()).toHaveFocus());
    await userEvent.keyboard(" ");
    expect(previewPane()).toHaveFocus();
    await userEvent.keyboard("{Control>}x{/Control}");
    expect(previewPane()).toHaveFocus();
    await userEvent.keyboard("t");
    expect(box()).toHaveFocus();
    expect(box()).toHaveValue("t");
    await userEvent.keyboard("ag");
    expect(box()).toHaveValue("tag");
    expect(optionNames()).toEqual(["Running: Add tag"]);
  });

  it("keeps focus in the field on Tab when the preview has no details to read", async () => {
    setupCommands();
    await openPalette();
    await userEvent.keyboard("{Tab}");
    await summaryReads("Summary of week");
    expect(box()).toHaveFocus();
  });

  it("moves focus to a refusal on Tab, so that it can be read again", async () => {
    setupCommands({
      preview: async () => {
        throw new ApiError("invalid", "Nothing selected.");
      },
    });
    await openPalette();
    await userEvent.keyboard("{Tab}");
    await waitFor(() => expect(previewPane()).toHaveFocus());
    expect(previewPane()).toHaveTextContent("Nothing selected.");
  });
});

describe("running a command", () => {
  it("runs the active command with the preview's token, closes the palette and says what ran", async () => {
    const { runCommand } = setupCommands({ preview: async (_p, c) => previewOf(`Summary of ${c}`, "tok-9") });
    await openPalette();
    await userEvent.keyboard("{ArrowDown}");
    await summaryReads("Summary of tag");
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(palette()).toBeNull());
    expect(runCommand).toHaveBeenCalledExactlyOnceWith("running", "tag", null, "tok-9");
    expect(await screen.findByText("Ran: Add tag")).toBeInTheDocument();
  });

  it("runs on a click too, also on a row that is not the active one, without losing the active one's preview", async () => {
    const { runCommand } = setupCommands();
    await openPalette();
    await userEvent.click(option("Running: Add tag"));
    await waitFor(() => expect(runCommand).toHaveBeenCalledWith("running", "tag", null, "t1"));
  });

  it("asks for the preview first when Enter comes before it, then runs with its token", async () => {
    const { runCommand, previewCommand } = setupCommands({ preview: async () => previewOf("S", "fresh") });
    await openPalette();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(runCommand).toHaveBeenCalledExactlyOnceWith("running", "week", { date: "2026-10-14" }, "fresh"));
    expect(previewCommand).toHaveBeenCalledTimes(1);
  });

  it("is one step that ⌘Z undoes, with a toast saying so, after the command was sent", async () => {
    const { undo, runCommand, pluginState } = setupCommands({ undo: async () => ({ label: "Add tag", kind: "x" }) as never });
    await openPalette();
    await userEvent.keyboard("{ArrowDown}{Enter}");
    await screen.findByText("Ran: Add tag");
    const asked = pluginState.mock.calls.length;
    await userEvent.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(undo).toHaveBeenCalledTimes(1));
    expect(await screen.findByText("Undid: Add tag")).toBeInTheDocument();
    expect(runCommand.mock.invocationCallOrder[0]).toBeLessThan(undo.mock.invocationCallOrder[0] as number);
    // An undo brings the plugin state up to date, as a run does.
    await waitFor(() => expect(pluginState.mock.calls.length).toBeGreaterThan(asked));
  });

  it("does not claim a change when the plugin was asked again and answers the same", async () => {
    setupCommands({ run: async () => resultOf("Summary of tag", true), preview: async () => previewOf("Summary of tag") });
    await openPalette();
    await userEvent.keyboard("{ArrowDown}");
    await summaryReads("Summary of tag");
    await userEvent.keyboard("{Enter}");
    expect(await screen.findByText("Ran: Add tag")).toBeInTheDocument();
    expect(screen.queryByText(/Summary of tag/)).toBeNull();
  });

  it("shows the new summary when the plugin was asked again and now answers differently", async () => {
    setupCommands({ run: async () => resultOf("Added Tag 2", true), preview: async () => previewOf("Add Tag 1") });
    await openPalette();
    await userEvent.keyboard("{ArrowDown}");
    await summaryReads("Add Tag 1");
    await userEvent.keyboard("{Enter}");
    expect(await screen.findByText("Ran: Add tag. Now: Added Tag 2")).toBeInTheDocument();
  });

  it("keeps the palette open and shows the message when the run fails, and the next try uses a fresh preview's token", async () => {
    let previews = 0;
    let runs = 0;
    const { runCommand } = setupCommands({
      preview: async (_p, c) => previewOf(`Summary of ${c}`, `t${++previews}`),
      run: async () => {
        if (++runs === 1) throw new ApiError("internal", "edit 1: collection is full");
        return resultOf("done");
      },
    });
    await openPalette();
    await userEvent.keyboard("{ArrowDown}");
    await summaryReads("Summary of tag");
    await userEvent.keyboard("{Enter}");
    expect(await screen.findByRole("alert")).toHaveTextContent("edit 1: collection is full");
    expect(palette()).toBeInTheDocument();
    expect(screen.queryByText(/^Ran:/)).toBeNull();
    expect(runCommand.mock.calls[0]?.[3]).toBe("t1");
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(palette()).toBeNull());
    expect(runCommand).toHaveBeenCalledTimes(2);
    // The failed run dropped the old preview: the plugin was asked again and its token is the one used.
    expect(runCommand.mock.calls[1]?.[3]).toBe("t2");
  });

  it("drops the message of a failed run when the query or the active command changes", async () => {
    setupCommands({
      run: async () => {
        throw new ApiError("internal", "edit 1: collection is full");
      },
    });
    await openPalette();
    await userEvent.keyboard("{ArrowDown}");
    await summaryReads("Summary of tag");
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("alert");
    await userEvent.keyboard("{ArrowUp}");
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("alert");
    await userEvent.type(box(), "x");
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
  });

  it("says it is running, on the dialog and on the row, and runs once when Enter is pressed twice", async () => {
    const slow = deferred<ReturnType<typeof resultOf>>();
    const { runCommand } = setupCommands({ run: () => slow.promise });
    await openPalette();
    await summaryReads("Summary of week");
    expect(screen.getByRole("dialog", { name: "Search" })).toHaveAttribute("aria-busy", "false");
    await userEvent.keyboard("{Enter}{Enter}");
    await summaryReads("Running…");
    expect(rowSummary(option("Running: Plan next week's runs"))).toHaveTextContent("Running…");
    expect(screen.getByRole("dialog", { name: "Search" })).toHaveAttribute("aria-busy", "true");
    slow.resolve(resultOf("S"));
    await waitFor(() => expect(palette()).toBeNull());
    expect(runCommand).toHaveBeenCalledTimes(1);
  });

  it("shows no run going on in a palette opened while an earlier one is still running, which can run a command itself", async () => {
    const slow = deferred<ReturnType<typeof resultOf>>();
    let sent = 0;
    const { runCommand } = setupCommands({ run: () => (++sent === 1 ? slow.promise : Promise.resolve(resultOf("S"))) });
    await openPalette();
    await summaryReads("Summary of week");
    await userEvent.keyboard("{Enter}");
    await summaryReads("Running…");
    await userEvent.keyboard("{Escape}");
    await openPalette();
    await summaryReads("Summary of week");
    expect(screen.getByRole("dialog", { name: "Search" })).toHaveAttribute("aria-busy", "false");
    expect(rowSummary(option("Running: Plan next week's runs"))).not.toHaveTextContent("Running…");
    await userEvent.keyboard("{Enter}"); // queued behind the first run on the detail panel
    slow.resolve(resultOf("S"));
    await waitFor(() => expect(palette()).toBeNull());
    expect(runCommand).toHaveBeenCalledTimes(2);
  });

  it("brings the screen up to date after a run: the range and the plugin state are read again", async () => {
    const { api, pluginState } = setupCommands();
    const ranges = api.occurrenceCalls.length;
    await openPalette();
    const states = pluginState.mock.calls.length;
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(palette()).toBeNull());
    await waitFor(() => expect(api.occurrenceCalls.length).toBeGreaterThan(ranges));
    await waitFor(() => expect(pluginState.mock.calls.length).toBeGreaterThan(states));
  });

  it("toasts the outcome and leaves a reopened palette alone when it was closed while the command ran", async () => {
    const slow = deferred<ReturnType<typeof resultOf>>();
    setupCommands({ run: () => slow.promise });
    await openPalette();
    await summaryReads("Summary of week");
    await userEvent.keyboard("{Enter}");
    await summaryReads("Running…");
    await userEvent.keyboard("{Escape}");
    await pressSearch(); // opened again
    expect(palette()).toBeInTheDocument();
    slow.resolve(resultOf("S"));
    expect(await screen.findByText("Ran: Plan next week's runs")).toBeInTheDocument();
    expect(palette()).toBeInTheDocument();
  });

  it("toasts a failure when the palette was closed while the command ran", async () => {
    const slow = deferred<ReturnType<typeof resultOf>>();
    setupCommands({ run: () => slow.promise });
    await openPalette();
    await summaryReads("Summary of week");
    await userEvent.keyboard("{Enter}");
    await summaryReads("Running…");
    await userEvent.keyboard("{Escape}");
    slow.reject(new ApiError("internal", "edit 1: collection is full"));
    const toast = await screen.findByRole("alert");
    expect(toast).toHaveTextContent('Could not run "Plan next week\'s runs": edit 1: collection is full');
    expect(palette()).toBeNull();
  });
});
