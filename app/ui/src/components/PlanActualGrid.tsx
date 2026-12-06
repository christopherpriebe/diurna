import { For, Index, Show } from "solid-js";
import { gridRows } from "../lib/actual";
import type { FieldValue, Phase, PluginData, Span, Warning } from "../lib/api";
import type { DateString } from "../lib/dates";
import type { FieldWrite } from "../state/detail";
import { type FieldRow, fieldRow, type FieldSlot, orderSlots } from "../lib/fieldSlots";
import { fieldControl } from "../lib/fieldKinds";
import { PluginFieldCell } from "./PluginFieldCell";

/** Props for {@link PlanActualGrid}. */
export interface PlanActualGridProps {
  /** The occurrence's day, which the spans count from: a time on another day names it. */
  date?: DateString;
  /** The planned span, minutes from midnight of the occurrence's date. */
  plan: Span;
  /** What happened (the live span for a running timer), or `null` if nothing is logged. */
  actual: Span | null;
  /** The actual is a running timer's: it has no end yet and no difference to show. */
  running: boolean;
  /** The plugin fields that apply to the item (the grid orders them), without the step lists. */
  fields?: readonly FieldSlot[];
  /** The stored values of those fields. */
  data?: readonly PluginData[];
  /** The series-level values of a repeating item's fields, to tell the values a day has of its own; absent for a one-off. */
  seriesData?: readonly PluginData[];
  /** The plan cells of the fields cannot be edited now; the reason is their tooltip. */
  planLocked?: string | null;
  /** The scope is `All days` (a plan edit goes to the series). */
  scopeAll?: boolean;
  /** The warnings of the plugins' rules that point at a field, worst first; shown under it. */
  fieldWarnings?: (slot: FieldSlot) => readonly Warning[];
  /** Writes a field value; see {@link PluginFieldCell}. */
  onWrite?: (row: FieldRow, phase: Phase, value: FieldValue) => Promise<FieldWrite>;
  /** Removes a field value; see {@link PluginFieldCell}. */
  onClear?: (row: FieldRow, phase: Phase, from: "scope" | "day") => Promise<FieldWrite>;
}

/** The answer when no write is wired (a grid shown without actions). */
const UNHANDLED: FieldWrite = { failed: true };

/** Whether a field has a cell in only one phase, and so the room of both columns. */
const hasOnePhase = (slot: FieldSlot): boolean => slot.def.phase !== "both";

/**
 * Whether a field's one cell takes both columns: a field with one phase whose
 * control (segments, scale, chips, a text area) wants the room. Decided with the stored value, as
 * the cell does, so the span and the control agree (a stored `6.5` on a 1 to
 * 10 scale is a text input, which does not span).
 */
const spansBoth = (row: FieldRow): boolean => {
  if (!hasOnePhase(row.slot)) return false;
  const control = fieldControl(row.slot.def.kind, true, row.hasPlan ? row.plan : row.actual);
  return control === "segmented" || control === "scale" || control === "chips" || control === "textarea";
};

/** The caption under the grid: who the fields are from and which only have one side. */
function fieldNote(slots: readonly FieldSlot[]): string {
  const names = [...new Set(slots.map((s) => s.pluginName))];
  const only = (phase: "plan" | "actual") => slots.filter((s) => s.def.phase === phase).map((s) => s.def.label);
  const parts = [`Fields from ${names.join(", ")}`];
  const plan = only("plan");
  const actual = only("actual");
  if (plan.length > 0) parts.push(`${plan.join(", ")} ${plan.length > 1 ? "are" : "is"} plan only`);
  if (actual.length > 0) parts.push(`${actual.join(", ")} ${actual.length > 1 ? "are" : "is"} actual only`);
  return parts.join(". ");
}

/**
 * The 2b plan/actual grid: the core time row (the planned range in an
 * outlined cell and the actual range in a solid ink cell that carries the
 * start's difference, `+5m`; a running timer's reads `7:35am-now`, without an
 * actual the cell is a dashed outline) followed by one row per plugin field.
 * Fields with both phases come first, then plan-only and actual-only ones; a
 * field has a cell only in the phases its manifest declares. Rows follow the
 * list of fields in place, so a plugin update does not take focus from a
 * cell being typed in.
 */
export function PlanActualGrid(props: PlanActualGridProps) {
  const rows = () => gridRows(props.plan, props.actual, props.running, props.date);
  const ordered = () => orderSlots(props.fields ?? []);
  // Both cells of a row write through the same handlers; without them a grid shown alone answers `failed`.
  const write = (row: FieldRow, phase: Phase, value: FieldValue) => props.onWrite?.(row, phase, value) ?? Promise.resolve(UNHANDLED);
  const clear = (row: FieldRow, phase: Phase, from: "scope" | "day") => props.onClear?.(row, phase, from) ?? Promise.resolve(UNHANDLED);
  return (
    <>
      <table class="pa" aria-label="Plan and actual">
        <thead>
          <tr>
            <td class="pa-corner" />
            <th scope="col">Plan</th>
            <th scope="col">Actual</th>
          </tr>
        </thead>
        <tbody>
          <For each={rows()}>
            {(row) => (
              <tr>
                <th scope="row" class="pa-label">
                  {row.label}
                </th>
                <td>
                  <span class="pa-cell pa-plan">{row.plan}</span>
                </td>
                <td>
                  <span class="pa-cell pa-wrap" classList={{ "pa-actual": row.actual !== null, "pa-none": row.actual === null }}>
                    {row.actual ?? "Not logged"}
                    {row.diff !== null && (
                      <span class="pa-diff">
                        {row.diff}
                        <span class="visually-hidden"> {row.diffNote}</span>
                      </span>
                    )}
                  </span>
                </td>
              </tr>
            )}
          </For>
          <Index each={ordered()}>
            {(slot) => {
              const row = () => fieldRow(slot(), props.data ?? [], props.seriesData ?? null);
              const span = () => spansBoth(row());
              // A field with one phase has the room of both columns for its control.
              const wide = () => hasOnePhase(slot());
              return (
                <tr data-field={`${slot().plugin}/${slot().def.key}`}>
                  <th scope="row" class="pa-label" title={slot().pluginName}>
                    {slot().def.label}
                  </th>
                  <Show when={!(span() && !row().hasPlan)}>
                    <td colspan={span() ? 2 : 1}>
                      <Show when={row().hasPlan} fallback={<span class="pa-na" aria-hidden="true" />}>
                        <PluginFieldCell
                          row={row()}
                          phase="plan"
                          wide={wide()}
                          locked={props.planLocked}
                          scopeAll={props.scopeAll}
                          warnings={props.fieldWarnings?.(slot())}
                          onWrite={write}
                          onClear={clear}
                        />
                      </Show>
                    </td>
                  </Show>
                  <Show when={!(span() && !row().hasActual)}>
                    <td colspan={span() ? 2 : 1}>
                      <Show when={row().hasActual} fallback={<span class="pa-na" aria-hidden="true" />}>
                        <PluginFieldCell
                          row={row()}
                          phase="actual"
                          wide={wide()}
                          scopeAll={props.scopeAll}
                          primary={!row().hasPlan}
                          warnings={props.fieldWarnings?.(slot())}
                          onWrite={write}
                          onClear={clear}
                        />
                      </Show>
                    </td>
                  </Show>
                </tr>
              );
            }}
          </Index>
        </tbody>
      </table>
      <Show when={(props.fields?.length ?? 0) > 0}>
        <p class="dp-hint pa-note">{fieldNote(props.fields ?? [])}</p>
      </Show>
    </>
  );
}
