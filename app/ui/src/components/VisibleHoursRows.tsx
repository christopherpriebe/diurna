import { For, createUniqueId } from "solid-js";
import { LAST_HOUR, MIN_SPAN_HOURS, hourLabel } from "../lib/gridView";
import type { Settings } from "../state/settings";

/** Props for {@link VisibleHoursRows}. */
export interface VisibleHoursRowsProps {
  /** The grid's visible hours. */
  grid: Settings["grid"];
}

/** The numbers from `first` to `last`, both included. */
function range(first: number, last: number): number[] {
  return Array.from({ length: Math.max(0, last - first + 1) }, (_, i) => first + i);
}

/**
 * The settings rows "Day starts at" and "Day ends at": the hours the day and
 * week grids draw (D94). Each is a select of whole hours; the end offers only
 * hours at least four after the start, up to 1am the next day, and a later
 * start pushes the end out when it would leave less. The change applies at
 * once and is kept on this machine. Items outside the hours stay reachable
 * through the "N earlier" and "N later" markers of the grid.
 */
export function VisibleHoursRows(props: VisibleHoursRowsProps) {
  const startId = createUniqueId();
  const endId = createUniqueId();
  const hintId = createUniqueId();
  const hours = () => props.grid.hours();
  return (
    <>
      <li class="st-pref">
        <div class="st-pref-text">
          <label class="st-label" for={startId}>
            Day starts at
          </label>
          <span class="st-hint" id={hintId}>
            The first hour the day and week grids draw. Items outside the hours are offered above and below the grid.
          </span>
        </div>
        <span class="st-input st-input-fixed">
          <select
            id={startId}
            class="select"
            aria-describedby={hintId}
            onChange={(e) => props.grid.setStart(Number(e.currentTarget.value))}
          >
            <For each={range(0, LAST_HOUR - MIN_SPAN_HOURS)}>
              {(hour) => (
                <option value={String(hour)} selected={hour === hours().start}>
                  {hourLabel(hour)}
                </option>
              )}
            </For>
          </select>
        </span>
      </li>
      <li class="st-pref">
        <div class="st-pref-text">
          <label class="st-label" for={endId}>
            Day ends at
          </label>
        </div>
        <span class="st-input st-input-fixed">
          <select id={endId} class="select" onChange={(e) => props.grid.setEnd(Number(e.currentTarget.value))}>
            <For each={range(hours().start + MIN_SPAN_HOURS, LAST_HOUR)}>
              {(hour) => (
                <option value={String(hour)} selected={hour === hours().end}>
                  {hourLabel(hour)}
                </option>
              )}
            </For>
          </select>
        </span>
      </li>
    </>
  );
}
