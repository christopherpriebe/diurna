import { type Accessor, createRoot, createSignal } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import type { Accepted, Api, Proposal, ProposalRef } from "../lib/api";
import { EMPTY_PLUGIN_STATE, type PluginState, applyResult } from "../lib/pluginState";
import { createProposals } from "./proposals";

const ghost = (key: string, date: string, start: number, extra: Partial<Proposal> = {}): Proposal => ({
  plugin: "running",
  key,
  context_id: `proposal:running:${key}`,
  type_id: "running/run",
  title: `Run ${key}`,
  date,
  planned: { start, end: start + 60 },
  plan: [],
  reason: `Reason for ${key}`,
  mode: "ghost",
  stale: false,
  ...extra,
});

const long = ghost("long", "2026-10-17", 540);
const easy = ghost("easy", "2026-10-18", 600);

const removal = (...refs: ProposalRef[]) => ({ added: [], updated: [], removed: refs });
const ref = (p: Proposal): ProposalRef => ({ plugin: p.plugin, key: p.key });

/** What the proposal screens use of the rest of the app, over a plugin state the test can change by hand. */
function setup(
  proposals: Proposal[],
  accept: (state: Accessor<PluginState>, set: (s: PluginState) => void) => Api["acceptProposal"],
  /** Give the toasts an `announce` (the app's, with Undo); without it a change shows a plain toast. */
  withAnnounce = false,
) {
  const announce = vi.fn();
  const [state, setState] = createSignal<PluginState>({ ...EMPTY_PLUGIN_STATE, proposals });
  const acceptProposal = vi.fn(accept(state, setState));
  const show = vi.fn();
  const reload = vi.fn();
  const proposalsState = createProposals(
    { acceptProposal, dismissProposal: vi.fn(), editProposal: vi.fn(), setActual: vi.fn() },
    {
      plugins: {
        state,
        applyResult: (diff, revision) => setState(applyResult(state(), diff, revision)),
        isBackground: () => false,
      },
      nights: { previous: vi.fn(), note: vi.fn() },
      openStored: vi.fn(),
      view: { days: () => ["2026-10-17", "2026-10-18"], mode: () => "week" },
      reload,
      toasts: withAnnounce ? { show, announce } : { show },
    },
  );
  return { proposals: proposalsState, acceptProposal, show, announce, reload, state, setState };
}

/** An accept that succeeds: the proposal is removed, the revision moves on. */
const accepting =
  (): Api["acceptProposal"] =>
  async (plugin, key) => ({ item_id: `item-${key}`, diff: removal({ plugin, key }), revision: 1, undo_step: null }) satisfies Accepted;

