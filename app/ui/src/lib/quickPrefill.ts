/**
 * What a click on an empty slot of the grid writes into the quick-add line (D90): the day and the time of the slot in
 * the words quick-add reads (`tue 3:30pm `), so the user types only the title. A drag writes the range instead (D103,
 * `tue 3:30pm-5pm `).
 *
 * Everything here is pure. The day word is chosen so that quick-add, which reads a weekday name as the next such day
 * counted from today, gives back exactly the clicked date; the time is snapped down to the quarter hour.
 *
 * @module
 */
import { type DateString, MINUTES_PER_DAY, type Minutes, addDays, daysBetween, parseDate, weekdayShort } from "./dates";

/** The step a clicked time is snapped down to, in minutes. */
export const SLOT_STEP = 15;

/** A weekday name stands for a day only this many days ahead or fewer (7 would read as today). */
const WEEKDAY_SPAN = 6;

/** The time of day `minute` (0 to 1439) as quick-add reads it: `3pm`, `3:30pm`, `12am`, `12:15pm`. */
export function slotTime(minute: Minutes): string {
  const hour = Math.floor(minute / 60);
  const rest = minute % 60;
  const clock = hour % 12 === 0 ? 12 : hour % 12;
  return `${clock}${rest === 0 ? "" : `:${String(rest).padStart(2, "0")}`}${hour < 12 ? "am" : "pm"}`;
}

/**
 * The word that quick-add reads as `date` on `today`: `today`, `tomorrow`, a weekday name for the next 2 to 6 days, else
 * `M/D` (which quick-add reads in today's year) or, for a date in another year, ISO `YYYY-MM-DD`.
 */
export function dayWord(date: DateString, today: DateString): string {
  const ahead = daysBetween(today, date);
  if (ahead === 0) return "today";
  if (ahead === 1) return "tomorrow";
  if (ahead >= 2 && ahead <= WEEKDAY_SPAN) return weekdayShort(date).toLowerCase();
  const { year, month, day } = parseDate(date);
  return year === parseDate(today).year ? `${month}/${day}` : date;
}

/**
 * The words for a click at `minute` of the column of `date`: the day word and the time, snapped down to the quarter hour,
 * e.g. `tue 3:30pm`. The grid draws the first hour of the next day under a column (D53), so a `minute` of 1440 or more is
 * on the next date.
 */
export function slotWords(date: DateString, minute: Minutes, today: DateString): string {
  const snapped = Math.floor(minute / SLOT_STEP) * SLOT_STEP;
  const spill = Math.floor(snapped / MINUTES_PER_DAY);
  return `${dayWord(addDays(date, spill), today)} ${slotTime(snapped - spill * MINUTES_PER_DAY)}`;
}

/**
 * The words for a drag over `start` to `end` of the column of `date` (D103): the day word and the range as quick-add reads
 * it, `fri 3pm-4:30pm`. Minutes are as in {@link slotWords} (1440 and more are the next date), and the end may be past
 * midnight (`fri 11:30pm-12:30am`: a range that ends before it starts runs over midnight). A range of a whole day reads
 * `12am-12am`.
 */
export function slotRangeWords(date: DateString, start: Minutes, end: Minutes, today: DateString): string {
  const spill = Math.floor(start / MINUTES_PER_DAY);
  return `${dayWord(addDays(date, spill), today)} ${slotTime(start - spill * MINUTES_PER_DAY)}-${slotTime(end % MINUTES_PER_DAY)}`;
}

/** Where the last pre-fill sits in the line, to be found again when the next click replaces it. */
export interface Prefill {
  /** Offset of the pre-fill in the text. */
  at: number;
  /** The pre-fill as written, with its trailing space. */
  text: string;
}

/** The line after a click, and where its pre-fill is. */
export interface Filled {
  /** The new text of the line. */
  text: string;
  /** The pre-fill just written. */
  prefill: Prefill;
}

/**
 * Put `words` (from {@link slotWords}) into the line `current`. An earlier pre-fill that is still in the line, unedited,
 * is replaced in place and whatever was typed around it stays; otherwise the words go after the typed text, a space
 * between. The pre-fill ends with a space so the title can be typed at once.
 */
export function fillSlot(current: string, previous: Prefill | null, words: string): Filled {
  const text = `${words} `;
  if (previous && current.slice(previous.at, previous.at + previous.text.length) === previous.text) {
    return {
      text: current.slice(0, previous.at) + text + current.slice(previous.at + previous.text.length),
      prefill: { at: previous.at, text },
    };
  }
  const head = current === "" || /\s$/u.test(current) ? current : `${current} `;
  return { text: head + text, prefill: { at: head.length, text } };
}
