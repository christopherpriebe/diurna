/**
 * The proposal screens (2c): which ghosts are on screen, the one whose card is
 * open, and accept, edit and dismiss on it.
 *
 * - The proposals live in the plugin state; this module reads them from
 *   `PluginView` and never keeps a copy, so a proposal a plugin withdraws (an
 *   event) closes its card by itself.
 * - `G` steps through the ghosts on screen in time order. A standing proposal
 *   (a night of sleep) is not stepped to but can be opened by selecting it;
 *   logging its actual accepts it with that actual.
 * - Every command returns a revision and a diff; the diff goes to the plugin
 *   state, which ignores it if an event already moved past that revision (D28).
 *   The item the proposal became shows up through the range reload.
 * - One command runs at a time: a second key press while one is in flight is
 *   ignored, so a proposal is never accepted twice.
 *
 * @module
 */
import { type Accessor, createEffect, createMemo, createSignal, on } from "solid-js";
import { type Api, type ItemEdit, type Proposal, type ProposalDiff, type ProposalRef, type Span, normalizeError } from "../lib/api";
import { resolveActual } from "../lib/actual";
import type { PluginState } from "../lib/pluginState";
import { previousNightSpan } from "../lib/nights";
import type { DateString, Minutes } from "../lib/dates";
import { occurrenceKey } from "../lib/detailLabel";
import { findOccurrence, focusCalendar, focusOccurrence } from "../lib/focus";
import { CARD_ID, type StripSummary, isStale, refKey, stepFocus, stripSummary, visibleGhosts } from "../lib/proposals";
import type { ViewMode } from "../lib/view";
import type { NightQuery, NightTarget, Nights } from "./nights";
import type { PluginView } from "./plugins";
import { type ChangeToasts, announceChange } from "./toasts";

/** The proposal screens' state and actions. */
export interface Proposals {
  /** The ghosts on screen (none in the month view), in time order. */
  visible: Accessor<Proposal[]>;
  /** What the strip says about {@link Proposals.visible}. */
  strip: Accessor<StripSummary>;
  /** The proposal whose card is open, or `null`. */
  focused: Accessor<Proposal | null>;
  /** `id@date` of the focused proposal, for the grid to ring it. */
  focusedKey: Accessor<string | null>;
  /** 1-based position of the focused ghost among {@link Proposals.visible}, or `null` (a standing proposal has none). */
  position: Accessor<number | null>;
  /** The card shows the edit form. */
  editing: Accessor<boolean>;
  /** A command is in flight; the others wait. */
  busy: Accessor<boolean>;
  /** Open the card of the proposal with this context id (a selection on the grid). Returns whether there is one. */
  open: (contextId: string) => boolean;
  /** Open the next ghost (`1`) or the previous one (`-1`) and focus it on the grid. */
  step: (dir: 1 | -1) => void;
  /** Close the card; with `restoreFocus`, focus goes back to the ghost it belonged to. */
  close: (restoreFocus?: boolean) => void;
  /** Show the edit form on the card; `false` when no card is open. */
  startEdit: () => boolean;
  /** Back from the edit form to the card. */
  cancelEdit: () => void;
  /** Accept the focused proposal, with `actual` logged in the same step (standing proposals). Resolves to whether it worked. */
  accept: (actual?: Span | null) => Promise<boolean>;
  /**
   * Log what happened on the focused standing night from two typed clock times
   * (minutes from midnight): accepts it with that actual (the start snaps to the
   * day closest to the plan, the end wraps forward). An early-morning start on
   * tonight's night belongs to last night when that has no actual (D52): then
   * last night is logged instead, accepted if it is a proposal, and shown.
   */
  logActual: (start: Minutes, end: Minutes) => Promise<boolean>;
  /** What to tell the user about a start typed now for the focused night (D52): that it logs last night, or that last night is logged and this would be after now; `null` for nothing. */
  startNote: (start: Minutes) => string | null;
  /**
   * Accept any proposal `p` (not only the focused one), with `actual` logged in
   * the same step. Resolves to the id of the item it became, or `null` when it
   * failed or another command is in flight (a toast says so either way). Used by the panel
   * to log on a proposal that is last night's.
   */
  acceptFor: (p: Proposal, actual: Span | null) => Promise<string | null>;
  /** Accept the focused proposal with this edit, atomically (`edit_proposal`). */
  edit: (edit: ItemEdit) => Promise<boolean>;
  /** Dismiss the focused proposal. */
  dismiss: () => Promise<boolean>;
  /** Accept every ghost on screen that is not stale, one after another; one toast says how it went. */
  acceptAll: () => Promise<void>;
}

/** What the proposal screens use of the rest of the app. */
export interface ProposalTargets {
  /** The plugin state, which holds the proposals. */
  plugins: Pick<PluginView, "state" | "applyResult" | "isBackground">;
  /** Which night a start belongs to (D52). */
  nights: Pick<Nights, "previous" | "note">;
  /** Show the stored item on this day in the detail panel (last night, once it was logged). */
  openStored: (itemId: string, date: DateString) => void;
  /** The shown dates and the view mode. */
  view: { days: Accessor<readonly DateString[]>; mode: Accessor<ViewMode> };
  /** Reload the visible range (and what depends on it) after an item was created. */
  reload: () => void;
  /** Where outcomes are announced; a change that was made comes with Undo where the app provides it. */
  toasts: ChangeToasts;
}

