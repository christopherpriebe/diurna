/**
 * The selection and load state of the item detail panel: which occurrence is
 * shown, the stored item and the logged data behind it, the scope of the next
 * edit, the latest error and where focus goes. The actions that change items
 * are not here; they run through `detailQueue` and settle back through the
 * `settle*` methods of {@link PanelState}.
 *
 * ## State model
 *
 * - `selection` is the occurrence shown; `null` means the panel is closed.
 *   `item` is the stored item read for it, or `null` while that read is
 *   pending or failed. Invariant: `item`, when set, has the id of
 *   `selection`; opening another item clears it so a stale one is never shown.
 * - `generation` counts the times the user moved the panel to another
 *   occurrence or closed it. The action queue compares it to tell that the
 *   user has moved on while an action waited or ran. An action's own
 *   re-selection (a detached or split item) keeps the generation.
 * - `loads` numbers the reads of the stored item. A read shows its result
 *   only if it is still the latest and the selection still has its id.
 *   Closing the panel and settling an action also advance the counter, which
 *   discards reads still in flight (they would bring back an older item).
 * - `logged` is what is recorded for the selected occurrence besides the item:
 *   its actual and its notes. It is read after the item (the notes read
 *   depends on whether the item repeats) under the same `loads` number, so it
 *   is shown only if the item is. `null` until read, and again whenever the
 *   selection moves to another occurrence, so a stale one is never shown.
 *   The plugins' field values for the occurrence are read with them
 *   (`logged.fields`), so every settle, undo refresh and reload shows the
 *   stored values. The timer needs no state of its own: it is `item.running`.
 *
 * The input side of the same problem (what a field may overwrite or commit)
 * is described in `CommitInput`.
 *
 * @module
 */
import { type Accessor, batch, createSignal } from "solid-js";
import { type Api, type Item, type PluginData, type Scope, type Span, normalizeError } from "../lib/api";
import type { DateString } from "../lib/dates";
import { occurrenceKey } from "../lib/detailLabel";
import { focusCalendar, focusIsLost, focusOccurrence, focusReplacement, occurrenceHasFocus } from "../lib/focus";
import type { ViewState } from "./view";

/** One occurrence of an item: what the detail panel shows. */
export interface Selection {
  itemId: string;
  date: DateString;
}

/** Whether two selections are the same occurrence. */
export function sameOccurrence(a: Selection, b: Selection): boolean {
  return occurrenceKey(a.itemId, a.date) === occurrenceKey(b.itemId, b.date);
}

/** What is recorded for the selected occurrence besides the item itself. */
export interface Logged {
  /** The logged actual (not the running timer, which is on the item), if any. */
  actual: Span | null;
  /** The item's note, or the series' note of a repeating item; empty if none. */
  note: string;
  /** The note for the selected day of a repeating item; empty if none, and always empty for a one-off. */
  dayNote: string;
  /** The plugin field values of the occurrence (a day's value over the series', as the backend merges them); empty if the read failed. */
  fields: PluginData[];
  /** The series-level values of a repeating item's fields (no day's overrides), to tell where a shown value comes from; empty for a one-off or if the read failed. */
  seriesFields: PluginData[];
  /** Why the plugin fields could not be read (the panel then has no overhead or plugin editor), or `null`. */
  fieldsError: string | null;
}

/** Options of {@link PanelState.open}. */
export interface OpenOptions {
  /** Move focus into the panel; defaults to `true`. Quick-add passes `false` to keep the command line. */
  focus?: boolean;
}

/** The stored item and the day an action settled on; `item` is `null` when the panel should close instead. */
export interface Target {
  item: Item | null;
  date: DateString;
}

