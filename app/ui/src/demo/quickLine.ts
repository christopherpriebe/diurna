/**
 * The demo's copy of the core's quick-add reader (`diurna_core::quick`), token for token: a line is split on
 * whitespace, each token is lower-cased with one trailing comma removed and classified (the first match wins), and
 * the first reading is built from what was found. `quick_cases.json` is run against both, so the two cannot drift.
 *
 * Not copied: the alternative readings of a bare hour (`standup 9`), which only the real parser offers, and the
 * order of the `Tab` cycle.
 *
 * @module
 */
import type { QuickReading, Rule } from "../lib/api";
import { type DateString, addDays, parseDate, weekdayIndex } from "../lib/dates";
import { cleanToken } from "../lib/slashLine";
import { BLOCK_TYPE_ID } from "../lib/todos";
import { RUN_TYPE_ID } from "./ghosts";
import type { DemoQuickType } from "./slash";

/** Start of a night that names no time: 23:00. */
const NIGHT_START = 1380;
/** Start of an item on another day than today that names no time: 9:00. */
const DEFAULT_START = 540;
/** The latest default start on today: 23:00. */
const LAST_DEFAULT_START = 1380;
/** Minutes in a day. */
const DAY = 1440;
/** The reserved word after `+` that opens a block for todos. */
const OPEN_WORD = "todos";
/** The warning for `+todos` on something that is not a block (the core's wording). */
export const OPEN_IGNORED = "Only a block can be open for todos, so +todos was ignored";
/** The warning for `until <date>` on a line with no repeat (the core's wording). */
export const UNTIL_NEEDS_REPEAT = "Only a repeating item can have an end date, so until was ignored";
/** The warning for `until <date>` before the start (the core's wording). */
export const UNTIL_BEFORE_START = "The end date is before the start, so until was ignored";
/** Durations above this many minutes (a day) are not durations: the token stays in the title (the core's `parse_item_dur`). */
const MAX_DUR = 1440;
/** Minutes assumed per kilometre of a run (the demo's own rule, not the core's). */
const MIN_PER_KM = 6.25;

/** What the reader needs besides the line: the clock, the day shown, the known presets and command names. */
export interface QuickInput {
  /** The current local day. */
  today: DateString;
  /** Minutes from midnight of `today` now (rounded up). */
  now: number;
  /** The day shown; the date when the line names none. */
  selected: DateString;
  /** Names of the known overhead presets. */
  presets: readonly string[];
  /** The type the line is read as. */
  type: DemoQuickType;
  /** Command names (lower case, without the slash) that a later `/name` may be. */
  commands: readonly string[];
}

/** The warning for a `/name` in the argument that names a command. */
export const putFirst = (name: string): string => `Put /${name} first to use it`;

/** The weekday names, Monday first (the core's `weekday_index`). */
const WEEKDAY_NAMES: readonly (readonly string[])[] = [
  ["mon", "monday"],
  ["tue", "tues", "tuesday"],
  ["wed", "weds", "wednesday"],
  ["thu", "thur", "thurs", "thursday"],
  ["fri", "friday"],
  ["sat", "saturday"],
  ["sun", "sunday"],
];

/** Index of a weekday name (Monday is 0), or `null`. */
function weekdayOf(t: string): number | null {
  const index = WEEKDAY_NAMES.findIndex((names) => names.includes(t));
  return index < 0 ? null : index;
}

/** Days per month in a year that is not a leap year, January first. */
const MONTH_DAYS: readonly number[] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

/** Whether `year` is a leap year of the proleptic Gregorian calendar. */
const isLeapYear = (year: number): boolean => year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0);

/**
 * Whether year, month and day name a real calendar day. Every year from 0 to 9999 counts, like the core's `Date::new`;
 * `Date.UTC` would read the years 0 to 99 as 1900 to 1999.
 */
function isRealDay(year: number, month: number, day: number): boolean {
  if (year < 0 || year > 9999 || month < 1 || month > 12 || day < 1) return false;
  return day <= (month === 2 && isLeapYear(year) ? 29 : (MONTH_DAYS[month - 1] ?? 0));
}

/** The date a cleaned token names: `today`, `tomorrow`, a weekday (the next such day), `M/D` or `YYYY-MM-DD`. */
function dateOf(t: string, today: DateString): DateString | null {
  if (t === "today") return today;
  if (t === "tomorrow" || t === "tmr" || t === "tmrw") return addDays(today, 1);
  const weekday = weekdayOf(t);
  if (weekday !== null) return addDays(today, (weekday - weekdayIndex(today) + 7) % 7);
  const monthDay = /^(\d{1,2})\/(\d{1,2})$/.exec(t);
  if (monthDay) {
    const { year } = parseDate(today);
    const [month, day] = [Number(monthDay[1]), Number(monthDay[2])];
    return isRealDay(year, month, day) ? (`${String(year).padStart(4, "0")}-${String(month).padStart(2, "0")}-${String(day).padStart(2, "0")}` as DateString) : null;
  }
  const iso = /^(\d{4})-(\d{2})-(\d{2})$/.exec(t);
  return iso && isRealDay(Number(iso[1]), Number(iso[2]), Number(iso[3])) ? (t as DateString) : null;
}

