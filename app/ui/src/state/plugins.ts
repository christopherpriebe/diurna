/**
 * The plugin state the views draw: overhead, sleep bands and warnings. It
 * tells the backend which days are on screen (`setVisibleWindow`), reads the
 * whole state once the subscription to `plugins:update` is active (so no event
 * falls into a gap) and merges every event by the rules in `lib/pluginState`.
 * An event older than what was applied is dropped and `plugin_state` is read
 * again to catch up on what it carried.
 *
 * Everything here is decoration of the calendar: when the backend cannot
 * answer, the last good state stays and the calendar works without it. Inside
 * the Tauri app such a failure is also reported (see {@link createPluginView}),
 * since the views would otherwise silently stop following the plugins.
 *
 * @module
 */
import { isTauri } from "@tauri-apps/api/core";
import { type Accessor, createEffect, createMemo, createSignal, on, onCleanup } from "solid-js";
import { type Api, type DayWarning, type ItemOccupancy, type PluginWarning, type PluginsUpdate, type Proposal, type ProposalDiff, type Unlisten, type Warning, listenPluginsUpdate, normalizeError } from "../lib/api";
import type { DateString } from "../lib/dates";
import {
  EMPTY_PLUGIN_STATE,
  type PluginState,
  applyResult,
  applyUpdate,
  backgroundTypes,
  occupancyFor,
  warningsFor,
  dayWarningsFor,
  pluginWarningsFor,
} from "../lib/pluginState";
import { type GhostInfo, ghostInfos, isStale } from "../lib/proposals";
import { type QueryRange, sameRange } from "../lib/view";

/** The default for no hidden plugins. */
const NO_PLUGINS: ReadonlySet<string> = new Set();

/** How long to wait before telling the backend the window again after it failed to take it. */
export const WINDOW_RETRY_MS = 1000;

/** Subscribes to the backend's plugin updates; resolves to the function that stops listening. */
export type PluginEvents = (handler: (update: PluginsUpdate) => void) => Promise<Unlisten>;

/** What the views read of the plugin system. */
export interface PluginView {
  /** The merged plugin state. */
  state: Accessor<PluginState>;
  /** Occupancy of the days on screen by `itemId@date`; empty until the plugins have computed it for them. */
  occupancy: Accessor<ReadonlyMap<string, ItemOccupancy>>;
  /** Whether an item type is drawn on the background layer (a night of sleep), by the plugin list. */
  isBackground: (typeId: string) => boolean;
  /** The proposals on offer (standing ones are drawn like plans). */
  proposals: Accessor<Proposal[]>;
  /** How the grid draws each proposal, by `occurrenceKey(context_id, date)`: who proposed it, whether it is stale. */
  ghosts: Accessor<ReadonlyMap<string, GhostInfo>>;
  /** The warnings of the plugins about one occurrence, worst first. */
  warnings: (itemId: string, date: DateString) => Warning[];
  /** The warnings of the plugins about one day, worst first; shown in the day's header. */
  dayWarnings: (date: DateString) => DayWarning[];
  /** The warnings of a plugin's rules about the plugin itself, worst first; shown in its block in Settings. */
  pluginWarnings: (plugin: string) => PluginWarning[];
  /** Read the whole state again (the Settings screen does when it opens, and after a retry). A failure keeps what is held and is reported like the one at start-up. */
  refresh: () => Promise<void>;
  /** How many ghosts of `plugin` are stale, whether or not they are hidden. */
  staleGhosts: (plugin: string) => number;
  /**
   * Merge the result of accepting, editing or dismissing a proposal: its diff
   * (the proposal is in `removed`) is applied unless an event already moved
   * the state past `revision`.
   */
  applyResult: (diff: ProposalDiff, revision: number) => void;
}

/**
 * Create the plugin view for the days in `window` (the range the calendar
 * loads). Call it inside a reactive owner; `events` defaults to Tauri's.
 * The stale ghosts of the plugins in `hiddenStale`, and the proposals of plugins
 * that are switched off, are left out of `state` (and so of everything drawn
 * from it).
 *
 * A failure of the backend is told to `notify` (and logged), but only inside the
 * Tauri app (`inTauri`): in a plain browser or the demo there is no backend to
 * fail, and saying so on every start would be noise. Inside the app a failure is
 * not decoration: without the event channel, or without the window, the views
 * silently stop following the plugins.
 */
