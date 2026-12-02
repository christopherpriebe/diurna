/**
 * Calendar-date helpers on `"YYYY-MM-DD"` strings.
 *
 * Everything here is pure: dates are plain strings, arithmetic goes through UTC
 * so daylight-saving changes cannot shift a day, and "now" only enters through
 * an injected {@link Clock}. Weeks start on Monday.
 */

/** A calendar date as `"YYYY-MM-DD"`, the form the backend uses. */
export type DateString = string;

/** Minutes from local midnight. May be negative or above 1440 for spans that cross midnight. */
export type Minutes = number;

/** Source of "now"; tests pass a fixed or mutable one. */
export type Clock = () => Date;

/** The clock that reads the system time. */
export const systemClock: Clock = () => new Date();

/** Minutes in a day. */
export const MINUTES_PER_DAY = 1440;

const MS_PER_DAY = 86_400_000;

const WEEKDAYS_SHORT = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] as const;
const WEEKDAYS_LONG = [
  "Monday",
  "Tuesday",
  "Wednesday",
  "Thursday",
  "Friday",
  "Saturday",
  "Sunday",
] as const;
const MONTHS_SHORT = [
  "Jan",
  "Feb",
  "Mar",
  "Apr",
  "May",
  "Jun",
  "Jul",
  "Aug",
  "Sep",
  "Oct",
  "Nov",
  "Dec",
] as const;
const MONTHS_LONG = [
  "January",
  "February",
  "March",
  "April",
  "May",
  "June",
  "July",
  "August",
  "September",
  "October",
  "November",
  "December",
] as const;

/** The parts of a calendar date. `month` is 1 to 12. */
export interface DateParts {
  year: number;
  month: number;
  day: number;
}

/**
 * Split a `"YYYY-MM-DD"` string into its parts.
 *
 * @throws RangeError if the string is malformed or not a real calendar date.
 */
export function parseDate(date: DateString): DateParts {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(date);
  if (!m) throw new RangeError(`not a YYYY-MM-DD date: ${JSON.stringify(date)}`);
  const parts = { year: Number(m[1]), month: Number(m[2]), day: Number(m[3]) };
  const check = new Date(Date.UTC(parts.year, parts.month - 1, parts.day));
  if (
    check.getUTCFullYear() !== parts.year ||
    check.getUTCMonth() !== parts.month - 1 ||
    check.getUTCDate() !== parts.day
  ) {
    throw new RangeError(`not a real calendar date: ${date}`);
  }
  return parts;
}

/** Format parts as `"YYYY-MM-DD"`. */
function formatDate(parts: DateParts): DateString {
  const p2 = (n: number) => String(n).padStart(2, "0");
  return `${String(parts.year).padStart(4, "0")}-${p2(parts.month)}-${p2(parts.day)}`;
}

/** Days since 1970-01-01 (UTC) of a date; the basis for date arithmetic. */
export function dayNumber(date: DateString): number {
  const { year, month, day } = parseDate(date);
  return Math.round(Date.UTC(year, month - 1, day) / MS_PER_DAY);
}

/** The date that is `dayNumber` days after 1970-01-01. */
function fromDayNumber(n: number): DateString {
  const d = new Date(n * MS_PER_DAY);
  return formatDate({ year: d.getUTCFullYear(), month: d.getUTCMonth() + 1, day: d.getUTCDate() });
}

/** `date` shifted by `days` (negative goes back). */
export function addDays(date: DateString, days: number): DateString {
  return fromDayNumber(dayNumber(date) + days);
}

/** Whole days from `from` to `to`; positive when `to` is later. */
export function daysBetween(from: DateString, to: DateString): number {
  return dayNumber(to) - dayNumber(from);
}

/**
 * Minute `min` of `date` on the timeline whose zero is the midnight that
 * starts `today`: `min` itself on `today`, `min + 1440` the day after,
 * negative before. It puts a time of any day on the scale of "now" on `today`
 * (minutes after local midnight), so the two can be compared directly.
 */
export function minutesFromNow(date: DateString, min: Minutes, today: DateString): Minutes {
  return daysBetween(today, date) * MINUTES_PER_DAY + min;
}

/** Weekday index with Monday as 0 and Sunday as 6. */
export function weekdayIndex(date: DateString): number {
  // 1970-01-01 was a Thursday (index 3).
  return (((dayNumber(date) + 3) % 7) + 7) % 7;
}

/** The Monday of the week that contains `date`. */
export function weekStart(date: DateString): DateString {
  return addDays(date, -weekdayIndex(date));
}

/** The seven dates of the week that starts on `start`, Monday first. */
export function weekDays(start: DateString): DateString[] {
  return Array.from({ length: 7 }, (_, i) => addDays(start, i));
}

/** The local calendar date of a JS `Date`. */
export function dateOf(instant: Date): DateString {
  return formatDate({
    year: instant.getFullYear(),
    month: instant.getMonth() + 1,
    day: instant.getDate(),
  });
}

