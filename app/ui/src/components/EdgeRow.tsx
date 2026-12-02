import { For, Show } from "solid-js";
import type { DateString } from "../lib/dates";
import type { ColumnLayout, WindowEdge } from "../lib/layout";
import { dayHeaderId } from "./DayHeaders";
import { EdgeMarker } from "./EdgeMarker";

/** Props for {@link EdgeRow}. */
export interface EdgeRowProps {
  /** `earlier` renders above the scroll area, `later` below it. */
  edge: WindowEdge;
  /** The laid-out columns; one slot each, lined up with the grid's columns. */
  columns: readonly ColumnLayout[];
  /** Called with the item id and the occurrence date of the first hidden item of a column. */
  onSelect: (itemId: string, date: DateString) => void;
}

/**
 * A strip above or below the scrolling grid with one slot per day column,
 * holding that column's {@link EdgeMarker} when it has items outside the
 * visible hours. It is outside the scroll area so the marker never covers a
 * box, and it exists only while some column needs it.
 */
export function EdgeRow(props: EdgeRowProps) {
  const items = (column: ColumnLayout) => (props.edge === "earlier" ? column.earlier : column.later);
  return (
    <Show when={props.columns.some((c) => items(c).length > 0)}>
      <div class={`wk-edge-row wk-edge-row--${props.edge}`}>
        <div class="wk-gutter-head" />
        <For each={props.columns}>
          {(column) => (
            <div class="wk-edge-slot">
              <Show when={items(column).length > 0}>
                <EdgeMarker
                  edge={props.edge}
                  items={items(column)}
                  dayHeaderId={dayHeaderId(column.date)}
                  onSelect={props.onSelect}
                />
              </Show>
            </div>
          )}
        </For>
      </div>
    </Show>
  );
}
