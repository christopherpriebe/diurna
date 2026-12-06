import { Show } from "solid-js";
import { type RunningPill as Pill, pillLabel } from "../lib/running";
import { formatDuration } from "../lib/timeInput";
import { Button } from "./Button";

/** Props for {@link RunningPill}. */
export interface RunningPillProps {
  /** What the pill says; it is redrawn when this changes (each minute). */
  pill: Pill;
  /** Called when the pill itself is clicked (not Stop). */
  onOpen: () => void;
  /** Called by the Stop button. */
  onStop: () => void;
}

/**
 * The toolbar's running-timer pill: a live dot, the item's title and the
 * elapsed time, which opens the running occurrence, and a Stop button beside
 * it. Past the planned end the pill turns to the danger tone and the time
 * reads `+12m over` (the plan is the outline, the overrun the fill spilling
 * past it). The pill is named in words for a screen reader ("Running: Essay
 * draft, 18 minutes"); the figures are not a live region, which would speak
 * every minute. In a narrow toolbar the title and the word "over" are hidden
 * (see `app.css`) and the name keeps them.
 */
export function RunningPill(props: RunningPillProps) {
  return (
    <div class="running-pill" data-over={props.pill.over === null ? undefined : "true"}>
      <button type="button" class="running-pill-main" aria-label={pillLabel(props.pill)} onClick={() => props.onOpen()}>
        <span class="running-dot" aria-hidden="true" />
        <span class="running-title" aria-hidden="true">
          {props.pill.title}
        </span>
        <span class="running-time" aria-hidden="true">
          {formatDuration(props.pill.elapsed)}
        </span>
        <Show when={props.pill.over}>
          {(over) => (
            <span class="running-over" aria-hidden="true">
              +{formatDuration(over())}
              <span class="running-over-word"> over</span>
            </span>
          )}
        </Show>
      </button>
      <Button size="sm" class="running-pill-stop" aria-label="Stop timer" onClick={() => props.onStop()}>
        Stop
      </Button>
    </div>
  );
}
