import { createRoot, createSignal } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { PluginsUpdate, Proposal, Unlisten } from "../lib/api";
import type { QueryRange } from "../lib/view";
import { deferred, tick } from "../test/async";
import { createFakeApi, emptyPluginsUpdate } from "../test/fakeApi";
import { makeItemType, makePlugin } from "../test/fixtures";
import { quietEvents } from "../test/pluginEvents";
import { type PluginEvents, WINDOW_RETRY_MS, createPluginView } from "./plugins";

const WEEK: QueryRange = { from: "2026-10-12", to: "2026-10-19" };

const sleepPlugin = makePlugin("core-sleep", "Sleep", {
  provides: { item_types: [makeItemType("core-sleep/night", { layer: "background" })], extensions: [], collections: [], commands: [], settings: [] },
});

/** An event source a test pushes updates into; the subscription is active once `subscribed` is resolved. */
function eventSource() {
  let handler: ((u: PluginsUpdate) => void) | null = null;
  const stop = vi.fn();
  const subscribed = deferred<void>();
  const events: PluginEvents = async (h) => {
    handler = h;
    await subscribed.promise;
    return stop as Unlisten;
  };
  return { events, stop, subscribed, emit: (u: PluginsUpdate) => handler?.(u) };
}

const warn = (message: string) => ({
  plugin: "core-sleep",
  field: null,
  severity: "conflict" as const,
  message,
  stale: false,
  context_id: "a",
  item_id: "a",
  occurrence_date: null,
  proposal: null,
});

function setup(overrides: Parameters<typeof createFakeApi>[0] = {}, window = () => WEEK, subscribe = true) {
  const source = eventSource();
  if (subscribe) source.subscribed.resolve();
  const api = createFakeApi(overrides);
  const dispose = { fn: () => {} };
  const view = createRoot((d) => {
    dispose.fn = d;
    return createPluginView(api, window, source.events);
  });
  return { api, view, source, dispose: dispose.fn };
}

