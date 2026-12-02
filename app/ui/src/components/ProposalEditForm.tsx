import { createSignal, onMount } from "solid-js";
import type { ItemEdit, Proposal } from "../lib/api";
import { resolveTimes, startDayNote } from "../lib/proposalEdit";
import { formatDuration, fromTimeInput, toTimeInput } from "../lib/timeInput";
import type { Proposals } from "../state/proposals";
import { Button } from "./Button";
import { Kbd } from "./Kbd";
import { FormError, LabeledInput } from "./ProposalFormParts";

/** Props for {@link EditForm}. */
export interface EditFormProps {
  proposal: Proposal;
  proposals: Pick<Proposals, "accept" | "edit" | "cancelEdit" | "busy">;
  /** The `id` the form's heading gets, which labels the card's dialog. */
  headingId: string;
  /** The proposal's type is a background one (a night of sleep): its bedtime follows D26. */
  background: boolean;
}

/**
 * The form behind Edit: title, start and end; saving accepts the proposal with
 * the changes (or as it is, when nothing changed). The type cannot change.
 */
export function EditForm(props: EditFormProps) {
  const planned = () => props.proposal.planned;
  const [title, setTitle] = createSignal(props.proposal.title);
  const [start, setStart] = createSignal(toTimeInput(planned().start));
  const [end, setEnd] = createSignal(toTimeInput(planned().end));
  const [error, setError] = createSignal<string | null>(null);
  // A blank time keeps the plan's own for the hint; submitting one is an error.
  const resolved = () =>
    resolveTimes(
      fromTimeInput(start()) ?? planned().start % 1440,
      fromTimeInput(end()) ?? planned().end % 1440,
      planned(),
      props.background,
    );
  const startNote = () => startDayNote(props.proposal.date, resolved().start);
  let titleInput: HTMLInputElement | undefined;
  onMount(() => titleInput?.focus());

  const submit = (e: SubmitEvent) => {
    e.preventDefault();
    const s = fromTimeInput(start());
    const t = fromTimeInput(end());
    if (s === null || t === null) return setError("Enter a start and an end time.");
    setError(null);
    const change: ItemEdit = {};
    const name = title().trim();
    if (name !== "" && name !== props.proposal.title) change.title = name;
    // In the proposal's own frame: a night planned at 1440 or later, or edited across midnight, keeps its day.
    const times = resolveTimes(s, t, planned(), props.background);
    if (times.start !== planned().start) change.start_min = times.start;
    if (times.dur !== planned().end - planned().start) change.dur_min = times.dur;
    if (Object.keys(change).length === 0) void props.proposals.accept();
    else void props.proposals.edit(change);
  };
  return (
    <form
      class="pc-edit"
      onSubmit={submit}
      aria-labelledby={props.headingId}
      onKeyDown={(e) => {
        if (e.key !== "Escape") return;
        e.preventDefault();
        props.proposals.cancelEdit();
      }}
    >
      <div class="pc-body">
        <h2 class="pc-eyebrow" id={props.headingId}>
          Edit and accept
        </h2>
        <div class="pc-times pc-times--edit">
          <LabeledInput label="Title" type="text" value={title()} onInput={setTitle} ref={(el) => (titleInput = el)} />
          <LabeledInput label="Start" value={start()} onInput={setStart} />
          <LabeledInput label="End" value={end()} onInput={setEnd} />
        </div>
        <p class="pc-hint">
          {formatDuration(resolved().dur)} long{startNote() ? ` · ${startNote()}` : ""}
        </p>
        <FormError message={error()} />
      </div>
      <div class="pc-actions">
        <Button type="submit" variant="primary" size="sm" disabled={props.proposals.busy()}>
          Accept with edit
        </Button>
        <Button size="sm" variant="ghost" onClick={() => props.proposals.cancelEdit()}>
          Cancel <Kbd aria-hidden="true">Esc</Kbd>
        </Button>
      </div>
    </form>
  );
}
