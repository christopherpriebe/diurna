/**
 * The demo's reader of a typed todo line, a TypeScript twin of
 * `diurna_core::tasks::parse_task_line`: `Write report due fri !high 1h30`
 * becomes the text "Write report" with a due date, a priority and an
 * estimate. Both run the cases in `crates/diurna-core/tests/task_line_cases.json`
 * (see `taskLine.test.ts`), so they cannot drift apart; change the grammar in
 * both and in that file.
 *
 * Words are split on Unicode whitespace and matched with one trailing `,`, `.`,
 * `;` or `:` removed. `due`, dates and priorities ignore case; the units of an
 * estimate do not (`3M` is text). Anything the line cannot use stays in the
 * text. A weekday means the next such day, today included; `M/D` is that day in
 * today's year, with no rollover. The first value of each kind wins; a second
 * one, an unreadable date after `due` or an estimate outside 1 to 1440 minutes
 * stays in the text with a warning. An estimate is one duration word (`45m`,
 * `1.5h`, `1h30m`, `1h30`) or an hours word and a minutes word (`1h 30min`).
 *
 * @module
 */
import type { Priority, TaskFields } from "../lib/api";
import { type DateString, addDays, parseDate, weekdayIndex } from "../lib/dates";

/** A line read into fields, with a warning for each word it could not use. */
export interface TaskLine {
  fields: TaskFields;
  warnings: string[];
}

const MIN_ESTIMATE = 1;
const MAX_ESTIMATE = 1440;
/** Durations above this are rejected, as in the Rust reader (half of `i32::MAX`). */
const MAX_DURATION = 1_073_741_823;

const WEEKDAYS: Readonly<Record<string, number>> = {
  mon: 0, monday: 0,
  tue: 1, tues: 1, tuesday: 1,
  wed: 2, weds: 2, wednesday: 2,
  thu: 3, thur: 3, thurs: 3, thursday: 3,
  fri: 4, friday: 4,
  sat: 5, saturday: 5,
  sun: 6, sunday: 6,
};

/** The word without one trailing `,`, `.`, `;` or `:`. */
const trimPunct = (word: string): string => (/[,.;:]$/.test(word) ? word.slice(0, -1) : word);

/** The characters Rust's `str::split_whitespace` splits on (Unicode `White_Space`). */
const WHITESPACE = /[\t-\r \u0085\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000]+/;

/** `date` if it is a real calendar date. */
function real(year: number, month: number, day: number): DateString | null {
  const text = `${String(year).padStart(4, "0")}-${String(month).padStart(2, "0")}-${String(day).padStart(2, "0")}`;
  try {
    parseDate(text);
    return text;
  } catch {
    return null;
  }
}

/**
 * The date a due word names against `today`: `today`, `tomorrow` (`tmr`,
 * `tmrw`), a weekday name, `M/D` or `YYYY-MM-DD`; `null` for anything else.
 */
export function parseDue(word: string, today: DateString): DateString | null {
  const t = trimPunct(word).toLowerCase();
  if (t === "today") return today;
  if (t === "tomorrow" || t === "tmr" || t === "tmrw") return addDays(today, 1);
  const weekday = WEEKDAYS[t];
  if (weekday !== undefined) return addDays(today, (weekday - weekdayIndex(today) + 7) % 7);
  const monthDay = /^(\d{1,2})\/(\d{1,2})$/.exec(t);
  if (monthDay) return real(parseDate(today).year, Number(monthDay[1]), Number(monthDay[2]));
  return /^\d{4}-\d{2}-\d{2}$/.test(t) ? real(Number(t.slice(0, 4)), Number(t.slice(5, 7)), Number(t.slice(8, 10))) : null;
}

/** Minutes in a quick-add duration word (`45m`, `1.5h`, `1h30m`, `2hrs`), or `null`. */
function duration(word: string): number | null {
  const m = /^(?:(\d+(?:\.\d+)?)h(?:ours|our|rs|r)?)?(?:(\d+)m(?:ins|in)?)?$/.exec(word);
  if (!m || (m[1] === undefined && m[2] === undefined)) return null;
  const total = Math.round(Number(m[1] ?? 0) * 60 + Number(m[2] ?? 0));
  return total > MAX_DURATION ? null : total;
}

/** A duration word, or `1h30`, where the minutes have no unit. */
function durationWord(t: string): number | null {
  const plain = duration(t);
  if (plain !== null) return plain;
  const bare = /^(\d+)h(\d{1,2})$/.exec(t);
  return bare ? duration(`${t}m`) : null;
}