describe("acceptAll", () => {
  it("accepts nothing and says why when every proposal on screen is stale", async () => {
    await createRoot(async (dispose) => {
      const { proposals, acceptProposal, show, reload } = setup(
        [ghost("long", "2026-10-17", 540, { stale: true }), ghost("easy", "2026-10-18", 600, { stale: true })],
        accepting,
      );
      await proposals.acceptAll();
      expect(acceptProposal).not.toHaveBeenCalled();
      expect(show).toHaveBeenCalledExactlyOnceWith("Stale proposals are not accepted all at once; review them one by one");
      expect(reload).not.toHaveBeenCalled();
      expect(proposals.busy()).toBe(false);
      dispose();
    });
  });

  it("treats a proposal of a plugin whose plan is stale as stale", async () => {
    await createRoot(async (dispose) => {
      const { proposals, acceptProposal, show, setState, state } = setup([long], accepting);
      setState({ ...state(), stale: [{ plugin: "running", hooks: ["plan"] } as PluginState["stale"][number]] });
      await proposals.acceptAll();
      expect(acceptProposal).not.toHaveBeenCalled();
      expect(show).toHaveBeenCalledExactlyOnceWith("Stale proposals are not accepted all at once; review them one by one");
      dispose();
    });
  });

  it("does nothing, and says nothing, when there is no proposal on screen", async () => {
    await createRoot(async (dispose) => {
      const { proposals, acceptProposal, show } = setup([], accepting);
      await proposals.acceptAll();
      expect(acceptProposal).not.toHaveBeenCalled();
      expect(show).not.toHaveBeenCalled();
      dispose();
    });
  });

  it("accepts the fresh one and counts the stale one in the toast", async () => {
    await createRoot(async (dispose) => {
      const { proposals, acceptProposal, show, reload } = setup([long, ghost("old", "2026-10-18", 600, { stale: true })], accepting);
      await proposals.acceptAll();
      expect(acceptProposal.mock.calls).toEqual([["running", "long", null]]);
      expect(show).toHaveBeenCalledExactlyOnceWith("Accepted: Run long (1 stale skipped)");
      expect(reload).toHaveBeenCalledOnce();
      dispose();
    });
  });

  it("names the number accepted when there are several, without an Undo that would revert only the last", async () => {
    await createRoot(async (dispose) => {
      const { proposals, show, announce } = setup([long, easy], accepting, true);
      await proposals.acceptAll();
      expect(show).toHaveBeenCalledExactlyOnceWith("Accepted 2 proposals · undo reverts one at a time");
      expect(announce).not.toHaveBeenCalled();
      dispose();
    });
  });

  it("offers Undo for the step the accept recorded when exactly one proposal was accepted", async () => {
    await createRoot(async (dispose) => {
      const { proposals, show, announce } = setup([long], () => async (plugin, key) => ({ ...(await accepting()(plugin, key, null)), undo_step: 5 }), true);
      await proposals.acceptAll();
      expect(announce).toHaveBeenCalledExactlyOnceWith("Accepted: Run long", 5);
      expect(show).not.toHaveBeenCalled();
      dispose();
    });
  });

  it("shows a plain toast when the single accept recorded no step", async () => {
    await createRoot(async (dispose) => {
      const { proposals, show, announce } = setup([long], accepting, true);
      await proposals.acceptAll();
      expect(show).toHaveBeenCalledExactlyOnceWith("Accepted: Run long");
      expect(announce).not.toHaveBeenCalled();
      dispose();
    });
  });

  it("skips a proposal that stopped being offered while the one before it was accepted", async () => {
    await createRoot(async (dispose) => {
      const { proposals, acceptProposal, show } = setup([long, easy], (state, set) => async (plugin, key) => {
        // An event lands during the first accept: the second proposal is withdrawn.
        set({ ...state(), proposals: state().proposals.filter((p) => p.key !== "easy") });
        return { item_id: `item-${key}`, diff: removal({ plugin, key }), revision: 1, undo_step: null };
      });
      await proposals.acceptAll();
      expect(acceptProposal.mock.calls).toEqual([["running", "long", null]]);
      expect(show).toHaveBeenCalledExactlyOnceWith("Accepted: Run long");
      dispose();
    });
  });

  it("skips a proposal that changed or turned stale while the one before it was accepted", async () => {
    for (const change of [
      (p: Proposal): Proposal => ({ ...p, planned: { start: p.planned.start + 30, end: p.planned.end + 30 } }),
      (p: Proposal): Proposal => ({ ...p, stale: true }),
    ]) {
      await createRoot(async (dispose) => {
        const { proposals, acceptProposal, show } = setup([long, easy], (state, set) => async (plugin, key) => {
          set({ ...state(), proposals: state().proposals.map((p) => (p.key === "easy" ? change(p) : p)) });
          return { item_id: `item-${key}`, diff: removal({ plugin, key }), revision: 1, undo_step: null };
        });
        await proposals.acceptAll();
        expect(acceptProposal.mock.calls).toEqual([["running", "long", null]]);
        expect(show).toHaveBeenCalledExactlyOnceWith("Accepted: Run long");
        dispose();
      });
    }
  });

  it("reports a failure as a toast and still accepts the rest", async () => {
    await createRoot(async (dispose) => {
      const { proposals, acceptProposal, show, reload } = setup([long, easy], () => async (_plugin, key) => {
        if (key === "long") throw { code: "not_found", message: "gone" };
        return { item_id: `item-${key}`, diff: removal(ref(easy)), revision: 1, undo_step: null };
      });
      await proposals.acceptAll();
      expect(acceptProposal).toHaveBeenCalledTimes(2);
      expect(show.mock.calls).toEqual([
        ['Could not accept "Run long": gone', "danger"],
        ["Accepted: Run easy"],
      ]);
      expect(reload).toHaveBeenCalledOnce();
      dispose();
    });
  });

  it("shows no success toast and reloads nothing when every accept failed", async () => {
    await createRoot(async (dispose) => {
      const { proposals, show, reload } = setup([long], () => async () => {
        throw { code: "internal", message: "nope" };
      });
      await proposals.acceptAll();
      expect(show.mock.calls).toEqual([['Could not accept "Run long": nope', "danger"]]);
      expect(reload).not.toHaveBeenCalled();
      expect(proposals.busy()).toBe(false);
      dispose();
    });
  });
});
