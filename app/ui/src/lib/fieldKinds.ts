/**
 * What a field kind is: the accessors for each kind of contract 0.2 (number
 * and duration specs, choices, rows, steps, flags), the control a field gets in
 * a cell and the unit it is written in. Pure; no text is read or written here
 * (see `fieldInput`).
 */
import type { DurationSpec, FieldDef, FieldKind, FieldValue, NumberSpec, RowValue, RowsSpec, Segment } from "./api";

/** Whether a field is a list of steps (overhead): edited in its own section, not in the grid. */
export const isSegments = (def: FieldDef): boolean => def.kind === "segments";

/** Whether a field is a table of rows: edited in the row editor, in its own section, not in the grid. */
export const isRows = (def: FieldDef): boolean => rowsSpecOf(def.kind) !== null;

/** The name of a kind: the string itself (`flag`, `day`, ...), or the one key of its object form (`text`, `number`, ...). */
export function kindName(kind: FieldKind): string {
  return typeof kind === "string" ? kind : (Object.keys(kind)[0] ?? "");
}

/** The name of the kind a value has: its one key (`number`, `rows`, ...). */
const valueName = (value: FieldValue): string => Object.keys(value)[0] ?? "";

/**
 * Whether `value` is of the variant a field of `kind` stores (a number for
 * `number`, rows for `rows`, ...), ignoring bounds and options: the mirror of
 * `FieldKind::holds`. A stored value that fails this was written under an
 * older declaration; the UI shows it read-only as "Old format" (see
 * `LegacyValue`).
 */
export function kindHolds(kind: FieldKind, value: FieldValue): boolean {
  return kindName(kind) === valueName(value);
}

/** Whether a stored value is of another kind than its field declares (an older declaration wrote it): shown read-only as "Old format". */
export const isLegacy = (kind: FieldKind, value: FieldValue | null): boolean => value !== null && !kindHolds(kind, value);

/** The unit, bounds and step of a number field (`step` is `null` when the manifest declares none), or `null` for another kind. */
export function numberSpecOf(kind: FieldKind): (Required<Pick<NumberSpec, "unit" | "min" | "max">> & { step: number | null }) | null {
  if (typeof kind !== "object" || !("number" in kind)) return null;
  return { ...kind.number, step: kind.number.step ?? null };
}

/** The unit, bounds (seconds) and precision of a duration field; `null` for another kind. */
export function durationSpecOf(kind: FieldKind): Required<DurationSpec> | null {
  if (typeof kind !== "object" || !("duration" in kind)) return null;
  return { ...kind.duration, precision: kind.duration.precision ?? "seconds" };
}

/** Whether a text field offers several lines. */
export function isMultiline(kind: FieldKind): boolean {
  return typeof kind === "object" && "text" in kind && kind.text.multiline;
}

/** The columns and limits of a `rows` field, or `null` for another kind. */
export function rowsSpecOf(kind: FieldKind): RowsSpec | null {
  return typeof kind === "object" && "rows" in kind ? kind.rows : null;
}

/** The options of a choice field; none for another kind. */
export function choicesOf(kind: FieldKind): readonly string[] {
  return typeof kind === "object" && "choice" in kind ? kind.choice : [];
}

/** The options of a `choices` field (several can be chosen); none for another kind. */
export function multiChoicesOf(kind: FieldKind): readonly string[] {
  return typeof kind === "object" && "choices" in kind ? kind.choices : [];
}

/** The option a choice field holds; `""` if it holds none (never set, or another kind of value). */
export function choiceOf(value: FieldValue | null): string {
  return value && "choice" in value ? value.choice : "";
}

/** The options a `choices` value holds; none if it was never set or is another kind of value. */
export function choicesChosen(value: FieldValue | null): readonly string[] {
  return value && "choices" in value ? value.choices : [];
}

/**
 * `chosen` with `option` switched: added if it was not chosen, removed if it
 * was, in the order `options` declare (the stored JSON is compared as a whole,
 * so two selections of the same options must look the same).
 */
export function toggleChoice(options: readonly string[], chosen: readonly string[], option: string): string[] {
  const next = new Set(chosen);
  if (!next.delete(option)) next.add(option);
  return options.filter((o) => next.has(o));
}

/** The steps a `segments` value holds; none if it was never set or is another kind of value. */
export function stepsIn(value: FieldValue | null | undefined): Segment[] {
  return value && "segments" in value ? value.segments : [];
}

