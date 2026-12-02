import { For, Show } from "solid-js";
import type { Warning } from "../lib/api";

/** Props for {@link FieldWarnings}. */
export interface FieldWarningsProps {
  /** The warnings that point at one field or row, worst first. */
  warnings: readonly Pick<Warning, "plugin" | "severity" | "message" | "stale">[];
  /** Accessible name of the list, such as `Warnings about Distance`. */
  label: string;
  /** Element id, so the control can be described by it. */
  id?: string;
}

/**
 * The warnings of a plugin's rules about one field (or one row of a table),
 * shown under it in the plugin's own words, toned by severity like the item's
 * warning list; a stale one is quieter and says so on hover.
 */
export function FieldWarnings(props: FieldWarningsProps) {
  return (
    <Show when={props.warnings.length > 0}>
      <ul class="dp-warnings dp-warnings--field" id={props.id} aria-label={props.label}>
        <For each={props.warnings}>
          {(warning) => (
            <li
              class={`dp-warning dp-warning--${warning.severity}`}
              data-stale={warning.stale ? "true" : undefined}
              title={warning.stale ? `${warning.plugin}: last known, the plugin could not check again` : warning.plugin}
            >
              {warning.message}
            </li>
          )}
        </For>
      </ul>
    </Show>
  );
}