/** 1 January of the year after `today`'s, the reference date for an `M/D` read in the next year. */
function nextYearStart(today: DateString): DateString {
  return `${String(parseDate(today).year + 1).padStart(4, "0")}-01-01` as DateString;
}

/**
 * The last day of a series that the date word after `until` names, or the reason it is not used: the line has no
 * repeat, or the day is before `start`. A weekday is the next such day on or after the start; any other word reads as
 * for the start date, except that an `M/D` before the start is the one in the next year (the core's `resolve_until`).
 */
function untilOf(word: string, recur: Rule | null, start: DateString, today: DateString): { day: DateString | null; warning: string | null } {
  if (recur === null) return { day: null, warning: UNTIL_NEEDS_REPEAT };
  let day = dateOf(word, weekdayOf(word) !== null ? start : today);
  if (day === null) return { day: null, warning: null };
  if (day < start && /^\d{1,2}\/\d{1,2}$/.test(word)) {
    // `M/D` in the year after today's (null if it is not a real day there, as 29 Feb).
    day = dateOf(word, nextYearStart(today)) ?? day;
  }
  return day >= start ? { day, warning: null } : { day: null, warning: UNTIL_BEFORE_START };
}

/** The meridiem a token ends with. */
type Meridiem = "am" | "pm";

/** Splits a trailing `am|pm|a|p` off `s`. */
function splitMeridiem(s: string): [head: string, meridiem: Meridiem | null] {
  const match = /^(.*?)(am|pm|a|p)$/.exec(s);
  if (!match) return [s, null];
  return [match[1] ?? "", (match[2] ?? "").startsWith("p") ? "pm" : "am"];
}

/** A time (`H`, `HH`, `H:MM`, optionally with `am|pm|a|p`) in minutes; a bare number is no time unless `inherit` gives its meridiem. */
function timeOf(t: string, inherit: Meridiem | null = null): number | null {
  const [head, suffix] = splitMeridiem(t);
  const match = /^(\d{1,2})(?::(\d{2}))?$/.exec(head);
  if (!match) return null;
  let hour = Number(match[1]);
  const minute = Number(match[2] ?? 0);
  const meridiem = suffix ?? inherit;
  if ((meridiem === null && match[2] === undefined) || minute > 59) return null;
  if (meridiem !== null) {
    if (hour < 1 || hour > 12) return null;
    if (meridiem === "pm" && hour < 12) hour += 12;
    else if (meridiem === "am" && hour === 12) hour = 0;
  } else if (hour > 23) return null;
  return hour * 60 + minute;
}

/** A range `start-end`: the end must be a time on its own, and the start may take its meridiem. */
function rangeOf(t: string): [start: number, end: number] | null {
  const parts = t.split("-");
  const [first, second] = parts;
  if (parts.length !== 2 || !first || !second) return null;
  const end = timeOf(second);
  if (end === null) return null;
  const endMeridiem = splitMeridiem(second)[1];
  let start = timeOf(first) ?? timeOf(first, endMeridiem);
  if (start === null) return null;
  // `11-2pm` is 11am to 2pm: a bare start that took the end's marker never lands after the end.
  if (!/[ap:]/.test(first) && endMeridiem !== null && start > end) start = timeOf(first, "am") ?? start;
  return [start, end];
}

/** A length: hours (decimal allowed) and/or minutes such as `45m`, `2h`, `1h30m`, `1.5h`, `2hrs`, `90min`. */
function lengthOf(t: string): number | null {
  const match = /^(?:(\d+(?:\.\d+)?)h(?:ours?|rs?)?)?(?:(\d+)m(?:ins?)?)?$/.exec(t);
  if (!match || (match[1] === undefined && match[2] === undefined)) return null;
  const total = Math.round(Number(match[1] ?? 0) * 60 + Number(match[2] ?? 0));
  return total > MAX_DUR ? null : total;
}

/** The repeat rule a cleaned token names. */
function recurOf(t: string): Rule | null {
  if (t === "daily" || t === "everyday") return "daily";
  if (t === "weekdays" || t === "weekday") return "weekdays";
  return t === "weekly" ? "weekly" : null;
}

/** Whether a token is a time, range, length, weekday or `today`/`tomorrow` (what a filler word may come before). */
const isData = (t: string): boolean =>
  timeOf(t) !== null || rangeOf(t) !== null || lengthOf(t) !== null || weekdayOf(t) !== null || ["today", "tomorrow", "tmr", "tmrw"].includes(t);

