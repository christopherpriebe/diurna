/**
 * Reading "copy to fri" typed into the search palette: the offer to copy the
 * day or the week on screen onto another one (D96 in `docs/decisions.md`).
 * Navigation and wording only; what is copied is decided by the backend's
 * `copy_days`.
 *
 * The forms: `copy to <date>`, `copy day to <date>` and `copy week to <date>`
 * (the date is anything `parseJumpDate` reads; case and spacing do not
 * matter). Without `day` or `week` the view decides: the day view copies the
 * selected day, the week and month views the selected date's week. The target
 * of a week is the week that contains the date. Copying a day or a week onto
 * itself is not offered.
 *
 * A range of days (D124): `copy <A> <sep> <B> to <C>`, with `<sep>` one of `-`,
 * `–`, `—`, `through` and `thru` (spacing free): `copy mon-wed to next mon`,
 * `copy oct 12-14 to oct 19`, `copy oct 12 thru 14 to oct 19`. `A` is any date
 * `parseJumpDate` reads against today, except a bare weekday, which is read in
 * the shown week (`copy mon-wed` is that week's Monday to Wednesday). `B` is
 * read from `A`: a weekday is the next one on or after `A`, a bare day number
 * is that day of `A`'s month, anything else as a date. `C` is read against
 * today and is the first day of the target, except a bare weekday, which is the
 * first such day after `B` (`copy mon-wed to thu` lands right after the range,
 * whatever week is shown). Each place the separator could be is tried in turn
 * (an ISO date holds dashes), the first split that reads as a range that can be
 * copied wins. A range of one day, of more than 31, or one that overlaps its own
 * target is not offered.
 *
 * @module
 */
import { type DateString, addDays, daysBetween, daysInMonth, formatDayShort, formatMonthDay, parseDate, weekStart } from "./dates";
import { isWeekdayName, parseJumpDate } from "./jumpDate";
import type { ViewMode } from "./view";

/** What every copy the palette offers has. */
interface CopyOfferBase {
  /** The source: the day, the Monday of the week, or the first day of the range. */
  from: DateString;
  /** The target: the day, the Monday of the week, or the first day of the target range. */
  to: DateString;
  /** The row's text, "Copy Wed, Oct 14 to Fri, Oct 16". */
  label: string;
  /** The source in words, "Wed, Oct 14", "the week of Oct 12" or "Mon, Oct 12 – Wed, Oct 14". */
  source: string;
  /** The target in words, "Fri, Oct 16", "the week of Oct 19" or "Mon, Oct 19 – Wed, Oct 21". */
  target: string;
}

/** A copy the palette offers: a day, a week (`days` says which) or a range of days (`through` is its last day, D124). */
export type CopyOffer =
  | (CopyOfferBase & {
      /** `1` for a day, `7` for a week. */
      days: 1 | 7;
      through?: undefined;
    })
  | (CopyOfferBase & {
      /** A range has no fixed length: `null`. */
      days: null;
      /** The last day of the source range, 2 to 31 days from `from`. */
      through: DateString;
    });

/** The most days a range copies (`api::copy_range`), and one day is not offered. */
const MAX_RANGE_DAYS = 31;

const QUERY = /^copy(?:\s+(day|week))?\s+to\s+(.+)$/;

/**
 * The copy `text` asks for, or `null` when it is not one or would copy onto
 * itself. `today` is what the date's relative forms read against; `mode` and
 * `selected` say what is on screen.
 */
export function copyOffer(text: string, today: DateString, mode: ViewMode, selected: DateString): CopyOffer | null {
  const normal = text.toLowerCase().replace(/\s+/g, " ").trim();
  const match = QUERY.exec(normal);
  if (!match) return rangeOffer(normal, today, weekStart(selected));
  const target = parseJumpDate(match[2] ?? "", today);
  if (target === null) return null;
  const days = (match[1] ?? (mode === "day" ? "day" : "week")) === "day" ? 1 : 7;
  const from = days === 1 ? selected : weekStart(selected);
  const to = days === 1 ? target : weekStart(target);
  if (from === to) return null;
  const words = (date: DateString) => (days === 1 ? formatDayShort(date) : `the week of ${formatMonthDay(date)}`);
  return { from, to, days, label: `Copy ${words(from)} to ${words(to)}`, source: words(from), target: words(to) };
}

const RANGE_QUERY = /^copy (.+?) to (.+)$/;

/** Every place in `middle` where a separator could be: `[start, end)` of each `-`, `–`, `—`, `through` and `thru`. */
function separators(middle: string): [number, number][] {
  const found: [number, number][] = [];
  for (const m of middle.matchAll(/-|–|—|through|thru/g)) found.push([m.index, m.index + m[0].length]);
  return found;
}

/** The last day of a range written `from` and `end`: a bare day number is that day of `from`'s month, else a date read from `from`. */
function readEnd(end: string, from: DateString): DateString | null {
  const bare = /^(\d{1,2})(?:st|nd|rd|th)?$/.exec(end);
  if (bare?.[1] === undefined) return parseJumpDate(end, from);
  const day = Number(bare[1]);
  if (day < 1 || day > daysInMonth(from)) return null;
  const { year, month } = parseDate(from);
  return `${String(year).padStart(4, "0")}-${String(month).padStart(2, "0")}-${String(day).padStart(2, "0")}`;
}

/** The range copy `text` (already lower-cased, with single spaces) asks for, or `null`. `weekOf` is the Monday that bare weekdays are read in. */
function rangeOffer(text: string, today: DateString, weekOf: DateString): CopyOffer | null {
  const match = RANGE_QUERY.exec(text);
  if (!match) return null;
  const [middle, target] = [match[1] ?? "", match[2] ?? ""];
  const targetDay = isWeekdayName(target);
  const plain = targetDay ? null : parseJumpDate(target, today);
  if (!targetDay && plain === null) return null;
  for (const [start, end] of separators(middle)) {
    const startText = middle.slice(0, start).trim();
    const endText = middle.slice(end).trim();
    const from = parseJumpDate(startText, isWeekdayName(startText) ? weekOf : today);
    const through = from === null ? null : readEnd(endText, from);
    if (from === null || through === null) continue;
    // A bare weekday is the first such day after the range, so it lands next to it whatever week is shown.
    const to = plain ?? parseJumpDate(target, addDays(through, 1));
    if (to === null) continue;
    const length = daysBetween(from, through) + 1;
    const offset = daysBetween(from, to);
    if (length < 2 || length > MAX_RANGE_DAYS || Math.abs(offset) < length) continue;
    const words = (first: DateString, last: DateString) => `${formatDayShort(first)} – ${formatDayShort(last)}`;
    const landing = addDays(to, length - 1);
    return {
      from,
      through,
      to,
      days: null,
      label: `Copy ${words(from, through)} to ${formatDayShort(to)}`,
      source: words(from, through),
      target: words(to, landing),
    };
  }
  return null;
}

/** What to tell the user once `copied` items were made (or none) by `offer`. */
export function copiedMessage(offer: CopyOffer | null, copied: number): string {
  if (!offer) return "";
  if (copied === 0) return `Nothing to copy ${offer.days === 1 ? "on" : "in"} ${offer.source}`;
  return `Copied ${copied} ${copied === 1 ? "item" : "items"} to ${offer.target}`;
}
