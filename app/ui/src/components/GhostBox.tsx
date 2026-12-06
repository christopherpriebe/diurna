import { For } from "solid-js";
import type { DateString } from "../lib/dates";
import { classNames } from "../lib/classNames";
import type { PlacedItem } from "../lib/layout";
import { MIN_BOX_PX } from "../lib/layout";
import { CARD_ID, type GhostInfo } from "../lib/proposals";
import { formatTime, formatTimeRange } from "../lib/time";
import { aheadAttributes, cutClasses, lanePosition, verticalPosition } from "./boxStyle";
import { OverheadBoxes } from "./OverheadBoxes";

/** Props for {@link GhostBox}. */
export interface GhostBoxProps {
  /** The proposal as laid out in this column (an occurrence under its context id). */
  item: PlacedItem;
  /** Who proposed it and whether it is stale. */
  info: GhostInfo;
  /** The card of this proposal is open: the ghost is ringed. */
  focused: boolean;
  /** Called with the item id (the proposal's context id) and the date when the ghost is activated. */
  onSelect: (itemId: string, date: DateString) => void;
}

/**
 * A ghost proposal in a day column: a dashed, translucent box in its lane (dashed
 * means proposal, not yet a plan) with the overhead the plugins computed for it
 * hatched fainter around it, and the red hatch where it would cut into sleep. A
 * stale proposal (its plugin failed since) is drawn fainter and says so instead of
 * its time. It is a button that opens the proposal card.
 */
export function GhostBox(props: GhostBoxProps) {
  const item = () => props.item;
  const occ = () => item().occurrence;
  const box = () => item().plan ?? item().actual;
  const oneRow = () => item().text.short || item().text.compact;
  const range = () => formatTimeRange(occ().planned.start, occ().planned.end, occ().date);
  const second = () => {
    if (props.info.note) return props.info.note;
    return oneRow() ? formatTime(occ().planned.start, occ().date) : `Proposed · ${range()}`;
  };
  const label = () =>
    `${occ().title}, ${formatTimeRange(occ().planned.start, occ().planned.end, occ().date)}, proposed by ${props.info.pluginName}${props.info.stale ? ", stale" : ""}`;
  return (
    <>
      <OverheadBoxes item={item()} onSelect={props.onSelect} faded />
      <For each={item().conflicts.boxes}>
        {(conflict) => (
          <div
            class="wk-conflict"
            data-testid="sleep-conflict"
            aria-hidden="true"
            style={{ ...verticalPosition(conflict), ...lanePosition(item()) }}
          />
        )}
      </For>
      <button
        type="button"
        class={classNames(
          "wk-ghost",
          item().conflicts.boxes.length > 0 && "wk-ghost--conflict",
          item().text.short && "wk-ghost--short",
          item().text.compact && "wk-ghost--compact",
          props.info.stale && "wk-ghost--stale",
          props.focused && "wk-ghost--focus",
          ...cutClasses(box()),
        )}
        aria-label={label()}
        {...aheadAttributes(item())}
        aria-current={props.focused ? "true" : undefined}
        aria-haspopup="dialog"
        aria-expanded={props.focused}
        aria-controls={props.focused ? CARD_ID : undefined}
        data-testid="ghost"
        data-stale={props.info.stale ? "true" : undefined}
        data-item-id={occ().item_id}
        data-date={occ().date}
        style={{
          top: `${box()?.top ?? 0}px`,
          height: `${Math.max(box()?.height ?? 0, MIN_BOX_PX)}px`,
          "--wk-pad-top": `${item().text.padTop}px`,
          ...lanePosition(item()),
        }}
        onClick={() => props.onSelect(occ().item_id, occ().date)}
      >
        <span class="wk-title">{occ().title}</span>
        <span class={classNames("wk-sub", props.info.stale && "wk-sub--danger")}>{second()}</span>
      </button>
    </>
  );
}
