/**
 * Pure rules for showing the fill (D59) in the sidebar and the panel: the
 * words of a tentative row, the order of the not-fit notice and what "Add
 * work time" types into quick-add. The plan itself comes from the backend.
 */
import type { Applied, BlockLoad, NotPlaced, PluginData } from "./api";
import { type DateString, daysBetween, formatMonthDay, weekStart, weekdayShort } from "./dates";
import { type FieldSlot, valueOf } from "./fieldSlots";
import { flagOf } from "./fieldKinds";
import { formatDuration } from "./timeInput";
import { BLOCK_OPEN_KEY, BLOCK_TYPE_ID, CORE_PLUGIN_ID, blockLabel } from "./todos";

/** The first words of a tentative row: `→ Deep work, Tue 9am`. */
export function proposalLabel(block: Pick<BlockLoad, "title" | "start_min">, date: DateString, today: DateString): string {
  return `→ ${blockLabel(block.title, date, block.start_min, today)}`;
}

/** The accessible name of a proposal's ✓ button. */
export const acceptName = (todoText: string): string => `Accept ${todoText}`;

/** The accessible name of a proposal's × button. */
export const skipName = (todoText: string): string => `Not in this block: ${todoText}`;

/**
 * The todos the "Doesn't fit" notice lists: the ones with a due date they
 * cannot meet first (`no_space_before_due`), the rest after them; each group
 * keeps the plan's order (most urgent first). A todo that is bigger than
 * every block (`too_big`) is left out only when `showsTooLong` says its row
 * already shows "Too long" with Split…; otherwise the notice is the only
 * place that offers it an action ("Add work time").
 */
export function notFitOrder(unplaced: readonly NotPlaced[], showsTooLong: (todoId: string) => boolean): NotPlaced[] {
  const listed = unplaced.filter((u) => u.reason !== "too_big" || !showsTooLong(u.todo_id));
  const dueRelated = listed.filter((u) => u.reason === "no_space_before_due");
  return [...dueRelated, ...listed.filter((u) => u.reason !== "no_space_before_due")];
}

/**
 * The short note after a not-fit todo that misses `due`: `overdue` for a past
 * date, `by Sat` within `today`'s week, `by Sat Oct 24` after it (as
 * {@link blockLabel} writes a day). `null` for any other reason or a todo
 * without a due date.
 */
export function dueNote(reason: NotPlaced["reason"] | undefined, due: DateString | null, today: DateString): string | null {
  if (reason !== "no_space_before_due" || due === null) return null;
  if (due < today) return "overdue";
  const day = weekStart(due) === weekStart(today) ? "" : ` ${formatMonthDay(due)}`;
  return `by ${weekdayShort(due)}${day}`;
}

/**
 * The toast after linking `requested` proposals once the backend answered
 * with `applied` (`null` when there is nothing to say). Proposals the plan no
 * longer has were left alone: they are counted ("2 no longer fit"), and a
 * single one that was refused says so in words.
 */
export function appliedMessage(applied: Applied, requested: number): string | null {
  const linked = applied.linked.length;
  const skipped = applied.skipped.length;
  if (linked > 0) {
    const planned = `Planned ${linked} ${linked === 1 ? "todo" : "todos"} into blocks`;
    return skipped > 0 ? `${planned} · ${skipped} no longer fit` : planned;
  }
  if (skipped === 0) return null;
  return requested === 1 ? "That block no longer has room" : `${skipped} no longer fit`;
}

/**
 * What "Add work time" types into quick-add for a todo due on `due`: a
 * `/block` command with a block on the due weekday (a day after today), today for a todo due today, else
 * tomorrow, set open for todos with the reserved `+todos` token. It ends
 * with a space, so the user can go on typing the time.
 */
export function workTimeLine(due: DateString | null, today: DateString): string {
  const ahead = due === null ? -1 : daysBetween(today, due);
  const when = due === null || ahead < 0 ? "tomorrow" : ahead === 0 ? "today" : weekdayShort(due).toLowerCase();
  return `/block Work ${when} +todos `;
}

/** The `open` plan flag of a task block, as the switch "Fill this block with todos" shows it. */
export interface BlockOpenState {
  /** What the switch shows: the series' value of a repeating item, the item's own value of a one-off. */
  checked: boolean;
  /** The item repeats, so a day can have a value of its own. */
  recurring: boolean;
  /** The shown day has a value of its own that differs from the series': whether that day is open. `null` when it follows the series (or the item does not repeat). */
  dayOverride: boolean | null;
}

/**
 * The state of the `open` flag from the values the panel holds: `data` are the
 * occurrence's merged values (the day's over the series'), `seriesData` the
 * series-level ones of a repeating item (left out for a one-off).
 */
export function blockOpenState(data: readonly PluginData[], seriesData: readonly PluginData[] | undefined): BlockOpenState {
  const day = valueOf(data, CORE_PLUGIN_ID, "plan", BLOCK_OPEN_KEY);
  if (seriesData === undefined) return { checked: flagOf(day), recurring: false, dayOverride: null };
  const series = flagOf(valueOf(seriesData, CORE_PLUGIN_ID, "plan", BLOCK_OPEN_KEY));
  return { checked: series, recurring: true, dayOverride: flagOf(day) === series ? null : flagOf(day) };
}

/**
 * Whether `slot` is the `open` flag of a task block (`typeId` is the item's
 * type), which "Fill this block with todos" replaces in the plan grid. Any
 * other item type keeps the field in its grid.
 */
export const isBlockOpenSlot = (slot: Pick<FieldSlot, "plugin" | "def">, typeId: string): boolean =>
  typeId === BLOCK_TYPE_ID && slot.plugin === CORE_PLUGIN_ID && slot.def.key === BLOCK_OPEN_KEY;

/**
 * The block's line under "Todos for this block": `2 of 5 done · 45m free`,
 * from the leaf counts and what is left of its length. Done-of-all is left
 * out while nothing is linked, and the free time once the block has ended.
 * `null` when there is nothing to say.
 */
export function blockSummary(load: BlockLoad | null): string | null {
  if (!load) return null;
  const total = load.linked_open + load.linked_done;
  const parts = [
    total > 0 ? `${load.linked_done} of ${total} done` : null,
    load.remaining_min > 0 ? `${formatDuration(load.free_min)} free` : null,
  ].filter((p): p is string => p !== null);
  return parts.length > 0 ? parts.join(" · ") : null;
}
