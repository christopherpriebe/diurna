import { Show } from "solid-js";
import { Badge } from "./Badge";
import { Button } from "./Button";

/** Props for {@link LegacyValue}. */
export interface LegacyValueProps {
  /** The field's label, for the accessible names. */
  label: string;
  /** The stored value as text (see `formatValue`). */
  text: string;
  /** Clear the stored value so a new one can be entered. */
  onClear: () => void;
  /** Clearing is not possible now; the reason shows as the button's tooltip. */
  locked?: string | null;
  /** Id of the element that describes it (an error under it). */
  describedBy?: string;
}

/**
 * A stored value whose kind no longer matches the declaration (a text where
 * the plugin now declares rows, say): shown as it is, read-only, under an "Old
 * format" tag, with a Clear button. The plugin still reads the old form, so
 * nothing is lost by leaving it; editing starts after Clear.
 */
export function LegacyValue(props: LegacyValueProps) {
  return (
    <div class="legacy" role="group" aria-label={`${props.label}, old format`} aria-describedby={props.describedBy}>
      <div class="legacy-head">
        <Badge>Old format</Badge>
        <Button
          variant="ghost"
          size="sm"
          aria-label={`Clear ${props.label}`}
          disabled={Boolean(props.locked)}
          title={props.locked ?? undefined}
          onClick={props.onClear}
        >
          Clear
        </Button>
      </div>
      <Show when={props.text !== ""} fallback={<p class="legacy-text legacy-empty">Empty</p>}>
        <p class="legacy-text">{props.text}</p>
      </Show>
    </div>
  );
}
