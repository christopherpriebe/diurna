import type { DateString } from "../lib/dates";
import { edgeLabel, edgeText } from "../lib/edgeLabel";
import type { HiddenItem, WindowEdge } from "../lib/layout";

/** Props for {@link EdgeMarker}. */
export interface EdgeMarkerProps {
  /** Which edge of the window the items lie beyond. */
  edge: WindowEdge;
  /**
   * DOM id of the header of the day the items belong to (see `dayHeaderId`);
   * it is read as the marker's description. Ignored by assistive technology if
   * no such element is shown.
   */
  dayHeaderId: string;
  /** The hidden items in time order; the first one is selected on activation. */
  items: readonly HiddenItem[];
  /** Called with the item id and the occurrence date of the first hidden item. */
  onSelect: (itemId: string, date: DateString) => void;
}

/**
 * A small button for occurrences of one day that are outside the visible hours
 * and so have no box (D17). It sits in an {@link EdgeRow} above or below the
 * scroll area, so it never covers a box. It reads `↑ N earlier` / `↓ N later`,
 * lists the items in its accessible name, names its day by the day header and
 * selects the first item.
 */
export function EdgeMarker(props: EdgeMarkerProps) {
  const first = () => props.items[0];
  return (
    <button
      type="button"
      class="wk-edge"
      aria-label={edgeLabel(props.edge, props.items)}
      aria-describedby={props.dayHeaderId}
      data-date={first()?.occurrence.date}
      data-testid={`edge-${props.edge}`}
      onClick={() => {
        const item = first();
        if (item) props.onSelect(item.occurrence.item_id, item.occurrence.date);
      }}
    >
      {edgeText(props.edge, props.items.length)}
    </button>
  );
}
