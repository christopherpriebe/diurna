/**
 * What a todo row says besides its text, in the order of its chip line: the
 * due date, the priority, the estimate (or, on a todo with parts, the guess
 * against the parts), how many of its children are done, and whether an open
 * leaf is too long (a warning with a way to split it), and the proposals a
 * collapsed parent hides. Pure, so the
 * wording is tested without the row; `TodoChips` draws it.
 */
import type { Priority, Todo, TodoNode, UnplacedReason } from "./api";
import { type DateString, daysBetween, formatMonthDay, weekdayShort } from "./dates";
import { tooLong } from "./splitThreshold";
import { formatDuration } from "./timeInput";
import { hasOpenParts } from "./todos";

/** The parts total at which the row notes that splitting found more work than the guess: 125% of it. */
export const SPLIT_NOTE_RATIO = 1.25;

/** The due date chip. */
export interface DueChip {
  /** `Thu` for the coming week, else `Oct 22`. */
  text: string;
  /** The full wording, for the tooltip and the accessible name: `Due Thu Oct 22`. */
  label: string;
  /** The date is past and the todo is still open. */
  overdue: boolean;
  /** The date is an ancestor's, not the todo's own. */
  inherited: boolean;
  /** Text of the ancestor it comes from, or `null` for the todo's own date (or when that ancestor is not known). */
  from: string | null;
}

/** The priority chip, shown for high and low only (normal is the default and says nothing). */
export interface PriorityChip {
  /** `!` for high, `low` for low. */
  text: "!" | "low";
  /** The accessible name: `High priority`, `Low priority (from Write report)`. */
  label: string;
  /** The priority is the nearest ancestor's, not the todo's own. */
  inherited: boolean;
}

/** A short warning chip: the text shown and the full sentence for the tooltip and the accessible name. */
export interface NoteChip {
  /** `+25%`, `1 unestimated`. */
  text: string;
  /** `Splitting found 25% more work than your guess`, `1 part has no estimate`. */
  label: string;
}

/** On a todo with open parts: the guess against what the parts add up to. */
export interface PartsChip {
  /** `Guess 3h → Parts 3h 45m`, or whichever of the two exists; empty when neither does. */
  text: string;
  /** Set when the parts come to 125% or more of the guess. */
  splitFoundMore: NoteChip | null;
  /** Set when some part has no estimate. */
  unestimated: NoteChip | null;
}

/** On a collapsed parent: how many proposals the fill has for todos inside it, which the rows hide. */
export interface ProposedChip {
  /** `+3 proposed`. */
  text: string;
  /** The full sentence, for the tooltip: `3 todos inside have a proposed block`. */
  label: string;
}

/** The chip for a collapsed parent with `count` proposals inside, or `null` for none. */
export function proposedChip(count: number): ProposedChip | null {
  if (count <= 0) return null;
  return {
    text: `+${count} proposed`,
    label: `${count} ${count === 1 ? "todo inside has a proposed block" : "todos inside have a proposed block"}`,
  };
}

/** Everything a row shows under its text. */
export interface TodoFacts {
  /** The due date, unless the todo has none or the parent drawn above it has the same. */
  due: DueChip | null;
  /** The priority, for high and low unless the parent drawn above it has the same. */
  priority: PriorityChip | null;
  /** `45m`, for a todo without open parts that has an estimate. */
  estimate: string | null;
  /** The guess and parts, for a todo with open parts. */
  parts: PartsChip | null;
  /** Direct children done and in all, or `null` for a todo without children. */
  children: { done: number; total: number } | null;
  /** Set on an open leaf whose estimate is over the split threshold: the warning that says to split it. */
  tooLong: NoteChip | null;
  /**
   * Set on a leaf of the pool that the fill cannot or does not place: why (see
   * {@link unplacedNote}). Left out where {@link TodoFacts.tooLong} already
   * says it: a leaf that is too long and bigger than every block gets the one
   * warning, with Split….
   */
  fill: FillNote | null;
  /**
   * Set on a collapsed parent with proposals inside, so "Plan all (n)" never
   * counts rows the user cannot see (see {@link proposedChip}).
   */
  proposed: ProposedChip | null;
}

/** Why a leaf of the pool is not placed: a short chip. `warn` is a problem to act on, `muted` just a fact. */
export interface FillNote {
  /** The chip's words; they are also its tooltip and accessible name. */
  text: string;
  /** How loud the chip is. */
  tone: "warn" | "muted";
  /** Why the fill left the todo out; absent for a todo without an estimate. */
  reason?: UnplacedReason;
}

/** What a leaf without an estimate says (the fill only places todos that have one). */
export const NO_ESTIMATE_NOTE: FillNote = { text: "No estimate — won't be planned", tone: "muted" };

const UNPLACED_NOTES: Record<UnplacedReason, FillNote> = {
  too_big: { text: "Bigger than every open block", tone: "warn", reason: "too_big" },
  no_space_before_due: { text: "No open block before it's due", tone: "warn", reason: "no_space_before_due" },
  no_space: { text: "No open block with room", tone: "warn", reason: "no_space" },
};

/** The chip for a todo the fill left out for `reason`. */
export const unplacedNote = (reason: UnplacedReason): FillNote => UNPLACED_NOTES[reason];

/** The "Too long" warning chip. */
export const TOO_LONG_CHIP: NoteChip = {
  text: "Too long — split into subtasks",
  label: "Too long: split this todo into subtasks",
};

/** Whether `facts` has any chip to draw. */
export function hasChips(facts: TodoFacts): boolean {
  return Boolean(facts.due || facts.priority || facts.estimate || facts.parts || facts.children || facts.tooLong || facts.fill || facts.proposed);
}

