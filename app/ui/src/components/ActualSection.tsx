import { type Accessor, Show, createEffect, createMemo, createSignal, createUniqueId, on } from "solid-js";
import type { Item, Span } from "../lib/api";
import { type DateString, daysBetween, formatDayShort, minutesOf, today } from "../lib/dates";
import { nightLabel, timedLastNightLabel } from "../lib/nights";
import { elapsedMinutes, runningSpan, timerOn } from "../lib/running";
import { formatTime, otherDay } from "../lib/time";
import { COMMIT_SETTLE_MS, formatDuration, fromTimeInput, toTimeInput } from "../lib/timeInput";
import type { Detail } from "../state/detail";
import { Button } from "./Button";
import { CommitInput } from "./CommitInput";
import { DetailField } from "./DetailField";
import { Kbd } from "./Kbd";

/** Props for {@link ActualSection}. */
export interface ActualSectionProps {
  /** The actions of the selection that the section uses. */
  detail: Pick<Detail, "setActual" | "clearActual" | "startTimer" | "stopTimer" | "startNote" | "lastNightTimer" | "afterNowNote" | "open">;
  /** The stored item or series of the selection. */
  item: Item;
  /** The shown occurrence's day. */
  date: DateString;
  /** The logged actual of the occurrence (not a running timer's), or `null`. */
  actual: Span | null;
  /** The current time, which moves each minute: it ages the running line and decides whether Start now shows. */
  now: Accessor<Date>;
  /** The item is a night of sleep: the section names the night it logs (D52). */
  night?: boolean;
}

/** Which of the two actual fields. */
type Side = "start" | "end";

/**
 * The "Actual" part of the panel: Start now and Clear actual, or while a timer
 * runs on this occurrence the running line with its elapsed time and Stop,
 * then the Actual start and Actual end fields. Start now shows for yesterday,
 * today and tomorrow only (the prototype's `near`).
 *
 * Both fields are needed to log an actual. A time typed into one while the
 * other is empty is kept in the field (as a draft, until the selection or the
 * stored actual changes), the section says which one is missing, and nothing
 * is sent; with both present the pair goes to {@link Detail.setActual}, which
 * snaps and wraps them. A field commits when it is left and on Enter. The
 * first fill of a field that was empty when it got focus also commits once it
 * has held a whole time for {@link COMMIT_SETTLE_MS} (a time input fires its
 * events per segment and the user may never leave the last field); editing a
 * time that is already there never does.
 */
