/**
 * Reading a date typed into the search palette ("dec 3"), to jump to it (D88
 * in `docs/decisions.md`). This is navigation, not data: the core's quick-add
 * parser (`crates/diurna-core/src/quick.rs`) stays the authority for the date
 * of an item, and this reads a superset of what it takes for dates (month
 * names, ordinals, years, `next` and `last`, `yesterday`).
 *
 * The whole text must be the date: "dec 3 dentist" is not one. Case, extra
 * spaces and commas are ignored. The forms, with `today` the date given:
 *
 * - `today`, `tomorrow` / `tmr` / `tmrw`, `yesterday`;
 * - a weekday (`mon`, `tues`, `thursday`, ... the names quick-add takes): the
 *   next such day, `today` itself if it is that weekday, as in quick-add;
 * - `next <weekday>`: one week after the bare weekday (so `next wed` on a
 *   Wednesday is a week away, and `next fri` on a Wednesday is the Friday of
 *   next week, not this one);
 * - `last <weekday>`: the latest such day strictly before `today`;
 * - a month (name, or its three letters, or `sept`) with a day, in either
 *   order, the day with an optional ordinal suffix (`dec 3`, `3 dec`,
 *   `December 3rd`), optionally followed by a four-digit year (`dec 3 2027`,
 *   `3 dec 2027`, `dec 3, 2027`);
 * - the month and the day may touch (`dec3`, `3dec`, `dec3rd`), and a year
 *   may follow (`dec3 2027`);
 * - a two-digit year `yy` is `20yy`, in the slash form (`12/3/27`) and in the
 *   month-name forms when an apostrophe or a comma comes before it (`dec 3 '27`,
 *   `dec 3, 27`, `3 dec '27`); without one (`dec 3 20`) it is not a year;
 * - `M/D` and `M/D/YYYY`, and ISO `YYYY-MM-DD`;
 * - a span from `today`: `in 3 days`, `in 2 weeks`, `in a week`, `in 2 months`
 *   (`a` is one; the number is up to three digits, `0` is today) and
 *   `3 days ago`, `2 weeks ago`, `a month ago`; and the signed shorthand `+3d`,
 *   `-2w`;
 * - `next week` / `last week`: the Monday of next / last week (the week
 *   view runs Monday to Sunday); `next month` / `last month`: the same day of
 *   the month, clamped to the shorter month, as the month view's arrows move
 *   (`next month` on 31 January is 28 February);
 * - an ISO week number, `w49`, `wk 49`, `week 49` (the space is optional): the
 *   Monday of that week of `today`'s calendar year, past or not. Week 1 is the
 *   one with 4 January, so `w1` can be a Monday in the previous December, and
 *   week 53 exists only in years that have one (`w53` is `null` in 2027).
 *
 * The bare words (`week`, `in`, `days`, `next`, `w`) are not dates.
 *
 * Without a year the year is `today`'s, even if that date is past: `jan 1` on
 * 31 December is the first of January this year, as quick-add's `M/D` is.
 * Anything that is not a real calendar date (`feb 30`, `13/1`, `feb 29` in a
 * year that is not a leap year) gives `null`.
 *
 * @module
 */
import {
  type DateString,
  addDays,
  addMonths,
  daysBetween,
  parseDate,
  weekStart,
  weekdayIndex,
} from "./dates";

const MONTHS: Readonly<Record<string, number>> = {
  jan: 1,
  january: 1,
  feb: 2,
  february: 2,
  mar: 3,
  march: 3,
  apr: 4,
  april: 4,
  may: 5,
  jun: 6,
  june: 6,
  jul: 7,
  july: 7,
  aug: 8,
  august: 8,
  sep: 9,
  sept: 9,
  september: 9,
  oct: 10,
  october: 10,
  nov: 11,
  november: 11,
  dec: 12,
  december: 12,
};

/** Monday is 0, as in `dates.ts`; the names are those of the core's quick-add. */
const WEEKDAYS: Readonly<Record<string, number>> = {
  mon: 0,
  monday: 0,
  tue: 1,
  tues: 1,
  tuesday: 1,
  wed: 2,
  weds: 2,
  wednesday: 2,
  thu: 3,
  thur: 3,
  thurs: 3,
  thursday: 3,
  fri: 4,
  friday: 4,
  sat: 5,
  saturday: 5,
  sun: 6,
  sunday: 6,
};

/** Whether `text` is one bare weekday name (`mon`, `Thursday`, ...), which `parseJumpDate` reads as the next such day. */
export function isWeekdayName(text: string): boolean {
  return WEEKDAYS[text.trim().toLowerCase()] !== undefined;
}