/** The state of the panel and the ways to move it; see the module overview. */
export interface PanelState {
  /** The occurrence shown, or `null` when the panel is closed. */
  selection: Accessor<Selection | null>;
  /** `id@date` of the selection, for the grids to highlight, or `null`. */
  selectedKey: Accessor<string | null>;
  /** The stored item (or series) of the selection; `null` while it loads. */
  item: Accessor<Item | null>;
  /** The actual and notes of the selection; `null` while they load. */
  logged: Accessor<Logged | null>;
  /** Which occurrences of a series the next edit reaches; resets to `this` on a new selection. */
  scope: Accessor<Scope>;
  /** Choose the scope of the next edits. */
  setScope: (scope: Scope) => void;
  /** Message of the latest failed action, or `null`. */
  error: Accessor<string | null>;
  /** Show (or with `null` clear) an error message. */
  setError: (message: string | null) => void;
  /** Whether focus should move into the panel. */
  focusPending: Accessor<boolean>;
  /** Called by the panel after it moved focus. */
  focusHandled: () => void;
  /** Times the user moved the panel to another occurrence or closed it. */
  generation: () => number;
  /** Open an occurrence; resets the scope if it differs from the current one. */
  open: (itemId: string, date: DateString, options?: OpenOptions) => void;
  /** Close the panel and give focus back to the item it was opened from. */
  close: () => void;
  /** Read the stored item, its actual and notes, and show them, unless the selection moved on meanwhile. */
  load: (sel: Selection) => Promise<void>;
  /**
   * Reload the range and show `target` after an action that started from
   * `from`: select its day, close if it has no item, else show the item and
   * read its logged data. With `resetScope` the scope goes back to `this`. `hadFocus` says whether the box of `from` had focus
   * before the action (see `Next.hadFocus`); without it the box is looked at now.
   */
  settle: (from: Selection, target: Target, resetScope: boolean, hadFocus?: boolean) => Promise<void>;
  /** Reload the range and close the panel after the item went away (skipped, deleted, or ended before the day). */
  settleGone: () => void;
  /**
   * Show `shown` although its item could not be read after an action. The api
   * acted on that item (the copy of a This-day edit), so that is what to
   * show, not the old one; reading it again reports why it failed.
   */
  settleUnread: (from: Selection, shown: Selection, resetScope: boolean) => Promise<void>;
}

/**
 * Create the panel state. `view` moves the calendar to the day an action
 * settled on, and `data` is reloaded whenever an action changed something.
 */
