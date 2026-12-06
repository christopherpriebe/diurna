/**
 * What the command groups of the demo api share: the state, the clock and the
 * undo history. Every mutating command calls {@link DemoContext.record}
 * *before* it changes anything, which snapshots the state under a label.
 *
 * @module
 */
import { ApiError, type Item, type Undone } from "../lib/api";
import { type Clock, type DateString, dateOf, minutesOf, today } from "../lib/dates";
import type { Moment } from "../lib/todos";
import { type DemoState } from "./store";

/** A state before one change, and what the change was. */
interface Entry {
  /** Increases with every recorded change, like the store's step id. */
  step: number;
  label: string;
  before: DemoState;
}

/** The shared parts of the demo api. */
export interface DemoContext {
  /** The state; commands mutate it in place. */
  state: DemoState;
  /** Source of "now". */
  clock: Clock;
  /** The current date. */
  today: () => DateString;
  /**
   * Today and the minutes after its local midnight (rounded up like the
   * backend's clock), from one reading, so a call that straddles midnight
   * cannot pair one day with the other day's time.
   */
  moment: () => Moment;
  /** Snapshot the state for undo; call before mutating. */
  record: (label: string) => void;
  /** Revert the latest change; resolves to its step, or `null` if there is none. */
  undo: () => Undone | null;
  /** Revert the latest change only if it is `step`; otherwise throws `undo_superseded` and changes nothing. */
  undoStep: (step: number) => Undone;
  /** The step the next undo reverts. */
  nextUndo: () => Undone | null;
  /** Label of the change the next undo reverts. */
  nextUndoLabel: () => string | null;
  /** The item with `id`, or a `not_found` error. */
  item: (id: string) => Item;
  /** Call `listener` (in a microtask, after the command that changed the state has finished) whenever the state changed. */
  onChange: (listener: () => void) => void;
  /** A new id with the given prefix. */
  newId: (prefix: string) => string;
  /** A number that grows with every change of the state (every {@link DemoContext.record} and undo): the demo's stand-in for the store's change counter. */
  version: () => number;
}

/** Create the shared context over `state`. */
export function createContext(state: DemoState, clock: Clock): DemoContext {
  const history: Entry[] = [];
  const listeners: (() => void)[] = [];
  let lastStep = 0;
  const undo = (): Undone | null => {
    const entry = history.pop();
    if (!entry) return null;
    // Restore in place: the command groups hold on to `state` itself.
    // Which plugins are installed or off, and the todo threshold, are not calendar edits: they stay as they are.
    const { roster, splitThreshold } = state;
    Object.assign(state, entry.before);
    state.roster = roster;
    state.splitThreshold = splitThreshold;
    changed();
    return { id: entry.step, label: entry.label };
  };
  // Every writer calls `record` before it mutates, so the listeners run after the write.
  let version = 0;
  const changed = () => {
    version += 1;
    queueMicrotask(() => listeners.forEach((l) => l()));
  };
  return {
    state,
    clock,
    today: () => today(clock),
    moment: () => {
      const instant = clock();
      return { today: dateOf(instant), now: Math.ceil(minutesOf(instant)) };
    },
    record: (label) => {
      history.push({ step: ++lastStep, label, before: structuredClone(state) });
      changed();
    },
    undo,
    undoStep: (step) => {
      const undone = history.at(-1)?.step === step ? undo() : null;
      if (!undone) throw new ApiError("undo_superseded", `step ${step} is no longer the latest change: a later change came first`);
      return undone;
    },
    nextUndo: () => {
      const newest = history.at(-1);
      return newest ? { id: newest.step, label: newest.label } : null;
    },
    onChange: (listener) => void listeners.push(listener),
    nextUndoLabel: () => history.at(-1)?.label ?? null,
    item: (id) => {
      const item = state.items.find((i) => i.id === id);
      if (!item) throw new ApiError("not_found", `no item ${id}`);
      return item;
    },
    newId: (prefix) => `${prefix}-${++state.counter}`,
    version: () => version,
  };
}