/** The real calendar date of the parts, or `null`. Years are four digits. */
function makeDate(year: number, month: number, day: number): DateString | null {
  if (year < 1000 || year > 9999) return null;
  const p2 = (n: number) => String(n).padStart(2, "0");
  try {
    const text = `${year}-${p2(month)}-${p2(day)}`;
    parseDate(text);
    return text;
  } catch {
    return null;
  }
}

/** A day of the month written `3`, `03`, `3rd`: its number, or `null`. */
function dayNumber(token: string): number | null {
  const m = /^(\d{1,2})(?:st|nd|rd|th)?$/.exec(token);
  return m?.[1] === undefined ? null : Number(m[1]);
}

/** Split `dec3`, `dec3rd` and `3dec` into two words; any other word stays as it is. */
function unglue(token: string): string[] {
  const monthDay = /^([a-z]+)(\d{1,2}(?:st|nd|rd|th)?)$/.exec(token);
  if (
    monthDay?.[1] !== undefined &&
    monthDay[2] !== undefined &&
    MONTHS[monthDay[1]] !== undefined
  ) {
    return [monthDay[1], monthDay[2]];
  }
  const dayMonth = /^(\d{1,2}(?:st|nd|rd|th)?)([a-z]+)$/.exec(token);
  if (
    dayMonth?.[1] !== undefined &&
    dayMonth[2] !== undefined &&
    MONTHS[dayMonth[2]] !== undefined
  ) {
    return [dayMonth[1], dayMonth[2]];
  }
  return [token];
}

/** The year of four digits as written, or of two (`27`): 20yy. */
function fullYear(digits: string): number {
  return Number(digits.length === 2 ? `20${digits}` : digits);
}

/** A four-digit year: its number, or `null`. */
function yearNumber(token: string): number | null {
  return /^\d{4}$/.test(token) ? Number(token) : null;
}

/** The weekday on or after `today`'s date, plus `weeks` weeks. */
function weekdayOnOrAfter(
  index: number,
  today: DateString,
  weeks: number,
): DateString {
  return addDays(today, ((index - weekdayIndex(today) + 7) % 7) + 7 * weeks);
}

/** The latest weekday strictly before `today`. */
function weekdayBefore(index: number, today: DateString): DateString {
  return addDays(today, -(((weekdayIndex(today) - index + 6) % 7) + 1));
}

/** `today` moved by `count` of `unit` (`day`, `week` or `month`, singular or plural). */
function shifted(
  today: DateString,
  count: number,
  unit: string,
): DateString | null {
  const result = (() => {
    switch (unit) {
      case "day":
      case "days":
        return addDays(today, count);
      case "week":
      case "weeks":
        return addDays(today, 7 * count);
      case "month":
      case "months":
        return addMonths(today, count);
      default:
        return null;
    }
  })();
  return result === null ? null : inRange(result);
}

/** `date` if its year has four digits, else `null`. */
function inRange(date: DateString): DateString | null {
  const year = parseDate(date).year;
  return year >= 1000 && year <= 9999 ? date : null;
}

/** A count of up to three digits, or `a` for one: its number, or `null`. */
function countNumber(token: string): number | null {
  if (token === "a") return 1;
  return /^\d{1,3}$/.test(token) ? Number(token) : null;
}

/** The Monday of ISO week 1 of `year`: the week that has 4 January. */
function isoWeekOne(year: number): DateString {
  return weekStart(`${String(year).padStart(4, "0")}-01-04`);
}

/** The Monday of ISO week `week` of `today`'s calendar year, or `null` if the year has no such week. */
function isoWeek(week: number, today: DateString): DateString | null {
  const year = parseDate(today).year;
  const first = isoWeekOne(year);
  // Dec 28 is always in the last week of its ISO year.
  const lastWeek =
    daysBetween(first, weekStart(`${String(year).padStart(4, "0")}-12-28`)) /
      7 +
    1;
  if (week < 1 || week > lastWeek) return null;
  return inRange(addDays(first, 7 * (week - 1)));
}