/** A word that is dropped when it comes before a data token. */
const isFiller = (t: string): boolean => ["at", "from", "to", "for", "on", "until"].includes(t);

/** The tokens of `text`, as typed. */
const tokensOf = (text: string): string[] => text.split(/\s+/u).filter((t) => t !== "");

/** Whether the line names a start time or a range (the core's `timed`). */
export const namesTime = (text: string): boolean =>
  tokensOf(text)
    .map(cleanToken)
    .some((t) => rangeOf(t) !== null || timeOf(t) !== null);

/** The last length token of the line that is no time or range (the core's `typed_duration`), in minutes; zero counts as none. */
export function typedLength(text: string): number | null {
  const lengths = tokensOf(text)
    .map(cleanToken)
    .filter((t) => rangeOf(t) === null && timeOf(t) === null)
    .map(lengthOf)
    .filter((m): m is number => m !== null);
  const last = lengths.at(-1) ?? 0;
  return last > 0 ? last : null;
}

/** The preset called `lower` as the list spells it: the exact name first, else the last one equal ignoring case. */
function findPreset(presets: readonly string[], lower: string): string | null {
  return presets.find((p) => p === lower) ?? [...presets].reverse().find((p) => p.toLowerCase() === lower) ?? null;
}

/** `value` with its first letter capitalised. */
const capitalised = (value: string): string => (value ? value.charAt(0).toUpperCase() + value.slice(1) : "");

/** The first reading of `text` as an item of `input.type`, before a night is filed under its start date. */
export function readItem(text: string, input: QuickInput): QuickReading {
  const { type } = input;
  const toks = tokensOf(text);
  let date: DateString | null = null;
  const times: number[] = [];
  let dur: number | null = null;
  let recur: Rule | null = null;
  let untilWord: string | null = null;
  let afterUntil = false;
  let preset: string | null = null;
  let open = false;
  let distance: number | null = null;
  const words: string[] = [];
  const later: string[] = [];
  for (const [i, raw] of toks.entries()) {
    const t = cleanToken(raw);
    const range = rangeOf(t);
    const time = timeOf(t);
    const length = lengthOf(t);
    const dated = dateOf(t, input.today);
    if (afterUntil) {
      // The date word right after an `until` is its value, not the start.
      untilWord = t;
      afterUntil = false;
      continue;
    }
    if (t === "until" && dateOf(cleanToken(toks[i + 1] ?? ""), input.today) !== null) {
      afterUntil = true;
      continue;
    }
    const kilometres = type.typeId === RUN_TYPE_ID ? /^(\d+(?:\.\d+)?)k$/.exec(t) : null;
    if (isFiller(t) && isData(cleanToken(toks[i + 1] ?? ""))) continue;
    if (isFiller(t)) words.push(raw);
    else if (dated !== null) date = dated;
    else if (range !== null) times.push(...range);
    else if (time !== null) times.push(time);
    else if (length !== null) dur = length;
    else if (recurOf(t) !== null) recur = recurOf(t);
    else if (t === `+${OPEN_WORD}`) open = true;
    else if (t.startsWith("+") && findPreset(input.presets, t.slice(1)) !== null) preset = findPreset(input.presets, t.slice(1));
    else if (kilometres) distance = Math.round(Number(kilometres[1]) * MIN_PER_KM);
    else {
      const name = t.startsWith("/") ? t.slice(1) : null;
      if (name !== null && input.commands.includes(name) && !later.includes(putFirst(name))) later.push(putFirst(name));
      words.push(raw);
    }
  }
  const joined = words.join(" ");
  const day: DateString = date ?? input.selected;
  const defaultStart = type.night ? NIGHT_START : day === input.today ? Math.min(Math.ceil(Math.max(input.now, 0) / 60) * 60, LAST_DEFAULT_START) : DEFAULT_START;
  const start = times[0] ?? defaultStart;
  const end = times[1];
  const length = end === undefined ? (dur ?? distance ?? type.defaultMinutes) : end > start ? end - start : end + DAY - start;
  const isBlock = type.typeId === BLOCK_TYPE_ID;
  const ended = untilWord === null ? null : untilOf(untilWord, recur, day, input.today);
  return {
    type_id: type.typeId,
    title: capitalised(joined) || type.label,
    date: day,
    start_min: start,
    dur_min: length,
    recur,
    until: ended?.day ?? null,
    preset: preset ?? findPreset(input.presets, joined.toLowerCase()),
    open: open && isBlock,
    warnings: [...(open && !isBlock ? [OPEN_IGNORED] : []), ...(ended?.warning ? [ended.warning] : []), ...later],
  };
}