export function createPanelState(
  api: Api,
  view: Pick<ViewState, "select">,
  data: { reload: () => Promise<unknown> | void },
): PanelState {
  const [selection, setSelection] = createSignal<Selection | null>(null);
  const [item, setItem] = createSignal<Item | null>(null);
  const [scope, setScope] = createSignal<Scope>("this");
  const [logged, setLogged] = createSignal<Logged | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  const [focusPending, setFocusPending] = createSignal(false);
  const selectedKey = () => {
    const s = selection();
    return s ? occurrenceKey(s.itemId, s.date) : null;
  };
  /** The element that had focus when the panel opened, to give focus back to if its item is gone. */
  let opener: HTMLElement | null = null;
  let loads = 0;
  let generation = 0;

  /** Read the actual and notes of `sel` for `loaded` and show them, if `request` is still the latest read. */
  const loadLogged = async (request: number, sel: Selection, loaded: Item): Promise<void> => {
    let fieldsError: string | null = null;
    // The plugin fields are an addition to the core panel: if they cannot be read, the rest still shows, with a note.
    const fieldsOr = (read: Promise<PluginData[]>): Promise<PluginData[]> =>
      read.catch((e): PluginData[] => {
        fieldsError ??= normalizeError(e).message;
        return [];
      });
    const [actual, note, dayNote, fields, seriesFields] = await Promise.all([
      api.getActual(sel.itemId, sel.date),
      api.getNote(sel.itemId, null),
      loaded.recur ? api.getNote(sel.itemId, sel.date) : null,
      fieldsOr(api.pluginFields(sel.itemId, sel.date)),
      loaded.recur ? fieldsOr(api.pluginFields(sel.itemId, null)) : [],
    ]);
    if (request !== loads || selectedKey() !== occurrenceKey(sel.itemId, sel.date)) return;
    setLogged({ actual, note: note ?? "", dayNote: dayNote ?? "", fields, seriesFields, fieldsError });
  };

  const load = async (sel: Selection): Promise<void> => {
    const request = ++loads;
    try {
      const loaded = await api.getItem(sel.itemId);
      if (request !== loads || selection()?.itemId !== sel.itemId) return;
      if (!loaded) return closePanel(false);
      setItem(loaded);
      await loadLogged(request, sel, loaded);
    } catch (e) {
      if (request === loads) setError(normalizeError(e).message);
    }
  };

  const open = (itemId: string, date: DateString, options: OpenOptions = {}) => {
    const next = { itemId, date };
    const wasOpen = selection() !== null;
    batch(() => {
      if (selectedKey() !== occurrenceKey(itemId, date)) {
        generation++;
        setScope("this");
        setError(null);
        setLogged(null);
        if (item()?.id !== itemId) setItem(null);
      }
      setSelection(next);
      if (options.focus !== false) setFocusPending(true);
    });
    if (!wasOpen) opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    void load(next);
  };

  /** Close the panel; with `restoreFocus`, focus goes back to the item that opened it. */
  function closePanel(restoreFocus = true): void {
    const sel = selection();
    batch(() => {
      generation++;
      loads++;
      setSelection(null);
      setItem(null);
      setLogged(null);
      setError(null);
      setFocusPending(false);
    });
    if (!restoreFocus || !sel) return;
    if (focusOccurrence(sel.itemId, sel.date)) return;
    if (opener?.isConnected) opener.focus();
    else focusCalendar();
  }

  /**
   * Close after the item went away. Focus goes to the calendar only if it was where the closing takes it from: inside the
   * panel, on the gone item's box or on nothing (the page itself). A user who is typing in the command line, a Settings field
   * or the search palette is left where they are, since the change came from elsewhere and not from them (D109).
   */
  const closeGone = () => {
    const sel = selection();
    const at = document.activeElement;
    const takenFrom =
      focusIsLost() ||
      (at instanceof Element && at.closest('aside[aria-label="Item details"]') !== null) ||
      (sel !== null && occurrenceHasFocus(sel.itemId, sel.date));
    closePanel(false);
    if (takenFrom) focusCalendar();
  };

  const settleGone = () =>
    batch(() => {
      data.reload();
      closeGone();
    });

  const settle = async (from: Selection, target: Target, resetScope: boolean, hadFocus?: boolean): Promise<void> => {
    const shownItem = target.item;
    // A series occurrence that an edit detached becomes a copy with a new id, and the box that had focus goes: remember that it had it.
    const boxHadFocus = hadFocus ?? occurrenceHasFocus(from.itemId, from.date);
    const landed: { promise?: Promise<unknown> | void } = {};
    const request = batch(() => {
      landed.promise = data.reload();
      const read = ++loads; // loads still in flight would bring back an older item
      if (target.date !== from.date) view.select(target.date);
      if (!shownItem) {
        closeGone();
        return null;
      }
      if (resetScope) setScope("this");
      const shown = { itemId: shownItem.id, date: target.date };
      if (!sameOccurrence(shown, from)) setLogged(null);
      setSelection(shown);
      setItem(shownItem);
      return read;
    });
    if (request !== null && shownItem) {
      await loadLogged(request, { itemId: shownItem.id, date: target.date }, shownItem);
      // The box that is shown now (a copy's, a new day's, or the same one drawn again by the reload) exists once the reloaded range is on
      // screen; focus goes to it if it is lost, so it follows the occurrence unless it was moved on meanwhile (D109, D117).
      if (boxHadFocus) {
        await landed.promise;
        focusReplacement(shownItem.id, target.date);
      }
    }
  };

  const settleUnread = async (from: Selection, shown: Selection, resetScope: boolean): Promise<void> => {
    batch(() => {
      if (shown.date !== from.date) view.select(shown.date);
      if (resetScope) setScope("this");
      setSelection(shown);
      setItem(null);
      setLogged(null);
    });
    await load(shown);
  };

  return {
    selection,
    selectedKey,
    item,
    logged,
    scope,
    setScope,
    error,
    setError,
    focusPending,
    focusHandled: () => setFocusPending(false),
    generation: () => generation,
    open,
    close: () => closePanel(),
    load,
    settle,
    settleGone,
    settleUnread,
  };
}
