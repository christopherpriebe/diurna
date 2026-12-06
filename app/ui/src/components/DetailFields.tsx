import { createUniqueId } from "solid-js";
import type { Item } from "../lib/api";
import type { DateString, Minutes } from "../lib/dates";
import { nightStart } from "../lib/nights";
import { otherDay } from "../lib/time";
import { fromTimeInput, toTimeInput } from "../lib/timeInput";
import type { Detail } from "../state/detail";
import { CommitInput } from "./CommitInput";
import { DetailField } from "./DetailField";
import { Kbd } from "./Kbd";
import { RepeatEditor } from "./RepeatEditor";

/** Props for {@link DetailFields}. */
export interface DetailFieldsProps {
  /** The selection and actions. */
  detail: Detail;
  /** The stored item or series of the selection. */
  item: Item;
  /** The shown occurrence's day. */
  date: DateString;
  /** The item is a night of sleep (a background-layer type): a start typed before noon is after midnight. */
  night?: boolean;
}

/**
 * The editable fields of the detail panel in their grid: date, repeat (with
 * the series' end date), start and end. Each commits through {@link Detail}.
 */
export function DetailFields(props: DetailFieldsProps) {
  const keysId = createUniqueId();
  const recurring = () => props.item.recur !== null;
  // With scope `all` the date field moves the series start instead of one day.
  const wholeSeries = () => recurring() && props.detail.scope() === "all";
  return (
    <>
      <div class="dp-fields">
        <DetailField label={wholeSeries() ? "Repeats from" : "Date"} area="date">
          {(id) => (
            <CommitInput
              id={id}
              type="date"
              disabled={recurring() && props.detail.scope() === "future"}
              value={wholeSeries() ? props.item.date : props.date}
              onCommit={(value) => (value ? props.detail.setDate(value) : undefined)}
            />
          )}
        </DetailField>
        <RepeatEditor item={props.item} onRepeat={props.detail.setRepeat} onUntil={props.detail.setUntil} />
        <TimeField
          label="Start"
          area="start"
          date={props.date}
          describedBy={keysId}
          minutes={props.item.start_min}
          onCommit={(minutes) => props.detail.setStart(props.night ? nightStart(minutes, props.item.start_min) : minutes)}
        />
        <TimeField
          label="End"
          area="end"
          date={props.date}
          describedBy={keysId}
          minutes={props.item.start_min + props.item.dur_min}
          onCommit={(minutes) => props.detail.setEnd(minutes)}
        />
      </div>
      {/* The key caps below are drawn for the eye; a screen reader gets the same as words, as the description of Start and End (WCAG 1.3.1). */}
      <p class="visually-hidden" id={keysId}>
        Alt plus Up Arrow or Down Arrow moves the item 15 minutes earlier or later. Alt plus Shift plus Up Arrow or Down Arrow makes it 15 minutes shorter or longer. Alt plus Left Arrow or Right Arrow moves the item to the previous or next day. They work with focus on the item
        or a button of this panel, not in a text field.
      </p>
      <p class="dp-hint dp-keys" aria-hidden="true">
        <span>
          <Kbd>⌥</Kbd>
          <Kbd>↑</Kbd>
          <Kbd>↓</Kbd> move
        </span>
        <span>
          <Kbd>⌥</Kbd>
          <Kbd>←</Kbd>
          <Kbd>→</Kbd> day
        </span>
        <span>
          <Kbd>⌥</Kbd>
          <Kbd>⇧</Kbd>
          <Kbd>↑</Kbd>
          <Kbd>↓</Kbd> resize
        </span>
      </p>
    </>
  );
}

interface TimeFieldProps {
  label: string;
  area: string;
  /** The occurrence's day, which `minutes` counts from. */
  date: DateString;
  /** Id of the element that describes the field (the item's move and resize keys). */
  describedBy: string;
  /** The stored time, minutes from midnight (past 24h shows as the next day's clock time, with the day named beside it). */
  minutes: Minutes;
  /** Called with the typed time; an emptied or malformed field commits nothing. */
  onCommit: (minutes: Minutes) => Promise<unknown>;
}

/** A labelled `HH:MM` field of the grid that commits minutes from midnight. */
function TimeField(props: TimeFieldProps) {
  return (
    <DetailField label={props.label} area={props.area} day={otherDay(props.minutes, props.date)}>
      {(id) => (
        <CommitInput
          id={id}
          type="time"
          describedBy={props.describedBy}
          value={toTimeInput(props.minutes)}
          onCommit={(value) => {
            const minutes = fromTimeInput(value);
            return minutes === null ? undefined : props.onCommit(minutes);
          }}
        />
      )}
    </DetailField>
  );
}
