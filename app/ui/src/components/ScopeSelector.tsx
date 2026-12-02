import type { Scope } from "../lib/api";
import { Segmented, type SegmentedOption } from "./Segmented";

/** The scopes and their labels (prototype `renderPanel`). */
const SCOPE_OPTIONS: readonly SegmentedOption<Scope>[] = [
  { value: "this", label: "This day" },
  { value: "future", label: "This and later" },
  { value: "all", label: "All days" },
];

/** Props for {@link ScopeSelector}. */
export interface ScopeSelectorProps {
  /** The chosen scope. */
  value: Scope;
  /** Called when another scope is picked. */
  onChange: (scope: Scope) => void;
}

/**
 * "Changes apply to: This day / This and later / All days", the choice of how
 * far an edit of a repeating item reaches. Shown for recurring items only.
 */
export function ScopeSelector(props: ScopeSelectorProps) {
  return (
    <div class="dp-scope">
      <span class="dp-label" aria-hidden="true">
        Changes apply to
      </span>
      <Segmented
        class="dp-scope-seg"
        aria-label="Changes apply to"
        options={SCOPE_OPTIONS}
        value={props.value}
        onChange={props.onChange}
      />
    </div>
  );
}
