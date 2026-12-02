import { Show, createSignal, createUniqueId } from "solid-js";
import type { PluginData, Warning } from "../lib/api";
import { clearBlocker, fieldRow, type FieldSlot, isDayOnlyPlan, phaseValue } from "../lib/fieldSlots";
import { formatValue } from "../lib/fieldInput";
import { isLegacy, rowsIn, rowsSpecOf } from "../lib/fieldKinds";
import type { Detail, FieldWrite } from "../state/detail";
import { DayOnlyNote } from "./DayOnlyNote";
import { LegacyValue } from "./LegacyValue";
import { RowEditor } from "./RowEditor";

/** Props for {@link RowsSection}. */
export interface RowsSectionProps {
  /** The actions that write and clear a field. */
  detail: Pick<Detail, "setPluginField" | "clearPluginField">;
  /** A `rows` field of any plugin. */
  slot: FieldSlot;
  /** The stored values of the occurrence's plugin fields (a day's over the series'). */
  data: readonly PluginData[];
  /** The series-level values of a repeating item, to tell a table this day has of its own (D23); absent for a one-off. */
  seriesData?: readonly PluginData[];
  /** The scope is `All days` (a plan edit goes to the series). */
  scopeAll?: boolean;
  /** Editing is off, with this as the reason. */
  locked?: string | null;
  /** The warnings that point at this field (with `field.row` for a row). */
  warnings?: readonly Warning[];
}

/**
 * A `rows` field as a section of the detail panel: the field's label and
 * plugin, its help text and the row editor over the stored table, written in
 * the field's phase (the plan for a field of both phases). A stored value of
 * another kind than rows (the text an older version kept) is shown read-only
 * with a Clear button, see {@link LegacyValue}; the editor comes back after
 * Clear.
 *
 * On a repeating item the plan table follows D23 like the grid's cells: a
 * table that is this day's own says so ({@link DayOnlyNote}); emptying or
 * clearing removes the value where it is stored (see `clearBlocker`, which
 * says why when that would clear nothing); and emptying the table from "This
 * day" while the series has a table writes an empty table for the day instead,
 * since clearing would only bring the series' table back.
 */
export function RowsSection(props: RowsSectionProps) {
  const headingId = createUniqueId();
  const def = () => props.slot.def;
  const phase = () => (def().phase === "actual" ? "actual" : "plan");
  const row = () => fieldRow(props.slot, props.data, props.seriesData ?? null);
  const value = () => phaseValue(row(), phase());
  const legacy = () => isLegacy(def().kind, value());
  const dayOnly = () => isDayOnlyPlan(row(), phase());
  const [hint, setHint] = createSignal<string | null>(null);
  const clear = (from: "scope" | "day" = "scope") => props.detail.clearPluginField(props.slot.plugin, def().key, phase(), from);
  /** Why clearing here would clear nothing, or `null`. */
  const blocker = () => clearBlocker(row(), phase(), Boolean(props.scopeAll));
  /** The table was emptied in the editor: clear it where it is stored, or write an empty table for the day. */
  const emptied = async (): Promise<FieldWrite> => {
    if (phase() === "plan" && row().planOrigin !== null && !props.scopeAll && row().seriesPlan !== null) {
      return props.detail.setPluginField(props.slot.plugin, def().key, phase(), { rows: [] });
    }
    const why = blocker();
    return why ? { invalid: why } : clear();
  };
  /** Clear an old-format value: this day's own one from either scope, else where the scope reaches. */
  const clearLegacy = async (): Promise<void> => {
    setHint(null);
    if (dayOnly() && props.scopeAll) {
      await clear("day");
      return;
    }
    const why = blocker();
    if (why) setHint(why);
    else await clear();
  };
  return (
    <section class="dp-section oh" aria-labelledby={headingId}>
      <div class="oh-head">
        <h3 class="dp-label" id={headingId}>
          {def().label}
        </h3>
        <span class="oh-owner">{props.slot.plugin}</span>
      </div>
      <Show when={def().help}>{(help) => <p class="dp-hint">{help()}</p>}</Show>
      <Show when={props.locked}>{(reason) => <p class="dp-hint">{reason()}</p>}</Show>
      <Show
        when={!legacy()}
        fallback={
          <LegacyValue
            label={def().label}
            text={formatValue(def().kind, value() ?? { rows: [] })}
            locked={props.locked}
            onClear={() => void clearLegacy()}
          />
        }
      >
        <Show when={rowsSpecOf(def().kind)}>
          {(spec) => (
            <RowEditor
              label={def().label}
              spec={spec()}
              rows={rowsIn(value())}
              disabled={Boolean(props.locked)}
              warnings={props.warnings}
              onChange={(next) => props.detail.setPluginField(props.slot.plugin, def().key, phase(), { rows: next })}
              onClear={emptied}
            />
          )}
        </Show>
      </Show>
      <Show when={dayOnly()}>
        <DayOnlyNote
          id={`${headingId}-origin`}
          label={def().label}
          hasSeriesValue={row().seriesPlan !== null}
          scopeAll={Boolean(props.scopeAll)}
          onUseSeries={() => void clear("day")}
        />
      </Show>
      <Show when={hint()}>
        {(text) => (
          <span class="pa-origin" role="status">
            {text()}
          </span>
        )}
      </Show>
    </section>
  );
}
