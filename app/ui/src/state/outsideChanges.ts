/**
 * Following the database when another process writes to it (D106).
 *
 * The command line (`diurna add ...`) can add to the calendar while the app is
 * open. The backend notices (it watches SQLite's `data_version`) and pushes
 * `data:changed`; this module turns the event into what an undo does: the
 * range data, the todos, the open settings form, the collections and the
 * plugin state are read again (`reload`), the panel reads its item again (an
 * item edited outside shows the new values, a field being typed keeps its
 * draft, an item deleted outside closes the panel), the overhead presets and an
 * open search palette's answer are read again, and the Undo buttons come off
 * the toasts: a later step exists now, so each could only be refused (D87).
 *
 * The reload is ordered like an undo (see `undo.ts`): it waits for the sidebar's
 * todo writes in flight (`todosIdle`) and runs as an exclusive step of the
 * panel's action queue (`exclusive`), so it is never served before the user's
 * own write commits, and the panel does not report that write as an outside
 * change.
 *
 * The event's `newest_step` is remembered so that an undo that reverts exactly
 * that step can say it was the command line's change (see `undo.ts`), but only
 * when it is a step the app did not know: the event names the newest step,
 * which after an outside undo (or an outside commit that recorded no step) is
 * the app's own. What the app knew is the largest step it was told of
 * ({@link OutsideChanges.learn}: its own changes and undos) or an earlier event
 * named.
 *
 * @module
 */
import { isTauri } from "@tauri-apps/api/core";
import { type Accessor, createSignal, onCleanup } from "solid-js";
import { type DataChanged, type Unlisten, listenDataChanged, normalizeError } from "../lib/api";

/** Subscribes to the backend's `data:changed` events; resolves to the function that stops listening. */
export type DataEvents = (handler: (change: DataChanged) => void) => Promise<Unlisten>;

/** What a change from outside reloads; each is something the app already has. */
export interface OutsideTargets {
  /** Reload the range data, the todos, the open settings form, the collections and the plugin state. */
  reload: () => void;
  /** Read the item the panel shows again. */
  refreshPanel: () => Promise<void>;
  /** Read the overhead presets again. */
  refreshPresets: () => Promise<void>;
  /** Ask an open search palette's answered query again. */
  refreshSearch: () => void;
  /** Take the Undo button off every toast. */
  clearActions: () => void;
  /** Resolves once the sidebar's todo writes in flight have landed. */
  todosIdle: () => Promise<void>;
  /** Run a task alone on the panel's action queue (after the actions queued before it, holding back later ones). */
  exclusive: <T>(task: () => Promise<T>) => Promise<T>;
}

/** What the rest of the app reads of the outside changes. */
export interface OutsideChanges {
  /**
   * The step the command line added in the last change from outside, or `null`: none arrived yet, the newest step
   * was not new to the app (an outside undo, or a commit that recorded no step), or the history was empty.
   */
  newestStep: Accessor<number | null>;
  /** Tell that the app knows the undo step `step` (its own change or undo), so an event naming it is not the command line's. */
  learn: (step: number) => void;
}

/**
 * Listen for changes from outside and reload on each. Call it inside a
 * reactive owner: cleanup stops listening. A failure to subscribe is told to
 * `notify` (and logged) only when `inTauri()`: in a plain browser or the demo
 * there is no backend and no one to change the data.
 */
export function createOutsideChanges(
  targets: OutsideTargets,
  events: DataEvents = listenDataChanged,
  notify: (message: string) => void = () => {},
  inTauri: () => boolean = isTauri,
): OutsideChanges {
  const [newestStep, setNewestStep] = createSignal<number | null>(null);
  /** The newest step the app has been told of; a step above it is new. */
  let known = 0;
  const learn = (step: number) => {
    known = Math.max(known, step);
  };
  let alive = true;
  let unlisten: Unlisten | null = null;
  onCleanup(() => {
    alive = false;
    unlisten?.();
  });

  const onChange = (change: DataChanged) => {
    if (!alive) return;
    const step = change.newest_step;
    if (step !== null && step > known) setNewestStep(step);
    else if (step !== newestStep()) setNewestStep(null);
    if (step !== null) learn(step);
    void reloadInOrder();
  };

  /** Read everything again the way an undo does: after the todo writes in flight, alone on the panel's queue. */
  const reloadInOrder = async () => {
    try {
      await targets.todosIdle();
      await targets.exclusive(async () => {
        if (!alive) return;
        targets.reload();
        targets.clearActions();
        await targets.refreshPanel();
      });
    } catch (e) {
      console.error("Reading the changes from the command line failed", e);
    }
    if (!alive) return;
    void targets.refreshPresets();
    targets.refreshSearch();
  };

  void events(onChange)
    .then((stop) => {
      if (alive) unlisten = stop;
      else stop();
    })
    .catch((e: unknown) => {
      if (!alive || !inTauri()) return;
      const reason = normalizeError(e).message;
      console.error(`Changes from the command line are not followed: ${reason}`, e);
      notify(`Changes from the command line are not followed: ${reason}`);
    });

  return { newestStep, learn };
}
