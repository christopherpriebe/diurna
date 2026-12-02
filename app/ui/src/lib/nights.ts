/**
 * The one place that knows how a night of sleep is filed and logged (D52).
 *
 * A night belongs to the date it starts on, and its spans may pass 1440: the
 * night of the 12th that begins at 23:00 and ends at 07:00 is planned
 * `1380..1860` in the 12th's frame. People think of "tonight" as the one they
 * are in, so at 02:00 on the 13th they mean that night, not the next. The
 * rules here turn a clock time in the early morning into the right night.
 * They are keyed by the item type's declared layer (a background-layer type
 * is a night; callers ask the plugin state), never by a type id. The plugin's
 * own bedtime rule (D26) uses the same noon threshold.
 *
 * Everything is pure; the app wires it up in `state/nights`.
 */
import { wrapActualEnd } from "./actual";
import type { Span } from "./api";
import { type DateString, MINUTES_PER_DAY, type Minutes, addDays, dayHeader, weekdayShort } from "./dates";
import { formatTime } from "./time";

/** A clock time before this (12:00) counts as after midnight for a night, as the sleep plugin reads a bedtime (D26). */
export const EARLY_MORNING_END: Minutes = 12 * 60;

/** Whether a clock time of a day (0 to 1439) is in the early morning, before noon. */
export function isEarlyMorning(minute: Minutes): boolean {
  return minute >= 0 && minute < EARLY_MORNING_END;
}

/** Where an item is filed: its date and its start in that date's minutes. */
export interface Filing {
  date: DateString;
  start: Minutes;
}

/**
 * Where a new night that starts at the clock time `start` of `date` is filed:
 * an early-morning start belongs to the night that began the evening before,
 * so it goes under the previous date with the start moved past midnight. Any
 * other start (an evening one, or one already past 1440) is left as it is, so
 * filing twice changes nothing.
 */
export function fileNight(date: DateString, start: Minutes): Filing {
  return isEarlyMorning(start) ? { date: addDays(date, -1), start: start + MINUTES_PER_DAY } : { date, start };
}

/**
 * The planned start a clock time typed into the Start field of an existing
 * night stands for, in the frame of the night's own date. A night dated by
 * its evening (stored start `current` at noon or later, or past 1440) reads a
 * time before noon as after midnight (D26, as the proposal card reads it), so
 * 12am is 1440 and 1:30am 1530, never the first hours of its own date. A night
 * stored in the morning frame (a Weekdays night at 0:30, or one filed under
 * the morning it starts on) keeps the typed time as it is, so editing 0:30 to
 * 0:45 stays at 45 and does not move the night, or its series, by a day. The
 * date does not change; only a new night is filed (D52).
 */
export function nightStart(typed: Minutes, current: Minutes): Minutes {
  return current >= EARLY_MORNING_END && isEarlyMorning(typed) ? typed + MINUTES_PER_DAY : typed;
}

/**
 * {@link fileNight} for an item with a repeat rule: a Weekdays night keeps its
 * date, since a day back would move its moments from Mon to Fri to Tue to Sat.
 */
export function fileNightOf(date: DateString, start: Minutes, recur?: string | null): Filing {
  return recur === "weekdays" ? { date, start } : fileNight(date, start);
}

/** The night an actual is being logged on. */
export interface NightRef {
  /** The night's date. */
  date: DateString;
  /** Its planned start in its own date's minutes. */
  plannedStart: Minutes;
}

/**
 * Whether an early-morning start typed for `night` (or the moment a timer
 * starts) belongs to the night before it. That holds when `night` is tonight's
 * (its date is `today`): its own start-of-night is in the evening, so a time
 * before noon could only be the coming morning, which is still in the future.
 * The caller also checks that the previous night has no actual yet.
 */
export function logsToPreviousNight(night: NightRef, typedStart: Minutes, today: DateString): boolean {
  return night.date === today && isEarlyMorning(typedStart) && night.plannedStart >= EARLY_MORNING_END;
}

/** `Mon 12`: a date as the day headers write it. */
export function shortDay(date: DateString): string {
  const { weekday, day } = dayHeader(date);
  return `${weekday} ${day}`;
}

/** `Night of Mon 12`: which night an item or proposal is. */
export function nightLabel(date: DateString): string {
  return `Night of ${shortDay(date)}`;
}

/** `Logs to the night of Mon 12`: what an early-morning start does on tonight's night (the night before takes it). */
export function logsToLabel(date: DateString): string {
  return `Logs to the night of ${shortDay(date)}`;
}

/**
 * The actual of a night logged from an early-morning start typed on tonight's
 * night for last night (see {@link logsToPreviousNight}): the start is the
 * morning after last night's date, whatever last night was planned at (the
 * nearest-frame snapping of `resolveActual` could say the same day), and the
 * end wraps forward from it.
 */
export function previousNightSpan(start: Minutes, end: Minutes): Span {
  const first = start + MINUTES_PER_DAY;
  return { start: first, end: wrapActualEnd(end, first) };
}

/** `2am Wed`: the clock time of `minutes` (counted from midnight of `date`) with the weekday it falls on. */
function clockOnDay(date: DateString, minutes: Minutes): string {
  return `${formatTime(minutes)} ${weekdayShort(addDays(date, Math.floor(minutes / MINUTES_PER_DAY)))}`;
}

/** Why last night takes no more actual: it has one (`logged`), or its timer is running (`timed`). */
export type ClosedBecause = "logged" | "timed";

/**
 * The note when an early-morning start typed on tonight's night finds last
 * night closed for `because`: it stays on tonight's night, at `start` (the
 * start the form would log, in the night's own minutes), which is after now.
 * It is allowed (a nap logged ahead is the user's call); the note says so.
 */
export function laterNightLabel(date: DateString, start: Minutes, because: ClosedBecause): string {
  const state = because === "timed" ? "being timed" : "logged";
  return `Last night is ${state}; this would be ${clockOnDay(date, start)}`;
}

/**
 * The note for an actual already logged on tonight's night that starts after
 * now (the 02:00 someone logged on the night of the 13th, which is 02:00 on
 * the 14th), while last night is still open.
 */
export function afterNowLabel(date: DateString, start: Minutes): string {
  return `This is ${clockOnDay(date, start)}, after now. Clear it to log it on last night.`;
}

/** `Last night is being timed since 11:30pm`: shown in place of Start now while last night's timer runs. */
export function timedLastNightLabel(sinceMinutes: Minutes): string {
  return `Last night is being timed since ${formatTime(sinceMinutes)}`;
}
