import { type Accessor, Show } from "solid-js";
import { classNames } from "../lib/classNames";
import type { DateString } from "../lib/dates";
import { occurrenceKey } from "../lib/detailLabel";
import { itemLabel } from "../lib/itemLabel";
import type { PlacedBand } from "../lib/layout";
import { formatTime } from "../lib/time";
import { verticalPosition } from "./boxStyle";

/** Props for {@link SleepBand}. */
export interface SleepBandProps {
  /** The night as laid out in this column; an accessor so the band keeps its element across relayouts. */
  band: Accessor<PlacedBand>;
  /** `id@date` of the selected occurrence; its band is ringed. */
  selectedKey?: string | null;
  /** Called with the item id and the occurrence date when the night is opened. */
  onSelect: (itemId: string, date: DateString) => void;
}

/**
 * One night of sleep in a day column: a tinted band across the whole column,
 * ruled at the bedtime and at the wake time (where they fall in this column),
 * with the logged night as a darker fill; once a night is logged the rules and
 * the label are on that fill, at the real bedtime and wake time. It is a button so the night can be
 * opened (and logged) like any item, but sits below every card. A standing
 * proposal is drawn the same way and opens its proposal card, where its actual
 * can be logged (which accepts it).
 */
export function SleepBand(props: SleepBandProps) {
  const band = () => props.band();
  const occ = () => band().occurrence;
  // Once the night is logged the rules and the label belong to the logged fill: they mark the real bedtime and wake time.
  const classes = () => (!band().planMarks ? [] : [band().bedRule && "wk-sleep--bed", band().wakeRule && "wk-sleep--wake"]);
  const label = () => {
    const time = formatTime(band().labelMinute);
    return band().bedRule ? `bed ${time}` : `wake ${time}`;
  };
  const loggedLabel = (marks: NonNullable<PlacedBand["logged"]>) =>
    `${marks.wakeRule ? "wake" : "bed"} ${formatTime(marks.labelMinute)}`;
  const selected = () => props.selectedKey === occurrenceKey(occ().item_id, occ().date);
  const aria = () => itemLabel(occ(), band().continued);
  const labelText = () => (
    <Show when={band().planMarks && band().labelled}>
      <span class="wk-sleep-label" aria-hidden="true">
        {label()}
      </span>
    </Show>
  );
  return (
    <>
      <button
        type="button"
        class={classNames("wk-sleep", ...classes(), band().proposal && "wk-sleep--proposal", selected() && "wk-sleep--selected")}
        aria-label={band().proposal ? aria().replace(", planned", ", proposed") : aria()}
        aria-current={selected() ? "true" : undefined}
        tabIndex={band().secondHalf ? -1 : undefined}
        data-item-id={occ().item_id}
        data-date={occ().date}
        data-testid="sleep-band"
        data-proposal={band().proposal ? "true" : undefined}
        style={verticalPosition(band().plan)}
        onClick={() => props.onSelect(occ().item_id, occ().date)}
      >
        {labelText()}
      </button>
      <Show when={band().actual}>
        {(actual) => (
          <div
            class={classNames(
              "wk-sleep-logged",
              band().logged?.bedRule && "wk-sleep-logged--bed",
              band().logged?.wakeRule && "wk-sleep-logged--wake",
            )}
            data-testid="sleep-logged"
            aria-hidden="true"
            style={verticalPosition(actual())}
          >
            <Show when={band().logged}>
              {(marks) => <span class="wk-sleep-label">{loggedLabel(marks())}</span>}
            </Show>
          </div>
        )}
      </Show>
    </>
  );
}
