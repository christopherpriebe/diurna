import { fireEvent, render, screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { App } from "./App";
import { type Accepted, type Api, ApiError, type Dismissed, type Plugin, type PluginsUpdate, type Proposal, type Unlisten } from "./lib/api";
import type { PluginEvents } from "./state/plugins";
import { tick } from "./test/async";
import { createFakeApi, emptyPluginsUpdate } from "./test/fakeApi";
import { makeItem, makeOccurrence, wednesdayClock } from "./test/fixtures";

const SLEEP = "core-sleep/night";

const plugin = (id: string, name: string, extra: Partial<Plugin> = {}): Plugin => ({
  id,
  name,
  version: "0.1.0",
  builtin: false,
  provides: {
    item_types:
      id === "running"
        ? [
            {
              id: "running/run",
              label: "Run",
              color: "#000",
              layer: "block",
              default_minutes: 45,
              fields: [{ key: "pace", label: "Pace", kind: { duration: { unit: null, min: null, max: null } }, phase: "plan" }],
            },
          ]
        : [{ id: SLEEP, label: "Sleep", color: "#000", layer: "background", default_minutes: 480, fields: [] }],
    extensions: [],
    collections: [], commands: [], settings: [],
  },
  hooks: [],
  reads: [],
  reads_collections: [],
  permissions: [],
  enabled: true,
  health: { state: "healthy", error: null, consecutive_failures: 0 },
  call_micros: null,
  ...extra,
});

const ghost = (key: string, date: string, start: number, extra: Partial<Proposal> = {}): Proposal => ({
  plugin: "running",
  key,
  context_id: `proposal:running:${key}`,
  type_id: "running/run",
  title: `Run ${key}`,
  date,
  planned: { start, end: start + 60 },
  plan: [{ key: "pace", value: { duration: 370 } }],
  reason: `Reason for ${key}`,
  mode: "ghost",
  stale: false,
  ...extra,
});

const sat = ghost("long", "2026-10-17", 540);
const sun = ghost("easy", "2026-10-18", 600);
const standingNight: Proposal = {
  plugin: "core-sleep",
  key: "sleep:2026-10-14",
  context_id: "proposal:core-sleep:sleep:2026-10-14",
  type_id: SLEEP,
  title: "Sleep",
  date: "2026-10-14",
  planned: { start: 1410, end: 1860 },
  plan: [],
  reason: "Your usual bedtime",
  mode: "standing",
  stale: false,
};

const removal = (...ps: Proposal[]) => ({
  added: [],
  updated: [],
  removed: ps.map((p) => ({ plugin: p.plugin, key: p.key })),
});

interface SetupOptions {
  proposals: Proposal[];
  plugins?: Plugin[];
  revision?: number;
  accept?: (plugin: string, key: string, actual: unknown) => Promise<Accepted>;
  dismiss?: (plugin: string, key: string) => Promise<Dismissed>;
  edit?: (plugin: string, key: string, edit: unknown) => Promise<Accepted>;
  update?: Partial<PluginsUpdate>;
  /** Other api methods to script (the undo steps of the toast's Undo button). */
  overrides?: Partial<Api>;
}

function setup(options: SetupOptions) {
  let handler: ((u: PluginsUpdate) => void) | null = null;
  const events: PluginEvents = async (h) => {
    handler = h;
    return (() => {}) as Unlisten;
  };
  const revision = options.revision ?? 1;
  let nextRevision = revision;
  const accepted = (p: { plugin: string; key: string }): Accepted => ({
    item_id: "new-item",
    diff: removal(p as Proposal),
    revision: ++nextRevision,
    undo_step: null,
  });
  const acceptProposal = vi.fn(options.accept ?? (async (plugin: string, key: string) => accepted({ plugin, key })));
  const dismissProposal = vi.fn(
    options.dismiss ??
      (async (plugin: string, key: string): Promise<Dismissed> => ({ diff: removal({ plugin, key } as Proposal), revision: ++nextRevision, undo_step: null })),
  );
  const editProposal = vi.fn(options.edit ?? (async (plugin: string, key: string) => accepted({ plugin, key })));
  const api = createFakeApi({
    occurrences: [makeOccurrence("meet", "2026-10-13", [540, 600], { title: "Meeting" })],
    items: [makeItem("meet", { title: "Meeting" })],
    overrides: {
      pluginState: async () =>
        emptyPluginsUpdate({
          revision,
          plugins: options.plugins ?? [plugin("running", "Running"), plugin("core-sleep", "Sleep")],
          proposals: { added: options.proposals, updated: [], removed: [] },
          ...options.update,
        }),
      acceptProposal: acceptProposal as never,
      dismissProposal: dismissProposal as never,
      editProposal: editProposal as never,
      ...options.overrides,
    },
  });
  const view = render(() => <App api={api} clock={wednesdayClock} pluginEvents={events} />);
  return { ...view, api, acceptProposal, dismissProposal, editProposal, emit: (u: PluginsUpdate) => handler?.(u) };
}

const ghosts = () => screen.queryAllByTestId("ghost");
const card = () => screen.getByRole("dialog");
const key = (text: string) => userEvent.keyboard(text);

describe("ghost proposals in the app", () => {
  it("draws the ghosts and the strip with the counts and hints", async () => {
    setup({ proposals: [sun, sat] });
    await waitFor(() => expect(ghosts()).toHaveLength(2));
    const strip = screen.getByRole("region", { name: "Proposals" });
    expect(strip).toHaveTextContent("Running proposes 2 runs this week");
    expect(within(strip).getByRole("button", { name: /review one by one/ })).toBeInTheDocument();
    expect(within(strip).getByRole("button", { name: /accept all/ })).toBeInTheDocument();
    expect(within(strip).queryByTestId("stale-note")).toBeNull();
  });

  it("has no strip without ghosts, and does not count standing proposals", async () => {
    setup({ proposals: [standingNight] });
    await screen.findByRole("button", { name: /^Meeting/ });
    await waitFor(() => expect(screen.getAllByTestId("sleep-band").length).toBeGreaterThan(0));
    expect(screen.queryByRole("region", { name: "Proposals" })).toBeNull();
  });

  it("flags the stale ones of a paused plugin in the strip and on the ghost", async () => {
    setup({
      proposals: [{ ...sat, stale: true }, sun],
      plugins: [plugin("running", "Running", { health: { state: "paused", error: "slow", consecutive_failures: 3 } })],
    });
    await waitFor(() => expect(ghosts()).toHaveLength(2));
    expect(screen.getByTestId("stale-note")).toHaveTextContent("1 stale from running · paused");
    expect(ghosts().filter((g) => g.dataset.stale === "true")).toHaveLength(1);
  });

  it("G steps through the ghosts in time order, wrapping, and ⇧G steps back; the card shows reason, fields and the position", async () => {
    setup({ proposals: [sun, sat] });
    await waitFor(() => expect(ghosts()).toHaveLength(2));
    await key("g");
    expect(card()).toHaveTextContent("Run long");
    expect(card()).toHaveTextContent("Reason for long");
    expect(card()).toHaveTextContent("Pace");
    expect(card()).toHaveTextContent("6:10");
    expect(card()).toHaveTextContent("Proposed by Running");
    expect(card()).toHaveTextContent("1 of 2");
    expect(document.activeElement).toBe(ghosts()[0]);
    for (const name of ["Accept", "Edit", "Dismiss"]) {
      expect(within(card()).getByRole("button", { name: new RegExp(`^${name}`) })).toBeInTheDocument();
    }
    await key("g");
    expect(card()).toHaveTextContent("Run easy");
    expect(card()).toHaveTextContent("2 of 2");
    await key("g");
    expect(card()).toHaveTextContent("Run long");
    await key("{Shift>}G{/Shift}");
    expect(card()).toHaveTextContent("Run easy");
  });

  it("hides the strip and the ghosts in the month view", async () => {
    setup({ proposals: [sat, sun] });
    await waitFor(() => expect(ghosts()).toHaveLength(2));
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    await waitFor(() => expect(screen.queryByRole("region", { name: "Proposals" })).toBeNull());
    await key("g");
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("does nothing for G, A, E and X without ghosts or a card", async () => {
    const { acceptProposal, dismissProposal } = setup({ proposals: [] });
    await screen.findByRole("button", { name: /^Meeting/ });
    await key("gaex");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(acceptProposal).not.toHaveBeenCalled();
    expect(dismissProposal).not.toHaveBeenCalled();
  });

  it("A accepts the focused ghost: the ghost goes at once, the range reloads, a toast says so", async () => {
    const { acceptProposal, api } = setup({ proposals: [sat, sun] });
    await waitFor(() => expect(ghosts()).toHaveLength(2));
    const loads = api.occurrenceCalls.length;
    await key("g");
    await key("a");
    await waitFor(() => expect(ghosts()).toHaveLength(1));
    expect(acceptProposal).toHaveBeenCalledWith("running", "long", null);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.getByRole("region", { name: "Proposals" })).toHaveTextContent("Running proposes 1 run this week");
    expect(screen.getByText("Accepted: Run long")).toBeInTheDocument();
    await waitFor(() => expect(api.occurrenceCalls.length).toBeGreaterThan(loads));
  });

  it("X dismisses the focused ghost", async () => {
    const { dismissProposal } = setup({ proposals: [sat, sun] });
    await waitFor(() => expect(ghosts()).toHaveLength(2));
    await key("g");
    await key("x");
    await waitFor(() => expect(ghosts()).toHaveLength(1));
    expect(dismissProposal).toHaveBeenCalledWith("running", "long");
    expect(screen.getByText("Dismissed: Run long")).toBeInTheDocument();
  });

  it("X on a ghost whose plugin was switched off meanwhile says it was removed, not dismissed", async () => {
    let finish: (d: Dismissed) => void = () => {};
    const { emit } = setup({
      proposals: [sat],
      dismiss: () => new Promise<Dismissed>((resolve) => (finish = resolve)),
    });
    await waitFor(() => expect(ghosts()).toHaveLength(1));
    await key("g");
    await key("x");
    emit(emptyPluginsUpdate({ revision: 2, plugins: [plugin("running", "Running", { enabled: false })] }));
    finish({ diff: removal(sat), revision: 3, undo_step: null });
    expect(await screen.findByText("Removed: Run long (its plugin is off)")).toBeInTheDocument();
    expect(screen.queryByText(/^Dismissed/)).toBeNull();
  });

  it("clicking Accept does the same as A, and only once while it is in flight", async () => {
    let finish: (a: Accepted) => void = () => {};
    const { acceptProposal } = setup({
      proposals: [sat],
      accept: () => new Promise<Accepted>((resolve) => (finish = resolve)),
    });
    await waitFor(() => expect(ghosts()).toHaveLength(1));
    await key("g");
    await key("aa");
    await userEvent.click(within(card()).getByRole("button", { name: /^Accept/ }));
    expect(acceptProposal).toHaveBeenCalledOnce();
    finish({ item_id: "i", diff: removal(sat), revision: 2, undo_step: null });
    await waitFor(() => expect(ghosts()).toHaveLength(0));
  });

  it("E opens the edit form; saving accepts through edit_proposal with only what changed", async () => {
    const { editProposal, acceptProposal } = setup({ proposals: [sat] });
    await waitFor(() => expect(ghosts()).toHaveLength(1));
    await key("g");
    await key("e");
    const title = within(card()).getByLabelText("Title");
    expect(title).toHaveValue("Run long");
    expect(document.activeElement).toBe(title);
    fireEvent.input(within(card()).getByLabelText("Start"), { target: { value: "09:30" } });
    await userEvent.click(within(card()).getByRole("button", { name: "Accept with edit" }));
    await waitFor(() => expect(ghosts()).toHaveLength(0));
    expect(acceptProposal).not.toHaveBeenCalled();
    // 9:30 to the unchanged end 10:00.
    expect(editProposal).toHaveBeenCalledWith("running", "long", { start_min: 570, dur_min: 30 }, null);
    expect(editProposal.mock.calls[0]?.[2]).not.toHaveProperty("title");
    expect(editProposal.mock.calls[0]?.[2]).not.toHaveProperty("type_id");
  });

  it("sends only the title when only the title changed, and accepts as it is when nothing changed", async () => {
    const { editProposal, acceptProposal } = setup({ proposals: [sat, sun] });
    await waitFor(() => expect(ghosts()).toHaveLength(2));
    await key("g");
    await key("e");
    const title = within(card()).getByLabelText("Title");
    await userEvent.clear(title);
    await userEvent.type(title, "Long easy");
    await userEvent.click(within(card()).getByRole("button", { name: "Accept with edit" }));
    await waitFor(() => expect(ghosts()).toHaveLength(1));
    expect(editProposal).toHaveBeenCalledWith("running", "long", { title: "Long easy" }, null);
    await key("g");
    await key("e");
    await userEvent.click(within(card()).getByRole("button", { name: "Accept with edit" }));
    await waitFor(() => expect(ghosts()).toHaveLength(0));
    expect(acceptProposal).toHaveBeenCalledWith("running", "easy", null);
    expect(editProposal).toHaveBeenCalledOnce();
  });

  it("Escape leaves the edit form, then closes the card", async () => {
    setup({ proposals: [sat] });
    await waitFor(() => expect(ghosts()).toHaveLength(1));
    await key("g");
    await key("e");
    await key("{Escape}");
    expect(within(card()).queryByLabelText("Title")).toBeNull();
    expect(card()).toHaveTextContent("Reason for long");
    await key("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("⇧A accepts every ghost on screen but the stale ones, with one toast", async () => {
    const staleOne = ghost("old", "2026-10-15", 1200, { stale: true });
    const { acceptProposal } = setup({ proposals: [sat, sun, staleOne] });
    await waitFor(() => expect(ghosts()).toHaveLength(3));
    await key("{Shift>}A{/Shift}");
    await waitFor(() => expect(ghosts()).toHaveLength(1));
    expect(acceptProposal.mock.calls.map((c) => c[1])).toEqual(["long", "easy"]);
    expect(screen.getByText("Accepted 2 proposals (1 stale skipped) · undo reverts one at a time")).toBeInTheDocument();
  });

  it("⇧A reports the failures as toasts and still accepts the rest", async () => {
    const { acceptProposal } = setup({
      proposals: [sat, sun],
      accept: async (plugin, k) => {
        if (k === "long") throw { code: "not_found", message: "gone" };
        return { item_id: "i", diff: removal({ plugin, key: k } as Proposal), revision: 2, undo_step: null };
      },
    });
    await waitFor(() => expect(ghosts()).toHaveLength(2));
    await key("{Shift>}A{/Shift}");
    await waitFor(() => expect(ghosts()).toHaveLength(1));
    expect(acceptProposal).toHaveBeenCalledTimes(2);
    expect(screen.getByText(/Could not accept "Run long": gone/)).toBeInTheDocument();
    expect(screen.getByText("Accepted: Run easy")).toBeInTheDocument();
  });

  it("keeps the ghost and its card when accepting fails", async () => {
    setup({
      proposals: [sat],
      accept: async () => {
        throw { code: "internal", message: "nope" };
      },
    });
    await waitFor(() => expect(ghosts()).toHaveLength(1));
    await key("g");
    await key("a");
    expect(await screen.findByText(/Could not accept "Run long": nope/)).toBeInTheDocument();
    expect(ghosts()).toHaveLength(1);
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  it("ignores an accept result older than an event that already removed the ghost (D28 revisions)", async () => {
    let finish: (a: Accepted) => void = () => {};
    const { emit } = setup({
      proposals: [sat, sun],
      revision: 2,
      accept: () => new Promise<Accepted>((resolve) => (finish = resolve)),
    });
    await waitFor(() => expect(ghosts()).toHaveLength(2));
    await key("g");
    await key("a");
    emit(emptyPluginsUpdate({ revision: 5, proposals: removal(sat) }));
    await waitFor(() => expect(ghosts()).toHaveLength(1));
    // The result carries an older revision and (wrongly) lists the ghost as added: it must not come back.
    finish({ item_id: "i", diff: { added: [sat], updated: [], removed: [] }, revision: 3, undo_step: null });
    await tick();
    expect(ghosts()).toHaveLength(1);
  });

  it("closes the card when the plugin withdraws the proposal, and when another range is shown", async () => {
    const { emit } = setup({ proposals: [sat, sun] });
    await waitFor(() => expect(ghosts()).toHaveLength(2));
    await key("g");
    emit(emptyPluginsUpdate({ revision: 4, proposals: removal(sat) }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await key("g");
    expect(card()).toHaveTextContent("Run easy");
    await key("{ArrowRight}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() => expect(ghosts()).toHaveLength(0));
  });

  it("opens a card by clicking a ghost, and swaps it with the detail panel", async () => {
    setup({ proposals: [sat] });
    await userEvent.click(await screen.findByRole("button", { name: /^Meeting/ }));
    await screen.findByRole("complementary", { name: "Item details" });
    await userEvent.click(await screen.findByTestId("ghost"));
    expect(card()).toHaveTextContent("Run long");
    expect(screen.queryByRole("complementary", { name: "Item details" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: /^Meeting/ }));
    await screen.findByRole("complementary", { name: "Item details" });
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});

describe("standing proposals in the app", () => {
  it("selects a standing night to open its card; logging an actual accepts it with that actual", async () => {
    const { acceptProposal } = setup({ proposals: [standingNight] });
    const bands = await screen.findAllByTestId("sleep-band");
    await userEvent.click(bands[0] as HTMLElement);
    expect(card()).toHaveTextContent("Planned by Sleep");
    expect(card()).toHaveTextContent("Your usual bedtime");
    fireEvent.input(within(card()).getByLabelText("Actual start"), { target: { value: "23:45" } });
    fireEvent.input(within(card()).getByLabelText("Actual end"), { target: { value: "07:00" } });
    await userEvent.click(within(card()).getByRole("button", { name: "Log actual" }));
    await waitFor(() => expect(acceptProposal).toHaveBeenCalledWith("core-sleep", "sleep:2026-10-14", { start: 1425, end: 1860 }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("asks for both times before logging", async () => {
    const { acceptProposal } = setup({ proposals: [standingNight] });
    await userEvent.click((await screen.findAllByTestId("sleep-band"))[0] as HTMLElement);
    fireEvent.input(within(card()).getByLabelText("Actual start"), { target: { value: "23:45" } });
    await userEvent.click(within(card()).getByRole("button", { name: "Log actual" }));
    expect(within(card()).getByRole("alert")).toHaveTextContent("Enter both times");
    expect(acceptProposal).not.toHaveBeenCalled();
  });

  it("accepts a standing night as planned with A, and is not part of G or ⇧A", async () => {
    const { acceptProposal } = setup({ proposals: [standingNight, sat] });
    await waitFor(() => expect(ghosts()).toHaveLength(1));
    await key("g");
    expect(card()).toHaveTextContent("Run long");
    await userEvent.click((await screen.findAllByTestId("sleep-band"))[0] as HTMLElement);
    expect(card()).toHaveTextContent("Planned by Sleep");
    expect(card()).not.toHaveTextContent(/\d of \d/);
    await key("a");
    await waitFor(() => expect(acceptProposal).toHaveBeenCalledWith("core-sleep", "sleep:2026-10-14", null));
  });
});

const lateNight: Proposal = { ...standingNight, key: "sleep:2026-10-16", context_id: "proposal:core-sleep:sleep:2026-10-16", date: "2026-10-16", planned: { start: 1440, end: 1920 } };
const band = (p: Proposal) => document.querySelector(`[data-item-id="${p.context_id}"]`) as HTMLElement;

describe("editing a standing night across midnight", () => {
  it("keeps the night's own day: 23:30 to 00:15 is a 45 minute edit, not a new start", async () => {
    const { editProposal } = setup({ proposals: [standingNight] });
    await screen.findAllByTestId("sleep-band");
    await userEvent.click(band(standingNight));
    await userEvent.click(within(card()).getByRole("button", { name: /^Edit/ }));
    expect(within(card()).getByLabelText("Start")).toHaveValue("23:30");
    fireEvent.input(within(card()).getByLabelText("End"), { target: { value: "00:15" } });
    await userEvent.click(within(card()).getByRole("button", { name: "Accept with edit" }));
    await waitFor(() => expect(editProposal).toHaveBeenCalled());
    expect(editProposal).toHaveBeenCalledWith("core-sleep", "sleep:2026-10-14", { dur_min: 45 }, null);
  });

  it("sends no start for an untouched form of a night planned at 24:00 or later", async () => {
    const { editProposal, acceptProposal } = setup({ proposals: [lateNight] });
    await screen.findAllByTestId("sleep-band");
    await userEvent.click(band(lateNight));
    await userEvent.click(within(card()).getByRole("button", { name: /^Edit/ }));
    await userEvent.click(within(card()).getByRole("button", { name: "Accept with edit" }));
    await waitFor(() => expect(acceptProposal).toHaveBeenCalledWith("core-sleep", "sleep:2026-10-16", null));
    expect(editProposal).not.toHaveBeenCalled();
  });

  it("moves such a night's start in its own frame", async () => {
    const { editProposal } = setup({ proposals: [lateNight] });
    await screen.findAllByTestId("sleep-band");
    await userEvent.click(band(lateNight));
    await userEvent.click(within(card()).getByRole("button", { name: /^Edit/ }));
    fireEvent.input(within(card()).getByLabelText("Start"), { target: { value: "00:15" } });
    expect(within(card()).getByText(/after midnight/)).toHaveTextContent("7h 45m long · Sat 17, after midnight");
    await userEvent.click(within(card()).getByRole("button", { name: "Accept with edit" }));
    await waitFor(() => expect(editProposal).toHaveBeenCalled());
    expect(editProposal.mock.calls[0]?.[2]).toEqual({ start_min: 1455, dur_min: 465 });
  });
});

describe("proposal screens, review round", () => {
  it("the strip's hints go through the app: G review closes the item panel", async () => {
    setup({ proposals: [sat, sun] });
    await userEvent.click(await screen.findByRole("button", { name: /^Meeting/ }));
    await screen.findByRole("complementary", { name: "Item details" });
    await userEvent.click(within(screen.getByRole("region", { name: "Proposals" })).getByRole("button", { name: /review one by one/ }));
    expect(card()).toHaveTextContent("Run long");
    expect(screen.queryByRole("complementary", { name: "Item details" })).toBeNull();
  });

  it("a plugin whose checks are stale still has fresh ghosts; a stale plan makes them stale, with the warning on the card", async () => {
    const checks = setup({ proposals: [sat], update: { stale: [{ plugin: "running", hooks: ["check"], error: null }] } });
    await waitFor(() => expect(ghosts()).toHaveLength(1));
    expect(ghosts()[0]).not.toHaveAttribute("data-stale");
    await key("g");
    expect(screen.queryByTestId("stale-warning")).toBeNull();
    checks.unmount();
    setup({ proposals: [sat], update: { stale: [{ plugin: "running", hooks: ["plan"], error: "slow" }] } });
    await waitFor(() => expect(ghosts()).toHaveLength(1));
    expect(ghosts()[0]).toHaveAttribute("data-stale", "true");
    await key("g");
    expect(screen.getByTestId("stale-warning")).toHaveTextContent("last proposal");
  });

  it("⇧A skips a ghost that was withdrawn between two accepts, without an error toast", async () => {
    let emit: (u: PluginsUpdate) => void = () => {};
    const handle = setup({
      proposals: [sat, sun],
      accept: async (plugin, k) => {
        emit(emptyPluginsUpdate({ revision: 5, proposals: removal(sat, sun) }));
        return { item_id: "i", diff: removal({ plugin, key: k } as Proposal), revision: 2, undo_step: null };
      },
    });
    emit = handle.emit;
    await waitFor(() => expect(ghosts()).toHaveLength(2));
    await key("{Shift>}A{/Shift}");
    await waitFor(() => expect(ghosts()).toHaveLength(0));
    await tick();
    expect(handle.acceptProposal).toHaveBeenCalledOnce();
    expect(screen.queryByText(/Could not accept/)).toBeNull();
    expect(screen.getByText("Accepted: Run long")).toBeInTheDocument();
  });

  it("⇧A skips a ghost whose content changed between two accepts", async () => {
    let emit: (u: PluginsUpdate) => void = () => {};
    const handle = setup({
      proposals: [sat, sun],
      accept: async (plugin, k) => {
        emit(emptyPluginsUpdate({ revision: 5, proposals: { added: [], updated: [{ ...sun, reason: "new reason" }], removed: removal(sat).removed } }));
        return { item_id: "i", diff: removal({ plugin, key: k } as Proposal), revision: 2, undo_step: null };
      },
    });
    emit = handle.emit;
    await waitFor(() => expect(ghosts()).toHaveLength(2));
    await key("{Shift>}A{/Shift}");
    await waitFor(() => expect(ghosts()).toHaveLength(1));
    await tick();
    expect(handle.acceptProposal).toHaveBeenCalledOnce();
  });

  it("returns focus to the ghost after Escape, and to the Edit button after Cancel", async () => {
    setup({ proposals: [sat] });
    await waitFor(() => expect(ghosts()).toHaveLength(1));
    await key("g");
    const ghostEl = ghosts()[0] as HTMLElement;
    expect(ghostEl).toHaveAttribute("aria-haspopup", "dialog");
    expect(ghostEl).toHaveAttribute("aria-expanded", "true");
    expect(ghostEl.getAttribute("aria-controls")).toBe(card().id);
    await key("e");
    await userEvent.click(within(card()).getByRole("button", { name: /^Cancel/ }));
    await waitFor(() => expect(document.activeElement).toBe(within(card()).getByRole("button", { name: /^Edit/ })));
    await key("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(ghostEl);
    expect(ghostEl).toHaveAttribute("aria-expanded", "false");
  });

  it("moves a daytime ghost to the evening on its own day", async () => {
    const { editProposal } = setup({ proposals: [sat] });
    await waitFor(() => expect(ghosts()).toHaveLength(1));
    await key("g");
    await key("e");
    fireEvent.input(within(card()).getByLabelText("Start"), { target: { value: "20:00" } });
    fireEvent.input(within(card()).getByLabelText("End"), { target: { value: "21:00" } });
    expect(card()).not.toHaveTextContent("midnight");
    await userEvent.click(within(card()).getByRole("button", { name: "Accept with edit" }));
    await waitFor(() => expect(editProposal).toHaveBeenCalled());
    expect(editProposal.mock.calls[0]?.[2]).toEqual({ start_min: 1200 });
  });

  it("leaves focus alone when the card closes while focus is elsewhere", async () => {
    setup({ proposals: [sat] });
    await waitFor(() => expect(ghosts()).toHaveLength(1));
    await key("g");
    (document.querySelector("main") as HTMLElement).focus();
    await key("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(document.querySelector("main"));
  });

  it("keeps the card when Today shows the same week", async () => {
    setup({ proposals: [sat] });
    await userEvent.click(await screen.findByRole("button", { name: /^Fri 16,/ }));
    await key("g");
    expect(card()).toBeInTheDocument();
    await key("t");
    await tick();
    expect(card()).toBeInTheDocument();
  });

  it("names another day in the day view", async () => {
    setup({ proposals: [sat] });
    await userEvent.click(await screen.findByRole("radio", { name: "Day" }));
    await userEvent.click(await screen.findByRole("button", { name: /^Sat 17,/ }));
    await waitFor(() => expect(screen.getByRole("region", { name: "Proposals" })).toHaveTextContent("Running proposes 1 run on Sat 17"));
  });

  it("shows when to leave and the overhead chain on the card", async () => {
    const entry = {
      context_id: sat.context_id,
      item_id: null,
      occurrence_date: null,
      proposal: { plugin: "running", key: "long" },
      date: sat.date,
      planned: sat.planned,
      actual: null,
      occupied: { start: 530, end: 615 },
      attachments: [
        { plugin: "o", extension: "o/s", label: "Warm-up", span: { start: 530, end: 540 }, stale: false },
        { plugin: "o", extension: "o/s", label: "Stretch", span: { start: 600, end: 615 }, stale: false },
      ],
    };
    setup({ proposals: [sat], update: { occupancy: { from: "2026-09-01", to: "2026-12-31", items: [entry] } } });
    await waitFor(() => expect(ghosts()).toHaveLength(1));
    await key("g");
    expect(card()).toHaveTextContent("leave 8:50");
    expect(card()).toHaveTextContent("OverheadWarm-up 10m, Stretch 15m");
  });

  it("regression lock: leave, the Overhead row and the hatches come from the proposer's own extension, as the backend reports a ghost (D39)", async () => {
    // The ghost sets warm-up and cool-down fields; the proposer's own extension turned them into attachments.
    const run = ghost("long", "2026-10-17", 540, {
      plan: [
        { key: "warmup", value: { number: 15 } },
        { key: "cooldown", value: { number: 10 } },
      ],
    });
    const entry = {
      context_id: run.context_id,
      item_id: null,
      occurrence_date: null,
      proposal: { plugin: "running", key: "long" },
      date: run.date,
      planned: run.planned,
      actual: null,
      occupied: { start: 525, end: 610 },
      attachments: [
        { plugin: "running", extension: "running/prep", label: "Warm-up", span: { start: 525, end: 540 }, stale: false },
        { plugin: "running", extension: "running/prep", label: "Cool-down", span: { start: 600, end: 610 }, stale: false },
      ],
    };
    setup({ proposals: [run], update: { occupancy: { from: "2026-10-12", to: "2026-10-19", items: [entry] } } });
    await waitFor(() => expect(ghosts()).toHaveLength(1));
    await key("g");
    expect(card()).toHaveTextContent("leave 8:45");
    expect(card()).toHaveTextContent("OverheadWarm-up 15m, Cool-down 10m");
    expect(screen.getAllByTestId("overhead")).toHaveLength(2);
  });
});

describe("the Undo button of a toast", () => {
  /** A backend that records a step for each accept and dismiss, and says which in the result (`undo_step`); `recorded: false` makes it record none. */
  function undoable(extra: Partial<SetupOptions> & { recorded?: boolean } = {}) {
    const { recorded = true, ...options } = extra;
    let newest = 0;
    const log: string[] = [];
    const undoStep = vi.fn(async (step: number) => {
      log.push(`undo_step ${step}`);
      return { id: step, label: "Add item" };
    });
    const undo = vi.fn(async () => ({ id: newest, label: "Add item" }));
    const accept = async (plugin: string, key: string): Promise<Accepted> => {
      log.push(`accept ${key}`);
      if (recorded) newest += 1;
      return { item_id: "new-item", diff: removal({ plugin, key } as Proposal), revision: 10 + newest, undo_step: recorded ? newest : null };
    };
    const dismiss = async (plugin: string, key: string): Promise<Dismissed> => {
      log.push(`dismiss ${key}`);
      if (recorded) newest += 1;
      return { diff: removal({ plugin, key } as Proposal), revision: 10 + newest, undo_step: recorded ? newest : null };
    };
    const view = setup({ proposals: [sat, sun], accept, dismiss, overrides: { undoStep, undo }, ...options });
    return { ...view, undoStep, undo, log };
  }

  it("is on the toast of an accepted proposal", async () => {
    undoable();
    await waitFor(() => expect(ghosts()).toHaveLength(2));
    await key("g");
    await key("a");
    const toast = (await screen.findByText("Accepted: Run long")).closest(".toast") as HTMLElement;
    expect(within(toast).getByRole("button", { name: /^Undo:/ })).toBeInTheDocument();
  });

  it("is on the toast of a dismissed proposal, which is a recorded step too", async () => {
    undoable();
    await waitFor(() => expect(ghosts()).toHaveLength(2));
    await key("g");
    await key("x");
    const toast = (await screen.findByText("Dismissed: Run long")).closest(".toast") as HTMLElement;
    expect(within(toast).getByRole("button", { name: /^Undo:/ })).toBeInTheDocument();
  });

  it("is not offered for a change whose result says it recorded no step (such as a dismissal of a plugin that is off)", async () => {
    undoable({ recorded: false });
    await waitFor(() => expect(ghosts()).toHaveLength(2));
    await key("g");
    await key("x");
    await screen.findByText("Dismissed: Run long");
    await key("g");
    await key("a");
    await screen.findByText("Accepted: Run easy");
    expect(screen.queryByRole("button", { name: /^Undo:/ })).toBeNull();
  });

  it("is not on a failure's toast", async () => {
    undoable({
      accept: async () => {
        throw new ApiError("internal", "database is locked");
      },
    });
    await waitFor(() => expect(ghosts()).toHaveLength(2));
    await key("g");
    await key("a");
    const toast = (await screen.findByText(/Could not accept "Run long"/)).closest(".toast") as HTMLElement;
    expect(toast).toHaveClass("toast-danger");
    expect(within(toast).queryByRole("button", { name: /^Undo:/ })).toBeNull();
  });

  it("reverts the step the accept recorded, reloads the range, says what was undone and closes the toast", async () => {
    const { undoStep, api } = undoable();
    await waitFor(() => expect(ghosts()).toHaveLength(2));
    await key("g");
    await key("a");
    const button = await screen.findByRole("button", { name: /^Undo:/ });
    const loads = api.occurrenceCalls.length;
    await userEvent.click(button);
    expect(await screen.findByText("Undid: Add item")).toBeInTheDocument();
    expect(undoStep).toHaveBeenCalledExactlyOnceWith(1);
    expect(screen.queryByText("Accepted: Run long")).toBeNull();
    expect(screen.queryByRole("button", { name: /^Undo:/ })).toBeNull();
    await waitFor(() => expect(api.occurrenceCalls.length).toBeGreaterThan(loads));
  });

  it("says a later change came first when the backend refuses, and reloads nothing", async () => {
    const { api } = undoable({
      overrides: {
        undoStep: async () => {
          throw new ApiError("undo_superseded", "step 1 is no longer the latest change");
        },
      },
    });
    await waitFor(() => expect(ghosts()).toHaveLength(2));
    await key("g");
    await key("a");
    const loads = api.occurrenceCalls.length;
    await userEvent.click(await screen.findByRole("button", { name: /^Undo:/ }));
    const refusal = await screen.findByText("Can't undo that from here: a later change came first. ⌘Z undoes step by step.");
    expect(refusal.closest(".toast")).not.toHaveClass("toast-danger");
    expect(screen.queryByText(/^Undid:/)).toBeNull();
    await tick();
    expect(api.occurrenceCalls.length).toBe(loads);
  });

  it("stays on the newest undoable toast only", async () => {
    undoable();
    await waitFor(() => expect(ghosts()).toHaveLength(2));
    await key("g");
    await key("a");
    await screen.findByText("Accepted: Run long");
    await key("g");
    await key("a");
    await screen.findByText("Accepted: Run easy");
    const buttons = screen.getAllByRole("button", { name: /^Undo:/ });
    expect(buttons).toHaveLength(1);
    expect(screen.getByText("Accepted: Run easy").closest(".toast")).toContainElement(buttons[0] as HTMLElement);
    expect(screen.getByText("Accepted: Run long").closest(".toast")?.querySelector(".toast-action")).toBeNull();
  });

  it("goes from every toast after a Ctrl+Z, which an older step of the button would no longer match", async () => {
    const { undo, undoStep } = undoable();
    await waitFor(() => expect(ghosts()).toHaveLength(2));
    await key("g");
    await key("a");
    await screen.findByRole("button", { name: /^Undo:/ });
    await key("{Control>}z{/Control}");
    await screen.findByText("Undid: Add item");
    expect(undo).toHaveBeenCalledOnce();
    expect(screen.queryByRole("button", { name: /^Undo:/ })).toBeNull();
    expect(undoStep).not.toHaveBeenCalled();
  });
});
