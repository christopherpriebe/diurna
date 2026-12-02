import { Show, createUniqueId } from "solid-js";
import { acceptName, skipName } from "../lib/todoFill";

/** The "late" mark of a proposal whose block is after the todo's due date. */
export function LateTag() {
  return (
    <span class="todo-late" title="After its due date">
      late
    </span>
  );
}

/** Props for {@link ProposalButtons}. */
export interface ProposalButtonsProps {
  /** The todo's text, which names the two buttons. */
  todoText: string;
  /** ✓: link the todo to the block. */
  onAccept: () => void;
  /** ×: "Not in this block"; the fill offers the next one. */
  onSkip: () => void;
  /** Id of the element that says which block it is (`→ Deep work, Tue 9am`); both buttons are described by it. */
  describedBy?: string;
}

/**
 * ✓ (accept) and × ("Not in this block") for one proposal, each named after
 * the todo. They sit in one box that never breaks, so the pair stays together
 * when the line wraps; each has a hit area of about 24px.
 */
export function ProposalButtons(props: ProposalButtonsProps) {
  return (
    <span class="todo-tentative-actions">
      <button
        type="button"
        class="linkbtn todo-tentative-btn"
        aria-label={acceptName(props.todoText)}
        aria-describedby={props.describedBy}
        title="Accept"
        onClick={() => props.onAccept()}
      >
        ✓
      </button>
      <button
        type="button"
        class="linkbtn todo-tentative-btn"
        aria-label={skipName(props.todoText)}
        aria-describedby={props.describedBy}
        title="Not in this block"
        onClick={() => props.onSkip()}
      >
        ×
      </button>
    </span>
  );
}

/** Props for {@link TentativeLine}. */
export interface TentativeLineProps {
  /** The todo's text, which names the two buttons. */
  todoText: string;
  /** Where the fill would put it: `→ Deep work, Tue 9am`. */
  label: string;
  /** The block is after the todo's due date. */
  late: boolean;
  /** ✓: link the todo to the block. */
  onAccept: () => void;
  /** ×: "Not in this block"; the fill offers the next one. */
  onSkip: () => void;
}

/**
 * A todo's tentative block (D59), one short line under its text: where the
 * fill would put it, marked "late" when that is after the due date, with ✓
 * to accept and × for "Not in this block". It is a proposal, so it reads as
 * muted text, not as a link; nothing is stored until ✓.
 */
export function TentativeLine(props: TentativeLineProps) {
  const labelId = createUniqueId();
  return (
    <span class="todo-tentative">
      <span class="todo-tentative-label" id={labelId}>
        {props.label}
      </span>
      <Show when={props.late}>
        <LateTag />
      </Show>
      <ProposalButtons todoText={props.todoText} onAccept={props.onAccept} onSkip={props.onSkip} describedBy={labelId} />
    </span>
  );
}