/** Minutes in a duration word made of hours only (`1h`, `1.5h`, `2hrs`). */
const hoursWord = (t: string): number | null => (/^[\d.]+h[a-z]*$/.test(t) ? duration(t) : null);

/** Minutes in a duration word made of minutes only (`30m`, `30min`). */
const minutesWord = (t: string): number | null => (/^\d+m[a-z]*$/.test(t) ? duration(t) : null);

/**
 * The estimate a word (and, for `1h 30m`, the one after it) reads as, with the
 * number of words it took. Both have their trailing punctuation removed and
 * keep their case: the units are lower case.
 */
function estimateAt(word: string, next: string | undefined): [number, number] | null {
  const hours = hoursWord(word);
  const minutes = hours !== null && next !== undefined ? minutesWord(next) : null;
  if (hours !== null && minutes !== null) return [hours + minutes, 2];
  const single = durationWord(word);
  return single === null ? null : [single, 1];
}

/** The priority a lower-cased word sets, if it is a priority word. */
function priorityWord(t: string): Priority | null {
  if (!t.startsWith("!")) return null;
  switch (t.slice(1)) {
    case "":
    case "high":
      return "high";
    case "low":
      return "low";
    case "normal":
      return "normal";
    default:
      return null;
  }
}

/** Handle `due <next>`; whether the pair was taken. */
function takeDue(reading: TaskLine, next: string | undefined, today: DateString): boolean {
  if (next === undefined) return false;
  const date = parseDue(next, today);
  if (date === null) {
    // Only a word that looks like a date is worth a warning; "due 45m" is a
    // due word in the text and an estimate.
    if (/[/-]/.test(next)) reading.warnings.push(`Couldn't read "${next}" as a due date`);
    return false;
  }
  if (reading.fields.due !== null) {
    reading.warnings.push(`Already due ${reading.fields.due}: "due ${next}" stays in the text`);
    return false;
  }
  reading.fields.due = date;
  return true;
}

/** Set the priority unless one is set; whether it was taken. */
function takePriority(reading: TaskLine, raw: string, priority: Priority): boolean {
  if (reading.fields.priority !== null) {
    reading.warnings.push(`Priority already set: "${raw}" stays in the text`);
    return false;
  }
  reading.fields.priority = priority;
  return true;
}

/** Set the estimate unless one is set or it is out of bounds; whether it was taken. `shown` is the words it was read from. */
function takeEstimate(reading: TaskLine, shown: string, minutes: number): boolean {
  if (minutes < MIN_ESTIMATE || minutes > MAX_ESTIMATE) {
    reading.warnings.push(`An estimate is ${MIN_ESTIMATE} to ${MAX_ESTIMATE} minutes: "${shown}" stays in the text`);
    return false;
  }
  if (reading.fields.estimate_min !== null) {
    reading.warnings.push(`Estimate already set: "${shown}" stays in the text`);
    return false;
  }
  reading.fields.estimate_min = minutes;
  return true;
}

/** Read a task line against `today` (see the module notes). */
export function parseTaskLine(line: string, today: DateString): TaskLine {
  const tokens = line.split(WHITESPACE).filter((t) => t !== "");
  const reading: TaskLine = {
    fields: { text: "", due: null, priority: null, estimate_min: null },
    warnings: [],
  };
  const words: string[] = [];
  let i = 0;
  while (i < tokens.length) {
    const raw = tokens[i] as string;
    const next = tokens[i + 1];
    const bare = trimPunct(raw);
    const lower = bare.toLowerCase();
    const priority = priorityWord(lower);
    // Whether a field took the words it read, and how many it read; if not, they are text.
    let taken = false;
    let read = 1;
    if (lower === "due") {
      taken = takeDue(reading, next, today);
      if (taken) read = 2;
    } else if (priority !== null) {
      taken = takePriority(reading, raw, priority);
    } else {
      const estimate = estimateAt(bare, next === undefined ? undefined : trimPunct(next));
      if (estimate !== null) {
        read = estimate[1];
        taken = takeEstimate(reading, tokens.slice(i, i + read).join(" "), estimate[0]);
      }
    }
    if (!taken) words.push(...tokens.slice(i, i + read));
    i += read;
  }
  reading.fields.text = words.join(" ");
  return reading;
}