describe("createPluginView", () => {
  it("tells the backend the window and reads the state after subscribing", async () => {
    const setVisibleWindow = vi.fn(async () => {});
    const pluginState = vi.fn(async () => emptyPluginsUpdate({ revision: 3, plugins: [sleepPlugin] }));
    const { view, source } = setup({ overrides: { setVisibleWindow, pluginState } }, () => WEEK, false);
    await tick();
    // The subscription is not active yet: no read, or an event between the two would be lost.
    expect(setVisibleWindow).toHaveBeenCalledWith("2026-10-12", "2026-10-19");
    expect(pluginState).not.toHaveBeenCalled();
    source.subscribed.resolve();
    await tick();
    expect(pluginState).toHaveBeenCalledTimes(1);
    expect(view.state().revision).toBe(3);
    expect(view.isBackground("core-sleep/night")).toBe(true);
    expect(view.isBackground("core/event")).toBe(false);
  });

  it("sends the window again when the range changes", async () => {
    const setVisibleWindow = vi.fn(async () => {});
    const [range, setRange] = createSignal(WEEK);
    setup({ overrides: { setVisibleWindow } }, range);
    await tick();
    setRange({ from: "2026-10-19", to: "2026-10-26" });
    await tick();
    expect(setVisibleWindow).toHaveBeenLastCalledWith("2026-10-19", "2026-10-26");
    expect(setVisibleWindow).toHaveBeenCalledTimes(2);
  });

  it("sends the windows one after the other, in the order they were chosen, skipping one that was replaced while it waited", async () => {
    const holds = [deferred<void>(), deferred<void>(), deferred<void>()];
    const sent: string[] = [];
    const setVisibleWindow = vi.fn(async (from: string) => {
      sent.push(from);
      await holds[sent.length - 1]?.promise;
    });
    const [range, setRange] = createSignal(WEEK);
    setup({ overrides: { setVisibleWindow } }, range);
    await tick();
    setRange({ from: "2026-10-19", to: "2026-10-26" });
    setRange({ from: "2026-10-26", to: "2026-11-02" });
    await tick();
    expect(sent).toEqual(["2026-10-12"]); // the later windows wait for the first answer
    holds[0]?.resolve();
    await tick();
    // 19 Oct was replaced by 26 Oct while it waited, so it is never sent; the last window always is.
    expect(sent).toEqual(["2026-10-12", "2026-10-26"]);
    holds[1]?.resolve();
    await tick();
    expect(sent).toEqual(["2026-10-12", "2026-10-26"]);
    holds[2]?.resolve();
  });

  it("applies events and ignores older ones, reading the state again after dropping one", async () => {
    const pluginState = vi.fn(async () => emptyPluginsUpdate({ revision: 6, checked: ["core-sleep"], warnings: [warn("from state")] }));
    const { view, source } = setup({ overrides: { pluginState } });
    await tick();
    pluginState.mockClear();
    source.emit(emptyPluginsUpdate({ revision: 8, checked: ["core-sleep"], warnings: [warn("fresh")] }));
    expect(view.warnings("a", "2026-10-13").map((w) => w.message)).toEqual(["fresh"]);
    source.emit(emptyPluginsUpdate({ revision: 7, checked: ["core-sleep"], warnings: [warn("late")] }));
    await tick();
    expect(view.warnings("a", "2026-10-13").map((w) => w.message)).toEqual(["fresh"]);
    expect(pluginState).toHaveBeenCalledTimes(1);
  });

  it("does not read again when the catch-up read is itself older", async () => {
    const pluginState = vi.fn(async () => emptyPluginsUpdate({ revision: 1 }));
    const { source } = setup({ overrides: { pluginState } });
    await tick();
    source.emit(emptyPluginsUpdate({ revision: 5 }));
    pluginState.mockClear();
    source.emit(emptyPluginsUpdate({ revision: 4 }));
    await tick();
    expect(pluginState).toHaveBeenCalledTimes(1);
  });

  it("matches the occupancy against the window on screen and keeps it across a null", async () => {
    const [range, setRange] = createSignal(WEEK);
    const { view, source } = setup({}, range);
    await tick();
    const entry = {
      context_id: "a",
      item_id: "a",
      occurrence_date: null,
      proposal: null,
      date: "2026-10-13",
      planned: { start: 480, end: 600 },
      actual: null,
      occupied: { start: 480, end: 600 },
      attachments: [],
    };
    source.emit(emptyPluginsUpdate({ revision: 1, occupancy: { from: WEEK.from, to: WEEK.to, items: [entry] } }));
    expect([...view.occupancy().keys()]).toEqual(["a@2026-10-13"]);
    source.emit(emptyPluginsUpdate({ revision: 2, occupancy: null }));
    expect(view.occupancy().size).toBe(1);
    setRange({ from: "2026-10-19", to: "2026-10-26" });
    expect(view.occupancy().size).toBe(0);
    setRange(WEEK);
    expect(view.occupancy().size).toBe(1);
  });

  it("works without an event channel and survives a failing backend", async () => {
    const failing = createFakeApi({
      overrides: {
        pluginState: async () => Promise.reject(new Error("boom")),
        setVisibleWindow: async () => Promise.reject(new Error("boom")),
      },
    });
    const view = createRoot(() => createPluginView(failing, () => WEEK, async () => Promise.reject(new Error("no events"))));
    await tick();
    expect(view.state().revision).toBe(-1);
    expect(view.occupancy().size).toBe(0);
  });

  it("stops listening when disposed, also when the subscription resolves late", async () => {
    const stop = vi.fn();
    const late = deferred<Unlisten>();
    const api = createFakeApi();
    const dispose = createRoot((d) => {
      createPluginView(api, () => WEEK, () => late.promise);
      return d;
    });
    dispose();
    late.resolve(stop);
    await tick();
    expect(stop).toHaveBeenCalledTimes(1);
    const { dispose: dispose2, source } = setup();
    await tick();
    dispose2();
    expect(source.stop).toHaveBeenCalledTimes(1);
  });

  describe("a plugin that is switched off", () => {
    const ghost = (plugin: string, key: string): Proposal => ({
      plugin,
      key,
      context_id: `proposal:${plugin}:${key}`,
      type_id: `${plugin}/task`,
      title: key,
      date: "2026-10-13",
      planned: { start: 480, end: 540 },
      plan: [],
      reason: "because",
      mode: "ghost",
      stale: false,
    });
    const sample = (enabled: boolean) => makePlugin("sample", "Sample", { enabled });
    const added = (...proposals: Proposal[]) => ({ added: proposals, updated: [], removed: [] });

    it("drops the ghosts when a state read replaces the held state with one that has none", async () => {
      let on = true;
      const pluginState = vi.fn(async () =>
        on
          ? emptyPluginsUpdate({ revision: 4, plugins: [sample(true)], proposals: added(ghost("sample", "a")) })
          : emptyPluginsUpdate({ revision: 5, plugins: [sample(false)] }),
      );
      const { view } = setup({ overrides: { pluginState } });
      await tick();
      expect(view.proposals().map((p) => p.key)).toEqual(["a"]);
      on = false;
      await view.refresh();
      expect(view.proposals()).toEqual([]);
      expect(view.ghosts().size).toBe(0);
    });

    it("draws none of its proposals even when a read still lists them, and the other plugins' stay", async () => {
      const pluginState = vi.fn(async () =>
        emptyPluginsUpdate({
          revision: 5,
          plugins: [sample(false), makePlugin("running", "Running")],
          proposals: added(ghost("sample", "a"), ghost("running", "r")),
        }),
      );
      const { view } = setup({ overrides: { pluginState } });
      await tick();
      expect(view.proposals().map((p) => p.key)).toEqual(["r"]);
    });

    it("counts no stale ghosts for it, and keeps counting those of the others", async () => {
      const pluginState = vi.fn(async () =>
        emptyPluginsUpdate({
          revision: 5,
          plugins: [sample(false), makePlugin("running", "Running")],
          proposals: added({ ...ghost("sample", "a"), stale: true }, { ...ghost("running", "r"), stale: true }),
        }),
      );
      const { view } = setup({ overrides: { pluginState } });
      await tick();
      expect(view.staleGhosts("sample")).toBe(0);
      expect(view.staleGhosts("running")).toBe(1);
    });

    it("drops the ghosts when an update switches it off, and brings them back when it is on again", async () => {
      const { view, source } = setup();
      await tick();
      source.emit(emptyPluginsUpdate({ revision: 1, plugins: [sample(true)], proposals: added(ghost("sample", "a")) }));
      expect(view.proposals().map((p) => p.key)).toEqual(["a"]);
      source.emit(emptyPluginsUpdate({ revision: 2, plugins: [sample(false)] }));
      expect(view.proposals()).toEqual([]);
      source.emit(emptyPluginsUpdate({ revision: 3, plugins: [sample(true)], proposals: added(ghost("sample", "a")) }));
      expect(view.proposals().map((p) => p.key)).toEqual(["a"]);
    });
  });
});

