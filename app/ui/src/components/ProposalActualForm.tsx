import { createEffect, createSignal, onCleanup } from "solid-js";
import type { Proposal } from "../lib/api";
import type { Proposals } from "../state/proposals";
import { COMMIT_SETTLE_MS, fromTimeInput } from "../lib/timeInput";
import { Button } from "./Button";
import { FormError, LabeledInput } from "./ProposalFormParts";

/** Props for {@link ActualForm}. */
export interface ActualFormProps {
  /** The standing proposal whose actual is logged. */
  proposal: Proposal;
  /** Logging, the note for the typed start, and whether a command is in flight. */
  proposals: Pick<Proposals, "logActual" | "startNote" | "busy">;
}

/**
 * The standing proposal's actual: two times that, logged, accept it with that
 * actual. A start in the early morning typed on tonight's night is logged on
 * last night while that has none (D52); the form says so as soon as the start
 * is typed. The times are logged when "Log actual" is pressed, or by
 * themselves once both fields went from empty to whole times and have not
 * changed for {@link COMMIT_SETTLE_MS}.
 */
export function ActualForm(props: ActualFormProps) {
  const [start, setStart] = createSignal("");
  const [end, setEnd] = createSignal("");
  const [error, setError] = createSignal<string | null>(null);
  /** What to say about the typed start: which night it logs, or that last night is logged. */
  const note = () => {
    const typed = fromTimeInput(start());
    return typed === null ? null : props.proposals.startNote(typed);
  };
  /** The pair already sent, so the pause after typing does not send it a second time. */
  let sentPair = "";
  const send = (s: number, t: number) => {
    sentPair = `${s}-${t}`;
    setDue(null);
    setError(null);
    void props.proposals.logActual(s, t);
  };
  const submit = (e: SubmitEvent) => {
    e.preventDefault();
    const s = fromTimeInput(start());
    const t = fromTimeInput(end());
    if (s === null || t === null) return setError("Enter both times to log what happened.");
    send(s, t);
  };
  // Two empty fields that become whole times, and then stay as they are for a
  // moment, are logged without pressing the button. Changing a time that was
  // already whole (or one of the pair after it) cancels that and leaves it to
  // the button, so a half-edited time is never logged. A command still in
  // flight holds the pair back until it is done.
  const [due, setDue] = createSignal<{ start: number; end: number } | null>(null);
  let wasWhole = false;
  createEffect(() => {
    const s = fromTimeInput(start());
    const t = fromTimeInput(end());
    const whole = s !== null && t !== null;
    const filled = whole && !wasWhole;
    wasWhole = whole;
    setDue(null);
    if (!filled) return;
    const timer = setTimeout(() => setDue({ start: s, end: t }), COMMIT_SETTLE_MS);
    onCleanup(() => clearTimeout(timer));
  });
  createEffect(() => {
    const pair = due();
    if (!pair || props.proposals.busy()) return;
    setDue(null);
    if (sentPair !== `${pair.start}-${pair.end}`) send(pair.start, pair.end);
  });
  return (
    <form class="pc-actual" onSubmit={submit} aria-label="Log actual">
      <div class="pc-eyebrow">Log what happened</div>
      <div class="pc-times">
        <LabeledInput label="Actual start" value={start()} onInput={setStart} />
        <LabeledInput label="Actual end" value={end()} onInput={setEnd} />
        <Button type="submit" size="sm" disabled={props.proposals.busy()}>
          Log actual
        </Button>
      </div>
      <p class="pc-hint night-note" role="status" data-testid="night-note">
        {note()}
      </p>
      <FormError message={error()} />
    </form>
  );
}
