import type { Item } from "../lib/api";
import type { DateString, Minutes } from "../lib/dates";
import { nightStart } from "../lib/nights";
import { otherDay } from "../lib/time";
import { fromTimeInput, toTimeInput } from "../lib/timeInput";
import type { Detail } from "../state/detail";
import { CommitInput } from "./CommitInput";
import { DetailField } from "./DetailField";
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
  const recurring = () => props.item.recur !== null;
  // With scope `all` the date field moves the series start instead of one day.
  const wholeSeries = () => recurring() && props.detail.scope() === "all";
  return (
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
        minutes={props.item.start_min}
        onCommit={(minutes) => props.detail.setStart(props.night ? nightStart(minutes, props.item.start_min) : minutes)}
      />
      <TimeField
        label="End"
        area="end"
        date={props.date}
        minutes={props.item.start_min + props.item.dur_min}
        onCommit={(minutes) => props.detail.setEnd(minutes)}
      />
    </div>
  );
}

interface TimeFieldProps {
  label: string;
  area: string;
  /** The occurrence's day, which `minutes` counts from. */
  date: DateString;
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