describe("failures of the backend", () => {
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });
  const refused: PluginEvents = async () => Promise.reject(new Error("event.listen not allowed"));

  /** A `setVisibleWindow` that refuses the first call and takes the rest. */
  const failsOnce = () => vi.fn<(from: string, to: string) => Promise<void>>().mockRejectedValueOnce(new Error("boom")).mockResolvedValue(undefined);

  /** A plugin view in (or out of) the Tauri app, with the messages it shows collected. */
  function view(inTauri: boolean, overrides: NonNullable<Parameters<typeof createFakeApi>[0]>["overrides"] = {}, events: PluginEvents = refused) {
    const messages: string[] = [];
    const api = createFakeApi({ overrides });
    const dispose = createRoot((d) => {
      createPluginView(api, () => WEEK, events, undefined, (m) => messages.push(m), () => inTauri);
      return d;
    });
    return { messages, dispose };
  }

  it("says that live updates are off when Tauri refuses the subscription, and logs it", async () => {
    const log = vi.spyOn(console, "error").mockImplementation(() => {});
    const { messages } = view(true);
    await tick();
    expect(messages).toEqual(["Live updates are off: event.listen not allowed"]);
    expect(log).toHaveBeenCalled();
  });

  it("says nothing in a plain browser or the demo, which have no event channel", async () => {
    const log = vi.spyOn(console, "error").mockImplementation(() => {});
    const { messages } = view(false, {
      pluginState: async () => Promise.reject(new Error("boom")),
      setVisibleWindow: async () => Promise.reject(new Error("boom")),
    });
    await tick();
    expect(messages).toEqual([]);
    expect(log).not.toHaveBeenCalled();
  });

  it("says that the state could not be read", async () => {
    vi.spyOn(console, "error").mockImplementation(() => {});
    const { messages } = view(true, { pluginState: async () => Promise.reject(new Error("boom")) }, quietEvents);
    await tick();
    expect(messages).toEqual(["Plugin state could not be read: boom"]);
  });

  it("stays silent once the view is gone, when a read fails late", async () => {
    const log = vi.spyOn(console, "error").mockImplementation(() => {});
    const read = deferred<PluginsUpdate>();
    const { messages, dispose } = view(true, { pluginState: () => read.promise }, quietEvents);
    await tick();
    dispose();
    read.reject(new Error("boom"));
    await tick();
    expect(messages).toEqual([]);
    expect(log).not.toHaveBeenCalled();
  });

  it("says that the window could not be sent, and sends it once more", async () => {
    vi.useFakeTimers();
    vi.spyOn(console, "error").mockImplementation(() => {});
    const setVisibleWindow = failsOnce();
    const { messages } = view(true, { setVisibleWindow }, quietEvents);
    await vi.advanceTimersByTimeAsync(0);
    expect(setVisibleWindow).toHaveBeenCalledTimes(1);
    expect(messages).toEqual(["The visible days could not be sent to the plugins: boom"]);
    await vi.advanceTimersByTimeAsync(WINDOW_RETRY_MS);
    expect(setVisibleWindow).toHaveBeenCalledTimes(2);
    expect(setVisibleWindow).toHaveBeenLastCalledWith(WEEK.from, WEEK.to);
    expect(messages).toHaveLength(1);
  });

  it("does not retry an old window once the window has moved on", async () => {
    vi.useFakeTimers();
    vi.spyOn(console, "error").mockImplementation(() => {});
    const setVisibleWindow = failsOnce();
    const [range, setRange] = createSignal<QueryRange>(WEEK);
    createRoot(() => createPluginView(createFakeApi({ overrides: { setVisibleWindow } }), range, quietEvents, undefined, () => {}, () => true));
    await vi.advanceTimersByTimeAsync(0);
    setRange({ from: "2026-10-19", to: "2026-10-26" });
    await vi.advanceTimersByTimeAsync(WINDOW_RETRY_MS * 2);
    expect(setVisibleWindow.mock.calls).toEqual([
      [WEEK.from, WEEK.to],
      ["2026-10-19", "2026-10-26"],
    ]);
  });
});