/** One word: `today`, `tomorrow`, a weekday, `M/D`, `M/D/YYYY`, an ISO date, `+3d` or `w49`. */
function single(token: string, today: DateString): DateString | null {
  switch (token) {
    case "today":
      return today;
    case "tomorrow":
    case "tmr":
    case "tmrw":
      return addDays(today, 1);
    case "yesterday":
      return addDays(today, -1);
  }
  const weekday = WEEKDAYS[token];
  if (weekday !== undefined) return weekdayOnOrAfter(weekday, today, 0);
  const iso = /^(\d{4})-(\d{2})-(\d{2})$/.exec(token);
  if (iso) return makeDate(Number(iso[1]), Number(iso[2]), Number(iso[3]));
  const signed = /^([+-])(\d{1,3})([dw])$/.exec(token);
  if (signed) {
    const count = Number(signed[2]) * (signed[1] === "-" ? -1 : 1);
    return shifted(today, count, signed[3] === "d" ? "day" : "week");
  }
  const week = /^(?:w|wk|week)(\d{1,2})$/.exec(token);
  if (week?.[1] !== undefined) return isoWeek(Number(week[1]), today);
  const slash = /^(\d{1,2})\/(\d{1,2})(?:\/(\d{4}|\d{2}))?$/.exec(token);
  if (slash) {
    const year =
      slash[3] === undefined ? parseDate(today).year : fullYear(slash[3]);
    return makeDate(year, Number(slash[1]), Number(slash[2]));
  }
  return null;
}

/** A month and a day in either order, then an optional year. */
function named(tokens: string[], today: DateString): DateString | null {
  const [first, second, third] = tokens;
  if (first === undefined || second === undefined) return null;
  const year = third === undefined ? parseDate(today).year : yearNumber(third);
  if (year === null) return null;
  const monthFirst = MONTHS[first];
  const month = monthFirst ?? MONTHS[second];
  const day = dayNumber(monthFirst === undefined ? first : second);
  if (month === undefined || day === null) return null;
  return makeDate(year, month, day);
}

/** Two or three words that are a span: `in 3 days`, `3 days ago`, `next week`, `week 49`, ... */
function spoken(tokens: string[], today: DateString): DateString | null {
  const [first, second, third] = tokens;
  if (first === undefined || second === undefined) return null;
  if (tokens.length === 2) {
    if (first === "next" || first === "last") {
      const sign = first === "next" ? 1 : -1;
      if (second === "week")
        return inRange(addDays(weekStart(today), 7 * sign));
      if (second === "month") return inRange(addMonths(today, sign));
      return null;
    }
    if (/^(?:w|wk|week)$/.test(first) && /^\d{1,2}$/.test(second))
      return isoWeek(Number(second), today);
    return null;
  }
  if (tokens.length !== 3 || third === undefined) return null;
  if (first === "in") {
    const count = countNumber(second);
    return count === null ? null : shifted(today, count, third);
  }
  if (third === "ago") {
    const count = countNumber(first);
    return count === null ? null : shifted(today, -count, second);
  }
  return null;
}

/**
 * A month-name date whose year is two digits written after an apostrophe or a
 * comma (`dec 3 '27`, `dec 3, 27`, `3 dec '27`): the date with the year 20yy.
 * `null` for anything else, which the other forms then read.
 */
function markedShortYear(text: string, today: DateString): DateString | null {
  const m = /^(.*\S)\s*[,'\u2019]\s*(\d{2})$/.exec(text.toLowerCase().trim());
  const head = m?.[1];
  const yy = m?.[2];
  if (head === undefined || yy === undefined) return null;
  const words = head
    .replace(/,/g, " ")
    .split(/\s+/)
    .filter((t) => t !== "")
    .flatMap(unglue);
  if (words.length !== 2) return null;
  return named([...words, `20${yy}`], today);
}

/**
 * The date `text` names, with `today` the date "today" and the year-less forms
 * refer to, or `null` when `text` is not wholly a date (see the module docs
 * for the forms).
 */
export function parseJumpDate(
  text: string,
  today: DateString,
): DateString | null {
  const marked = markedShortYear(text, today);
  if (marked !== null) return marked;
  const words = text
    .toLowerCase()
    .replace(/,/g, " ")
    .split(/\s+/)
    .filter((t) => t !== "");
  const [first, second] = words;
  if (first === undefined) return null;
  if (words.length === 1) {
    const glued = unglue(first);
    return glued.length === 1 ? single(first, today) : named(glued, today);
  }
  if (words.length === 2 && (first === "next" || first === "last")) {
    const weekday = second === undefined ? undefined : WEEKDAYS[second];
    if (weekday !== undefined) {
      return first === "next"
        ? weekdayOnOrAfter(weekday, today, 1)
        : weekdayBefore(weekday, today);
    }
    return spoken(words, today);
  }
  const spanned = spoken(words, today);
  if (spanned !== null) return spanned;
  const tokens = words.flatMap(unglue);
  if (tokens.length === 2 || tokens.length === 3) return named(tokens, today);
  return null;
}