export function ActualSection(props: ActualSectionProps) {
  const headingId = createUniqueId();
  const timer = () => timerOn(props.item, props.date);
  const near = () => Math.abs(daysBetween(today(props.now), props.date)) <= 1;
  const stored = (side: Side) =>
    props.actual ? toTimeInput(side === "start" ? props.actual.start : props.actual.end) : "";

  const [draft, setDraft] = createSignal<Partial<Record<Side, string>>>({});
  const shown = (side: Side) => draft()[side] ?? stored(side);
  /** The day a field's time falls on, when it is not the occurrence's own (a night's wake-up, an actual past midnight). */
  const dayOf = (side: Side) => (props.actual ? otherDay(props.actual[side], props.date) : null);
  /** The side still to fill in when only one of the two times has been typed (nothing is logged until both are). */
  const missing = (): Side | null => {
    if (props.actual) return null;
    const { start, end } = draft();
    if (start && !end) return "end";
    if (end && !start) return "start";
    return null;
  };
  /** What to say about the start in the field (D52): which night it logs, or that last night is logged. */
  const note = () => {
    const start = fromTimeInput(shown("start"));
    return (start === null ? null : props.detail.startNote(start)) ?? props.detail.afterNowNote();
  };
  /** Last night's running timer, which stands in for Start now (D52). */
  const lastTimer = () => props.detail.lastNightTimer();
  // The stored actual by value: the panel reads it again after every action (a note save too), which must not discard a half-entered time.
  const draftKey = createMemo(
    () => `${props.item.id}@${props.date}:${props.actual ? `${props.actual.start}-${props.actual.end}` : ""}`,
  );
  createEffect(on(draftKey, () => setDraft({}), { defer: true }));

  let root: HTMLElement | undefined;
  /**
   * Run a button's action. A button that had focus is gone once the action's
   * result is shown (Start now becomes Stop and back), which would drop focus
   * to the page; if that happened, `target` says where it goes instead. Focus
   * the user moved elsewhere meanwhile is left alone.
   */
  const act = async (event: MouseEvent, action: () => Promise<boolean>, target: () => string) => {
    const button = event.currentTarget instanceof HTMLElement ? event.currentTarget : null;
    const hadFocus = button !== null && document.activeElement === button;
    await action();
    const lost = document.activeElement === null || document.activeElement === document.body || !button?.isConnected;
    if (hadFocus && lost) root?.querySelector<HTMLElement>(target())?.focus();
  };
  const startNowOrFields = () => (root?.querySelector("[data-focus=start-now]") ? "[data-focus=start-now]" : ".dp-actual-fields input");

  const commit = async (side: Side, value: string) => {
    const other = fromTimeInput(shown(side === "start" ? "end" : "start"));
    const typed = fromTimeInput(value);
    if (typed === null) return;
    setDraft((d) => ({ ...d, [side]: value }));
    if (other === null) return;
    const [start, end] = side === "start" ? [typed, other] : [other, typed];
    const key = draftKey();
    await props.detail.setActual(start, end);
    // Only the pair just sent is settled; a draft typed for another occurrence or actual meanwhile stays.
    if (draftKey() === key) setDraft({});
  };

  return (
    <section class="dp-section" aria-labelledby={headingId} ref={root}>
      <h3 class="dp-label" id={headingId}>
        Actual{props.item.recur ? ` on ${formatDayShort(props.date)}` : ""}
      </h3>
      <Show when={props.night}>
        <p class="dp-night">{nightLabel(props.date)}</p>
      </Show>
      <Show
        when={timer()}
        fallback={
          <Show when={near() || props.actual}>
            <div class="dp-row">
              <Show when={near() && lastTimer()}>
                {(timer) => (
                  <>
                    <span class="dp-hint">{timedLastNightLabel(minutesOf(new Date(timer().sinceMs)))}</span>
                    <Button size="sm" onClick={() => props.detail.open(timer().itemId, timer().date)}>
                      Show last night
                    </Button>
                  </>
                )}
              </Show>
              <Show when={near() && !lastTimer()}>
                <Button
                  variant="primary"
                  size="sm"
                  data-focus="start-now"
                  aria-keyshortcuts="S"
                  onClick={(e) => void act(e, props.detail.startTimer, () => "[data-focus=stop]")}
                >
                  Start now <Kbd aria-hidden="true">S</Kbd>
                </Button>
              </Show>
              <Show when={props.actual}>
                <Button
                  size="sm"
                  onClick={(e) => void act(e, props.detail.clearActual, startNowOrFields)}
                >
                  Clear actual
                </Button>
              </Show>
            </div>
          </Show>
        }
      >
        {(running) => (
          <div class="dp-running">
            <span>
              Running since {formatTime(runningSpan(running(), props.now().getTime()).start, props.date)},{" "}
              <b>{formatDuration(elapsedMinutes(running(), props.now().getTime()))}</b>
            </span>
            <Button
              variant="primary"
              size="sm"
              data-focus="stop"
              aria-keyshortcuts="S"
              onClick={(e) => void act(e, props.detail.stopTimer, startNowOrFields)}
            >
              Stop <Kbd aria-hidden="true">S</Kbd>
            </Button>
          </div>
        )}
      </Show>
      <div class="dp-actual-fields">
        <DetailField label="Actual start" area="auto" day={dayOf("start")}>
          {(id) => (
            <CommitInput id={id} type="time" value={shown("start")} settleMs={COMMIT_SETTLE_MS} onCommit={(v) => commit("start", v)} />
          )}
        </DetailField>
        <DetailField label="Actual end" area="auto" day={dayOf("end")}>
          {(id) => (
            <CommitInput id={id} type="time" value={shown("end")} settleMs={COMMIT_SETTLE_MS} onCommit={(v) => commit("end", v)} />
          )}
        </DetailField>
      </div>
      <p class="dp-hint night-note" role="status" data-testid="night-note">
        {note()}
      </p>
      <p class="dp-hint" role="status">
        {missing() ? `Add the actual ${missing()} to log it.` : ""}
      </p>
      <p class="dp-hint">Use Start and Stop live, or type the times in afterward.</p>
    </section>
  );
}
