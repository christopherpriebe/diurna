import { For, Show } from "solid-js";
import { classNames } from "../lib/classNames";
import type { DateString } from "../lib/dates";
import type { PlacedItem } from "../lib/layout";
import { cutClasses, lanePosition, verticalPosition } from "./boxStyle";

/** Props for {@link OverheadBoxes}. */
export interface OverheadBoxesProps {
  /** The item whose overhead (attachments before and after the plan) is drawn, in the item's lane. */
  item: PlacedItem;
  /** The item is a ghost: the hatch is drawn fainter. */
  faded?: boolean;
  /** Called with the item id and the occurrence date when a hatch is clicked (it opens the item). */
  onSelect: (itemId: string, date: DateString) => void;
}

/**
 * The hatched boxes of an item's overhead, each with its label (`Commute 20m`)
 * where the item's own boxes leave room for it. A stale attachment (its
 * extension failed, so it comes from the cache) is flagged in the data
 * attribute and the tooltip. Hidden from assistive technology: the plugins'
 * warnings carry what matters.
 */
export function OverheadBoxes(props: OverheadBoxesProps) {
  const occ = () => props.item.occurrence;
  return (
    <For each={props.item.overhead}>
      {(part) => {
        const text = () => `${part.attachment.label} ${part.attachment.span.end - part.attachment.span.start}m`;
        return (
          <>
            <div
              class={classNames("wk-ovh", part.attachment.stale && "wk-ovh--stale", props.faded && "wk-ovh--ghost", ...cutClasses(part.box))}
              data-testid="overhead"
              data-stale={part.attachment.stale ? "true" : undefined}
              title={`${text()}${part.attachment.stale ? " (last known)" : ""}`}
              aria-hidden="true"
              style={{ ...verticalPosition(part.box), ...lanePosition(props.item) }}
              onClick={() => props.onSelect(occ().item_id, occ().date)}
            />
            {/* A sibling above the conflict hatch, placed where the item's own boxes do not cover the hatch. */}
            <Show when={part.label}>
              {(label) => (
                <div
                  class="wk-ovh-label"
                  data-testid="overhead-label"
                  aria-hidden="true"
                  style={{ ...verticalPosition(label()), ...lanePosition(props.item) }}
                >
                  <span>{text()}</span>
                </div>
              )}
            </Show>
          </>
        );
      }}
    </For>
  );
}