/** The toast after `acceptAll`: what was accepted and how many stale proposals were left out. */
function acceptAllMessage(accepted: readonly Proposal[], staleSkipped: number): string {
  const stale = staleSkipped > 0 ? ` (${staleSkipped} stale skipped)` : "";
  // Each accept is its own undo step.
  return accepted.length === 1
    ? `Accepted: ${accepted[0]?.title}${stale}`
    : `Accepted ${accepted.length} proposals${stale} · undo reverts one at a time`;
}

/** The toast after a dismiss. A plugin that is switched off keeps no record of it: the ghost is only taken off the screen. */
function dismissMessage(p: Proposal, state: PluginState): string {
  const off = state.plugins.some((plugin) => plugin.id === p.plugin && !plugin.enabled);
  return off ? `Removed: ${p.title} (its plugin is off)` : `Dismissed: ${p.title}`;
}

/** Create the proposal screens' state over `api`. Call it inside a reactive owner. */
export function createProposals(
  api: Pick<Api, "acceptProposal" | "dismissProposal" | "editProposal" | "setActual">,
  targets: ProposalTargets,
): Proposals {
  const { plugins, view, toasts } = targets;
  const [ref, setRef] = createSignal<ProposalRef | null>(null);
  const [editing, setEditing] = createSignal(false);
  const [busy, setBusy] = createSignal(false);

  const visible = createMemo(() => (view.mode() === "month" ? [] : visibleGhosts(plugins.state().proposals, view.days(), plugins.isBackground)));
  const strip = createMemo(() => stripSummary(visible(), plugins.state()));
  const focused = createMemo(() => {
    const current = ref();
    return current ? (plugins.state().proposals.find((p) => refKey(p) === refKey(current)) ?? null) : null;
  });
  const position = createMemo(() => {
    const current = focused();
    const at = current ? visible().findIndex((p) => refKey(p) === refKey(current)) : -1;
    return at < 0 ? null : at + 1;
  });

  const close = (restoreFocus = false) => {
    const open = focused();
    // Focus goes back only from where the card took it: inside the card or on the ghost. Anywhere else the user has moved on.
    const active = document.activeElement;
    const ghost = open ? findOccurrence(open.context_id, open.date) : null;
    const held = active !== null && (document.getElementById(CARD_ID)?.contains(active) === true || active === ghost);
    setRef(null);
    setEditing(false);
    if (restoreFocus && open && held) focusOccurrence(open.context_id, open.date);
  };
  // The proposal went away (a plugin withdrew it, or an update replaced it): nothing to show a card for.
  createEffect(() => {
    if (ref() && !focused()) close();
  });
  // Another range: the card would point at something that is no longer on screen. Keyed by the days themselves, so a move that shows the same days (Today within the week) keeps it.
  const shown = createMemo(() => `${view.mode()}|${view.days().join()}`);
  createEffect(on(shown, () => close(), { defer: true }));

  /** Whether `p` is still on offer exactly as it was shown, and not stale. */
  const stillOffered = (p: Proposal): boolean => {
    const now = plugins.state().proposals.find((q) => refKey(q) === refKey(p));
    return now !== undefined && JSON.stringify(now) === JSON.stringify(p) && !isStale(now, plugins.state());
  };

  const show = (p: Proposal) => {
    setRef({ plugin: p.plugin, key: p.key });
    setEditing(false);
  };

  /**
   * Run one command on `p`: merge its result into the plugin state, close the
   * card if it was on `p`, reload the range for the item that was created.
   * A failure is reported and leaves the card as it is. Resolves to the
   * command's result, or `null` when it failed.
   */
  const run = async <R extends { diff: ProposalDiff; revision: number }>(
    p: Proposal,
    command: () => Promise<R>,
    created: boolean,
    failure: string,
  ): Promise<R | null> => {
    try {
      const result = await command();
      plugins.applyResult(result.diff, result.revision);
      const open = ref();
      if (open && refKey(open) === refKey(p)) {
        close();
        focusCalendar();
      }
      if (created) targets.reload();
      return result;
    } catch (e) {
      toasts.show(`${failure} "${p.title}": ${normalizeError(e).message}`, "danger");
      return null;
    }
  };

  /** Run `act` unless a command is in flight; `fallback` is the answer when it does not run. */
  const exclusively = async <T>(act: () => Promise<T>, fallback: T): Promise<T> => {
    if (busy()) return fallback;
    setBusy(true);
    try {
      return await act();
    } finally {
      setBusy(false);
    }
  };

  /** Run `act` on the focused proposal unless a command is in flight. */
  const onFocused = async (act: (p: Proposal) => Promise<boolean>): Promise<boolean> => {
    const p = focused();
    return p ? exclusively(() => act(p), false) : false;
  };

  /** Accept `p` with `actual` (a command of its own: see {@link Proposals.acceptFor}). */
  const accepting = async (p: Proposal, actual: Span | null): Promise<string | null> => {
    const result = await run(p, () => api.acceptProposal(p.plugin, p.key, actual), true, "Could not accept");
    if (result) announceChange(toasts, `Accepted: ${p.title}`, result.undo_step);
    return result?.item_id ?? null;
  };

  /** The night rule's view of the standing night `p`: it has no actual, or it would not be standing. */
  const query = (p: Proposal): NightQuery => ({ date: p.date, typeId: p.type_id, plannedStart: p.planned.start, hasActual: false });

  /** Log `span` on the stored night `target` as asked for from the card of `from`. Resolves to its id, or `null` when it failed (a toast says so). */
  const logStored = async (from: Proposal, target: Extract<NightTarget, { kind: "stored" }>, span: Span): Promise<string | null> => {
    try {
      await api.setActual(target.itemId, target.date, span.start, span.end);
    } catch (e) {
      toasts.show(`Could not log "${from.title}": ${normalizeError(e).message}`, "danger");
      return null;
    }
    targets.reload();
    return target.itemId;
  };

  /** Log last night, `target`, as asked for from the card of tonight's: the card closes and last night is shown. */
  const logOnPrevious = async (from: Proposal, target: NightTarget, start: Minutes, end: Minutes): Promise<boolean> => {
    // The start is known to be the morning after last night's date: no nearest-frame snapping.
    const span = previousNightSpan(start, end);
    const itemId = target.kind === "proposal" ? await accepting(target.proposal, span) : await logStored(from, target, span);
    if (itemId === null) return false;
    close();
    targets.openStored(itemId, target.date);
    return true;
  };

  return {
    visible,
    strip,
    focused,
    focusedKey: () => {
      const p = focused();
      return p ? occurrenceKey(p.context_id, p.date) : null;
    },
    position,
    editing,
    busy,
    open: (contextId) => {
      const p = plugins.state().proposals.find((q) => q.context_id === contextId);
      if (p) show(p);
      return p !== undefined;
    },
    step: (dir) => {
      const next = stepFocus(visible(), ref(), dir);
      if (!next) return;
      show(next);
      focusOccurrence(next.context_id, next.date);
    },
    close,
    startEdit: () => {
      if (!focused() || busy()) return false;
      setEditing(true);
      return true;
    },
    cancelEdit: () => setEditing(false),
    accept: (actual = null) => onFocused(async (p) => (await accepting(p, actual)) !== null),
    logActual: (start, end) =>
      onFocused(async (p) => {
        const target = targets.nights.previous(query(p), start);
        if (target) return logOnPrevious(p, target, start, end);
        return (await accepting(p, resolveActual(start, end, p.planned.start))) !== null;
      }),
    startNote: (start) => {
      const p = focused();
      return p ? targets.nights.note(query(p), start) : null;
    },
    acceptFor: (p, actual) => {
      if (busy()) {
        toasts.show("Another proposal is still being saved. Try again in a moment.", "danger");
        return Promise.resolve(null);
      }
      return exclusively(() => accepting(p, actual), null);
    },
    edit: (change) =>
      onFocused(async (p) => {
        const result = await run(p, () => api.editProposal(p.plugin, p.key, change, null), true, "Could not accept");
        if (result) announceChange(toasts, `Accepted with your edit: ${change.title ?? p.title}`, result.undo_step);
        return result !== null;
      }),
    dismiss: () =>
      onFocused(async (p) => {
        const result = await run(p, () => api.dismissProposal(p.plugin, p.key), false, "Could not dismiss");
        // A dismissal records a step, except for a plugin that is off (the ghost is only taken off the screen): then `undo_step` is null and there is no Undo.
        if (result) announceChange(toasts, dismissMessage(p, plugins.state()), result.undo_step);
        return result !== null;
      }),
    acceptAll: async () => {
      if (busy()) return;
      const all = visible();
      const targetsNow = all.filter((p) => !isStale(p, plugins.state()));
      if (all.length === 0) return;
      if (targetsNow.length === 0) {
        toasts.show("Stale proposals are not accepted all at once; review them one by one");
        return;
      }
      setBusy(true);
      const accepted: Proposal[] = [];
      let lastStep: number | null = null;
      try {
        for (const p of targetsNow) {
          // Events land between the accepts: a proposal that was withdrawn, changed or turned stale since is not what the user saw.
          if (!stillOffered(p)) continue;
          const result = await run(p, () => api.acceptProposal(p.plugin, p.key, null), false, "Could not accept");
          if (result === null) continue;
          accepted.push(p);
          lastStep = result.undo_step;
        }
      } finally {
        setBusy(false);
      }
      if (accepted.length === 0) return;
      targets.reload();
      const message = acceptAllMessage(accepted, all.length - targetsNow.length);
      // Each accept is its own step: Undo is offered only when one was accepted, since it would revert the last of several.
      if (accepted.length === 1) announceChange(toasts, message, lastStep);
      else toasts.show(message);
    },
  };
}