/** The rows a `rows` value holds; none if it was never set or is another kind of value. */
export function rowsIn(value: FieldValue | null | undefined): RowValue[] {
  return value && "rows" in value ? value.rows : [];
}

/** Whether a flag field holds `true`; `false` if it is off, never set or another kind of value. */
export function flagOf(value: FieldValue | null): boolean {
  return value !== null && "flag" in value && value.flag;
}

/**
 * The control a field gets in a cell: a checkbox (`flag`), a row of options
 * (`segmented`), a row of numbered steps (`scale`), a drop-down (`select`),
 * toggle chips (`chips`, for `choices`), several lines of text (`textarea`) or
 * typed text (`input`).
 */
export type FieldControl = "flag" | "segmented" | "scale" | "select" | "chips" | "textarea" | "ref" | "input";

/**
 * Most options (and characters of all their labels) a choice shows as
 * segments, from the cell widths at the detail panel's 380px: a field with one
 * phase has about 270px (4 segments of ~6 characters at 12px mono, with their
 * padding), one of two phases about 125px (2 short segments).
 */
const SEGMENT_LIMITS = { wide: { options: 4, chars: 24 }, narrow: { options: 2, chars: 8 } } as const;
/** Longest label of a segment. */
const SEGMENT_LABEL_CHARS = 12;
/** Most steps of a scale: a wide cell, then a half-width one. */
const SCALE_STEPS = { wide: 10, narrow: 5 } as const;

/**
 * The whole numbers of a bounded, small-range number field (`1..10` for
 * effort), which the detail panel shows as a scale; empty for any other kind,
 * for fractional or reversed bounds and for a range of more than ten steps.
 * A field that declares `step: 1` is a scale whatever its unit; one that
 * declares another step is not, and neither is one with no step: fields say
 * what they are.
 */
export function scaleOf(kind: FieldKind): number[] {
  const spec = numberSpecOf(kind);
  if (!spec || spec.min === null || spec.max === null) return [];
  const { min, max, step } = spec;
  if (step !== 1) return [];
  if (!Number.isInteger(min) || !Number.isInteger(max) || max <= min) return [];
  if (max - min + 1 > SCALE_STEPS.wide) return [];
  return Array.from({ length: max - min + 1 }, (_, i) => min + i);
}

/**
 * Which control a field gets: a flag a checkbox, `choices` chips, multi-line
 * text a text area, a small choice (few, short options) a segmented control, a
 * bounded whole-number range of at most ten steps a scale, a longer choice a
 * select and everything else a text input.
 * `wide` is a cell that has the room of both columns (a field with one phase);
 * a half-width cell takes fewer options and steps. A scale is only for a
 * stored `value` that is one of its steps: `6.5` against 1 to 10 stays a text
 * input, so it shows and can be edited.
 */
export function fieldControl(kind: FieldKind, wide: boolean, value: FieldValue | null = null): FieldControl {
  if (kind === "flag") return "flag";
  if (typeof kind === "object" && "ref" in kind) return "ref";
  if (multiChoicesOf(kind).length > 0) return "chips";
  if (isMultiline(kind)) return "textarea";
  const choices = choicesOf(kind);
  if (choices.length > 0) {
    const limit = wide ? SEGMENT_LIMITS.wide : SEGMENT_LIMITS.narrow;
    const chars = choices.reduce((sum, c) => sum + c.length, 0);
    const short = choices.every((c) => c.length <= SEGMENT_LABEL_CHARS);
    return choices.length >= 2 && choices.length <= limit.options && chars <= limit.chars && short ? "segmented" : "select";
  }
  const steps = scaleOf(kind);
  const onScale = value === null || ("number" in value && steps.includes(value.number));
  if (steps.length >= 2 && steps.length <= (wide ? SCALE_STEPS.wide : SCALE_STEPS.narrow) && onScale) return "scale";
  return "input";
}

/** The kind of text control a typed field of `kind` gets: a text area for multi-line text, a date picker for a day, else a one-line input. */
export function textInputType(kind: FieldKind): "textarea" | "date" | "text" {
  if (isMultiline(kind)) return "textarea";
  return kindName(kind) === "day" ? "date" : "text";
}

/** The `inputMode` hint for typing into a field of `kind`: a number gets the decimal keypad. */
export const inputModeOf = (kind: FieldKind): "decimal" | undefined => (numberSpecOf(kind) ? "decimal" : undefined);

/** The unit of a number or duration field, or `null`. */
export function unitOf(kind: FieldKind): string | null {
  return numberSpecOf(kind)?.unit ?? durationSpecOf(kind)?.unit ?? null;
}
