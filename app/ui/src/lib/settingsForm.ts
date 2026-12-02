/**
 * How a plugin's settings are laid out as a form (pure): the hint under a
 * control, and which controls take a full row. The values are checked by
 * `parseFieldInput`, and again by the backend.
 */
import type { FieldDef } from "./api";
import { formatNumber } from "./fieldInput";
import { isMultiline, multiChoicesOf, numberSpecOf, rowsSpecOf } from "./fieldKinds";

/** The allowed range of a number setting as `1–10 km`, `at least 0 km` or `at most 50`; `null` for an unbounded or another kind. */
export function settingHint(def: FieldDef): string | null {
  const spec = numberSpecOf(def.kind);
  if (!spec || (spec.min === null && spec.max === null)) return null;
  const unit = spec.unit ? ` ${spec.unit}` : "";
  if (spec.min !== null && spec.max !== null) return `${formatNumber(spec.min)}–${formatNumber(spec.max)}${unit}`;
  return spec.min !== null ? `at least ${formatNumber(spec.min)}${unit}` : `at most ${formatNumber(spec.max ?? 0)}${unit}`;
}

/** Whether a setting takes a whole row of the form: step lists, tables, chips and multi-line text. */
export const isWideSetting = (def: FieldDef): boolean =>
  def.kind === "segments" || rowsSpecOf(def.kind) !== null || multiChoicesOf(def.kind).length > 0 || isMultiline(def.kind);
