import { Index, Show } from "solid-js";
import type { ColumnDef } from "../lib/api";
import { unitOf } from "../lib/fieldKinds";

/** Props for {@link RowsHead}. */
export interface RowsHeadProps {
  /** The columns the field declares, in order. */
  columns: readonly ColumnDef[];
}

/**
 * The `<thead>` of the row editor's table: a header per column (with its help
 * text as the tooltip, the unit of a number or duration beside the label, and
 * a required column marked for the eye and spelled out for a screen reader)
 * and a last, visually hidden one for the row actions.
 */
export function RowsHead(props: RowsHeadProps) {
  return (
    <thead role="rowgroup">
      <tr role="row">
        <Index each={props.columns}>
          {(column) => (
            <th scope="col" role="columnheader" title={column().help ?? undefined}>
              {column().label}
              <Show when={unitOf(column().kind)}>{(unit) => <span class="re-unit"> {unit()}</span>}</Show>
              <Show when={column().required}>
                <span aria-hidden="true">*</span>
                <span class="visually-hidden"> (required)</span>
              </Show>
            </th>
          )}
        </Index>
        <th scope="col" role="columnheader">
          <span class="visually-hidden">Row actions</span>
        </th>
      </tr>
    </thead>
  );
}
