import { Show } from "solid-js";
import type { DayWarning } from "../lib/api";

/** Props for {@link WarningDot}. */
export interface WarningDotProps {
  /** The plugins' warnings about the day, worst first; nothing is drawn when there are none. */
  warnings: readonly DayWarning[];
  /** The view's own dot class (`wk-warn`, `mo-warn`): it also names the `--conflict`/`--warn` tone modifiers and sizes and places the dot. */
  base: string;
}

/**
 * The small dot that marks a day a plugin warns about, toned by the worst
 * severity (`<base>--<severity>`) and dimmed when every warning is a last
 * known one (`data-stale`). Its `title` lists the messages; it is hidden from
 * assistive technology, which gets {@link WarningText} instead.
 */
export function WarningDot(props: WarningDotProps) {
  return (
    <Show when={props.warnings[0]}>
      {(worst) => (
        <span
          class={`${props.base} ${props.base}--${worst().severity}`}
          data-stale={props.warnings.every((w) => w.stale) ? "true" : undefined}
          title={props.warnings.map((w) => w.message).join("\n")}
          aria-hidden="true"
        />
      )}
    </Show>
  );
}

/** Props for {@link WarningText}. */
export interface WarningTextProps {
  /** The plugins' warnings about the day, worst first; nothing is drawn when there are none. */
  warnings: readonly DayWarning[];
  /** The element id, for the `aria-describedby` of the day's button. */
  id: string;
}

/**
 * The warnings as a visually hidden sentence per plugin, e.g. `sleep: Over
 * eight hours (warn, last known).`, for the day's button to be described by
 * (see {@link WarningDot}, which is the visible half).
 */
export function WarningText(props: WarningTextProps) {
  return (
    <Show when={props.warnings[0]}>
      <span class="visually-hidden" id={props.id}>
        {props.warnings.map((w) => `${w.plugin}: ${w.message} (${w.severity}${w.stale ? ", last known" : ""}).`).join(" ")}
      </span>
    </Show>
  );
}