export function createPluginView(
  api: Api,
  window: Accessor<QueryRange>,
  events: PluginEvents = listenPluginsUpdate,
  hiddenStale: Accessor<ReadonlySet<string>> = () => NO_PLUGINS,
  notify: (message: string) => void = () => {},
  inTauri: () => boolean = isTauri,
): PluginView {
  const [held, setState] = createSignal<PluginState>(EMPTY_PLUGIN_STATE);
  let alive = true;
  let unlisten: Unlisten | null = null;
  onCleanup(() => {
    alive = false;
    unlisten?.();
  });

  /** Tells the user (and the console) that `what` failed, when there is a Tauri backend to blame and the view is still in use. */
  const problem = (what: string, error: unknown) => {
    if (!alive || !inTauri()) return;
    const reason = normalizeError(error).message;
    console.error(`${what}: ${reason}`, error);
    notify(`${what}: ${reason}`);
  };

  const merge = (update: PluginsUpdate, source: "event" | "state") => {
    if (!alive) return;
    // A read of the whole state lists every proposal as added: it replaces the held ones; an event is a diff.
    const applied = applyUpdate(held(), update, source === "state");
    if (applied.dropped) {
      if (source === "event") void catchUp();
      return;
    }
    setState(applied.state);
  };
  /** Reads the whole state. A read that is itself older than the state is dropped without another read. */
  const catchUp = async () => {
    try {
      merge(await api.pluginState(), "state");
    } catch (e) {
      // Keep what is held; the next event brings the state up to date.
      problem("Plugin state could not be read", e);
    }
  };

  void events((update) => merge(update, "event"))
    .then((stop) => {
      if (alive) unlisten = stop;
      else stop();
    })
    .catch((e) => {
      // No event channel: the state is read once below. In a plain browser that is expected; in the app it means
      // Tauri refused the subscription (a missing capability), and the views would stop following the plugins.
      problem("Live updates are off", e);
    })
    .then(catchUp);

  let retry: ReturnType<typeof setTimeout> | undefined;
  onCleanup(() => clearTimeout(retry));
  /** The send in flight, if any: a window chosen meanwhile waits for it, so the backend gets the windows in the order they were chosen and the last one wins; one that is no longer the window by then is skipped. */
  let pending: Promise<void> | null = null;
  /** Tells the backend the window; if it fails, once more after {@link WINDOW_RETRY_MS} unless the window moved on (a new window is sent anyway). */
  const send = (range: QueryRange, again: boolean) => {
    const run = async () => {
      // A window that waited and has been replaced since is not worth a call: the backend would only compute it to drop it.
      if (!sameRange(window(), range)) return;
      try {
        await api.setVisibleWindow(range.from, range.to);
      } catch (e) {
        problem("The visible days could not be sent to the plugins", e);
        if (!again) return;
        retry = setTimeout(() => {
          if (alive && sameRange(window(), range)) send(range, false);
        }, WINDOW_RETRY_MS);
      }
    };
    // With nothing in flight the call goes out at once (the first window must reach the backend before the state is read).
    const mine: Promise<void> = pending ? pending.then(run) : run();
    pending = mine;
    void mine.then(() => {
      if (pending === mine) pending = null;
    });
  };
  createEffect(
    on(window, (range) => {
      clearTimeout(retry);
      send(range, true);
    }),
  );

  // The plugins the list says are switched off.
  const off = createMemo(() => new Set(held().plugins.filter((p) => !p.enabled).map((p) => p.id)));

  // What the views see: the held state without the proposals of a plugin the list says is switched off (the backend drops them when
  // it is switched off; this keeps one that arrives or lingers from being drawn, and nobody can act on it), and without the stale
  // ghosts of the plugins the user hid.
  const state = createMemo<PluginState>(() => {
    const hidden = hiddenStale();
    if (hidden.size === 0 && off().size === 0) return held();
    const proposals = held().proposals.filter(
      (p) => !off().has(p.plugin) && !(p.mode === "ghost" && hidden.has(p.plugin) && isStale(p, held())),
    );
    return { ...held(), proposals };
  });
  const background = createMemo(() => backgroundTypes(state().plugins));
  const occupancy = createMemo(() => occupancyFor(state().occupancy, window()));
  return {
    state,
    occupancy,
    proposals: createMemo(() => state().proposals),
    ghosts: createMemo(() => ghostInfos(state().proposals, state())),
    isBackground: (typeId) => background().has(typeId),
    warnings: (itemId, date) => warningsFor(state().warnings, itemId, date),
    dayWarnings: (date) => dayWarningsFor(state().dayWarnings, date),
    pluginWarnings: (plugin) => pluginWarningsFor(state().pluginWarnings, plugin),
    refresh: catchUp,
    // From `held`, not `state`: the ghosts the user hid still count. A plugin that is switched off has none.
    staleGhosts: (plugin) => (off().has(plugin) ? 0 : held().proposals.filter((p) => p.plugin === plugin && p.mode === "ghost" && isStale(p, held())).length),
    applyResult: (diff, revision) => {
      if (alive) setState((current) => applyResult(current, diff, revision));
    },
  };
}
