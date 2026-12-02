/** Props for {@link DayOnlyNote}. */
export interface DayOnlyNoteProps {
  /** Element id, for the field control's `aria-describedby`. */
  id: string;
  /** The field's label, for the button's accessible name. */
  label: string;
  /** The series has a value to go back to; otherwise the button just clears this day's value. */
  hasSeriesValue: boolean;
  /** The scope is `All days`: an edit of the series will not change this day. */
  scopeAll: boolean;
  /** Remove this day's own value (bringing the series value back, if any). */
  onUseSeries: () => void;
}

/**
 * The note under the plan cell of a repeating item's field whose value is this
 * day's own: it says so ("This day only"), warns when the scope is `All days`
 * that the edit will not reach this day, and offers the way back to the
 * series value.
 */
export function DayOnlyNote(props: DayOnlyNoteProps) {
  return (
    <span class="pa-origin" id={props.id}>
      This day only{props.scopeAll ? ". All days will not change it." : ""}
      <button
        type="button"
        class="pa-link"
        aria-label={`${props.hasSeriesValue ? "Use series value for" : "Clear this day's value of"} ${props.label}`}
        onClick={() => props.onUseSeries()}
      >
        {props.hasSeriesValue ? "Use series value" : "Clear"}
      </button>
    </span>
  );
}
