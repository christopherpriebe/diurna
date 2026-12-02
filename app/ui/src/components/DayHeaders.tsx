import { type Accessor, Index } from "solid-js";
import type { DayWarning } from "../lib/api";
import { type DateString, dayHeader, isToday, longDayLabel } from "../lib/dates";
import { WarningDot, WarningText } from "./WarningDot";

/** Props for {@link DayHeaders}. */
export interface DayHeadersProps {
  /** The dates to head, one button each: the seven days of the week, also in the day view (the strip). */
  days: readonly DateString[];
  /** The selected date; its button has `aria-current="date"` and is underlined. */
  selected: DateString;
  /** Source of "now", to emphasise today's header. */
  now: Accessor<Date>;
  /** Called with the date of the activated header. */
  onSelectDay: (date: DateString) => void;
  /** The plugins' warnings about a day, worst first; a day with some is marked and the button is described by them. */
  warnings?: (date: DateString) => DayWarning[];
}

/**
 * DOM id of the header button of `date`, so other elements (the edge markers)
 * can name the day they belong to with `aria-describedby`.
 */
export function dayHeaderId(date: DateString): string {
  return `wk-head-${date}`;
}

/**
 * The day headers above the time grid: one button per day that selects its
 * date. The name starts with the visible text and adds the long date, e.g.
 * `Wed 14, Wednesday, October 14`, and `, today` for today. Today is drawn in
 * ink; the selected day (what quick-add targets) has `aria-current="date"` and
 * a 2px underline. A day a plugin warns about carries a marker toned by the
 * worst severity, and the warnings' text describes the button. The buttons are
 * keyed by position, so keyboard focus stays on the same weekday slot when the
 * week changes under it.
 */
export function DayHeaders(props: DayHeadersProps) {
  return (
    <Index each={props.days}>
      {(date) => {
        const h = () => dayHeader(date());
        const today = () => isToday(date(), props.now);
        const selected = () => props.selected === date();
        const name = () => {
          const long = `${h().weekday} ${h().day}, ${longDayLabel(date())}`;
          return today() ? `${long}, today` : long;
        };
        const warnings = () => props.warnings?.(date()) ?? [];
        const descriptionId = `${dayHeaderId(date())}-warnings`;
        return (
          <button
            type="button"
            id={dayHeaderId(date())}
            class="wk-head"
            classList={{ "wk-head--today": today(), "wk-head--selected": selected() }}
            aria-label={name()}
            aria-current={selected() ? "date" : undefined}
            aria-describedby={warnings().length > 0 ? descriptionId : undefined}
            data-date={date()}
            onClick={() => props.onSelectDay(date())}
          >
            <span class="wk-dow">{h().weekday}</span>
            <span class="wk-dom">{h().day}</span>
            <WarningDot warnings={warnings()} base="wk-warn" />
            <WarningText warnings={warnings()} id={descriptionId} />
          </button>
        );
      }}
    </Index>
  );
}