/** The due date as a chip writes it: the weekday within the coming week (today included), else month and day. */
export function dueText(due: DateString, today: DateString): string {
  const ahead = daysBetween(today, due);
  return ahead >= 0 && ahead <= 6 ? weekdayShort(due) : formatMonthDay(due);
}

/** The text of the closest of `ancestors` (the last) that has `value` in `field`, or `null`. */
function sourceOf<T>(ancestors: readonly Todo[], field: (t: Todo) => T | null, value: T): string | null {
  for (let i = ancestors.length - 1; i >= 0; i--) {
    const ancestor = ancestors[i];
    if (ancestor && field(ancestor) === value) return ancestor.text;
  }
  return null;
}

/** What a todo inherits from the parent that is drawn above it. */
export interface ParentValues {
  effective_due: DateString | null;
  effective_priority: Priority;
}

/** The due date chip of `node`, or `null` when it has no date or the drawn parent has the same one. */
function dueChip(node: TodoNode, ancestors: readonly Todo[], today: DateString, parent: ParentValues | null): DueChip | null {
  const due = node.effective_due;
  if (due === null || parent?.effective_due === due) return null;
  const inherited = node.todo.due !== due;
  const from = inherited ? sourceOf(ancestors, (t) => t.due, due) : null;
  return {
    text: dueText(due, today),
    label: `Due ${weekdayShort(due)} ${formatMonthDay(due)}${from ? ` (from ${from})` : ""}`,
    overdue: !node.todo.done && due < today,
    inherited,
    from,
  };
}

const PRIORITY_NAME: Record<Priority, string> = { low: "Low", normal: "Normal", high: "High" };

/** The priority chip of `node`, or `null` for normal priority or one equal to the drawn parent's. */
function priorityChip(node: TodoNode, ancestors: readonly Todo[], parent: ParentValues | null): PriorityChip | null {
  const priority = node.effective_priority;
  if (priority === "normal" || parent?.effective_priority === priority) return null;
  const inherited = node.todo.priority === null;
  const from = inherited ? sourceOf(ancestors, (t) => t.priority, priority) : null;
  return {
    text: priority === "high" ? "!" : "low",
    label: `${PRIORITY_NAME[priority]} priority${from ? ` (from ${from})` : ""}`,
    inherited,
  };
}

/** The guess-against-parts chips of a todo with open parts, or `null` when there is nothing to say. */
function partsChip(node: TodoNode): PartsChip | null {
  const guess = node.todo.estimate_min;
  const parts = node.parts_min;
  const pieces = [
    guess === null ? null : `Guess ${formatDuration(guess)}`,
    parts === null ? null : `Parts ${formatDuration(parts)}`,
  ].filter((p): p is string => p !== null);
  const missing = node.unestimated_parts;
  if (pieces.length === 0 && missing === 0) return null;
  const more = guess !== null && guess > 0 && parts !== null && parts >= guess * SPLIT_NOTE_RATIO ? Math.round((parts / guess - 1) * 100) : null;
  return {
    text: pieces.join(" → "),
    splitFoundMore: more === null ? null : { text: `+${more}%`, label: `Splitting found ${more}% more work than your guess` },
    unestimated:
      missing === 0 ? null : { text: `${missing} unestimated`, label: `${missing} ${missing === 1 ? "part has" : "parts have"} no estimate` },
  };
}

/**
 * Whether the row of `node` shows the "Too long" warning: it is open, has no
 * open parts, and its estimate is over `splitThreshold` (`null` is the setting
 * being off). Parents are never too long: their parts are what gets judged.
 */
export function isTooLongLeaf(node: TodoNode, splitThreshold: number | null): boolean {
  const estimate = node.todo.estimate_min;
  return !node.todo.done && !hasOpenParts(node) && estimate !== null && tooLong(estimate, splitThreshold);
}

/**
 * The chips of `node`. `ancestors` are its parents' todos, root first (they
 * say where an inherited date or priority comes from); `today` decides the
 * wording of the date and whether it is overdue. `parent` is what the parent
 * drawn above the row has: a due date or priority that equals it says nothing
 * new and is left out (a row whose parent is not drawn, `null`, shows them).
 * A todo has "parts" when any child is still open; otherwise its estimate
 * stands alone. An open todo without open parts whose estimate is
 * over `splitThreshold` minutes is "too long"; `null` is the setting being
 * off. Parents are never too long: their parts are what gets judged. `fill`
 * is the note the caller worked out for a leaf of the pool (see
 * {@link unplacedNote}, {@link NO_ESTIMATE_NOTE}); it is shown as given,
 * except for "bigger than every block" on a todo that is too long (one
 * warning per row). `hiddenProposals` is how many proposals the fill has
 * below `node` while its rows are collapsed (0 when expanded, or when there
 * are none).
 */
export function todoFacts(
  node: TodoNode,
  ancestors: readonly Todo[],
  today: DateString,
  parent: ParentValues | null = null,
  splitThreshold: number | null = null,
  fill: FillNote | null = null,
  hiddenProposals = 0,
): TodoFacts {
  const hasParts = hasOpenParts(node);
  const estimate = node.todo.estimate_min;
  const isTooLong = isTooLongLeaf(node, splitThreshold);
  return {
    due: dueChip(node, ancestors, today, parent),
    priority: priorityChip(node, ancestors, parent),
    estimate: !hasParts && estimate !== null ? formatDuration(estimate) : null,
    parts: hasParts ? partsChip(node) : null,
    children:
      node.children.length === 0
        ? null
        : { done: node.children.filter((c) => c.todo.done).length, total: node.children.length },
    tooLong: isTooLong ? TOO_LONG_CHIP : null,
    fill: isTooLong && fill?.reason === "too_big" ? null : fill,
    proposed: proposedChip(hiddenProposals),
  };
}