/** Today's local date according to `clock`. */
export function today(clock: Clock): DateString {
  return dateOf(clock());
}

/** Minutes since local midnight of a JS `Date`, with fractional seconds. */
export function minutesOf(instant: Date): Minutes {
  return instant.getHours() * 60 + instant.getMinutes() + instant.getSeconds() / 60;
}

/** Whether `date` is today according to `clock`. */
export function isToday(date: DateString, clock: Clock): boolean {
  return date === today(clock);
}

/**
 * Title for the week that contains `date`, as in the design:
 * `Oct 12 – 18, 2026`, `Oct 26 – Nov 1, 2026` across months and
 * `Dec 28, 2026 – Jan 3, 2027` across years.
 */
export function formatWeekRange(date: DateString): string {
  const first = parseDate(weekStart(date));
  const last = parseDate(addDays(weekStart(date), 6));
  const a = `${MONTHS_SHORT[first.month - 1]} ${first.day}`;
  if (first.year !== last.year) {
    return `${a}, ${first.year} – ${MONTHS_SHORT[last.month - 1]} ${last.day}, ${last.year}`;
  }
  if (first.month !== last.month) {
    return `${a} – ${MONTHS_SHORT[last.month - 1]} ${last.day}, ${last.year}`;
  }
  return `${a} – ${last.day}, ${last.year}`;
}

/** Short weekday name (`Tue`) of a date. */
export function weekdayShort(date: DateString): string {
  return WEEKDAYS_SHORT[weekdayIndex(date)] ?? "";
}

/** Short month name (`Oct`) of a date. */
export function monthShort(date: DateString): string {
  return MONTHS_SHORT[parseDate(date).month - 1] ?? "";
}

/** The two parts of a column header: weekday abbreviation and day of month. */
export interface DayHeader {
  /** `Mon` to `Sun`. */
  weekday: string;
  /** Day of the month, 1 to 31. */
  day: number;
}

/** Header label parts of a day column, e.g. `{ weekday: "Mon", day: 12 }`. */
export function dayHeader(date: DateString): DayHeader {
  return { weekday: weekdayShort(date), day: parseDate(date).day };
}

/** Spoken form of a date, e.g. `Tuesday, October 13`. */
export function longDayLabel(date: DateString): string {
  const { month, day } = parseDate(date);
  return `${WEEKDAYS_LONG[weekdayIndex(date)] ?? ""}, ${MONTHS_LONG[month - 1] ?? ""} ${day}`;
}

/** Number of days in the month that contains `date`. */
export function daysInMonth(date: DateString): number {
  const { year, month } = parseDate(date);
  return new Date(Date.UTC(year, month, 0)).getUTCDate();
}

/** The first day of the month that contains `date`. */
export function monthStart(date: DateString): DateString {
  const { year, month } = parseDate(date);
  return formatDate({ year, month, day: 1 });
}

/**
 * `date` shifted by `months` calendar months. The day of the month is kept,
 * or clamped to the last day of a shorter target month (Jan 31 + 1 is Feb 28).
 */
export function addMonths(date: DateString, months: number): DateString {
  const { year, month, day } = parseDate(date);
  const index = year * 12 + (month - 1) + months;
  const y = Math.floor(index / 12);
  const m = index - y * 12 + 1;
  const lastDay = new Date(Date.UTC(y, m, 0)).getUTCDate();
  return formatDate({ year: y, month: m, day: Math.min(day, lastDay) });
}

/** Title of a single day, e.g. `Tue, Oct 13, 2026`. */
export function formatDayTitle(date: DateString): string {
  const { year, month, day } = parseDate(date);
  return `${weekdayShort(date)}, ${MONTHS_SHORT[month - 1] ?? ""} ${day}, ${year}`;
}

/** A day without its year, e.g. `Tue, Oct 13` (the prototype's `fmtDay`). */
export function formatDayShort(date: DateString): string {
  const { month, day } = parseDate(date);
  return `${weekdayShort(date)}, ${MONTHS_SHORT[month - 1] ?? ""} ${day}`;
}

/** A date without weekday or year, e.g. `Oct 13`. */
export function formatMonthDay(date: DateString): string {
  const { month, day } = parseDate(date);
  return `${MONTHS_SHORT[month - 1] ?? ""} ${day}`;
}

/** Label of the week that contains `date`, named by its Monday: `Week of Oct 12`. */
export function formatWeekOf(date: DateString): string {
  const { month, day } = parseDate(weekStart(date));
  return `Week of ${MONTHS_SHORT[month - 1] ?? ""} ${day}`;
}

/** Title of the month that contains `date`, e.g. `October 2026`. */
export function formatMonthTitle(date: DateString): string {
  const { year, month } = parseDate(date);
  return `${MONTHS_LONG[month - 1] ?? ""} ${year}`;
}

/** The Monday-first weekday abbreviations, for column headers. */
export const WEEKDAY_LABELS: readonly string[] = WEEKDAYS_SHORT;
