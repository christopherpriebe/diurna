/**
 * Step lists: the ordered, labelled lengths of time (`Pack bag, 10 min`) that
 * make up one side of the overhead chain, or any plugin's `segments` field.
 * Pure helpers to read them out of plugin data, edit them without mutating
 * the original, and check them before they are sent.
 *
 * The limits below mirror the Rust side (`diurna_sdk::FieldDef::check` for a
 * segments field); the UI keeps its own copy only to spare a round trip and to
 * show the message beside the control. The backend validates every write
 * again, so a drift between the two shows up as an `invalid` answer, never as
 * bad data.
 */
import type { FieldValue, Phase, PluginData, Segment } from "./api";

/** The most steps a list may have (the SDK's `MAX_SEGMENTS`). */
export const MAX_STEPS = 64;
/** The longest a step may take, in minutes (the SDK's `MAX_SEGMENT_MINUTES`). */
export const MAX_STEP_MINUTES = 24 * 60;
/** The longest a text or step label may be, in bytes (the SDK's `MAX_FIELD_STRING_BYTES`). */
export const MAX_TEXT_BYTES = 4096;

/** The length of `text` in UTF-8 bytes. */
export const byteLength = (text: string): number => new TextEncoder().encode(text).length;

/** Why a step list cannot be stored (the SDK's `FieldDef::check` for segments), or `null` if it can. */
export function stepsProblem(steps: readonly Segment[]): string | null {
  if (steps.length > MAX_STEPS) return `A list takes at most ${MAX_STEPS} steps.`;
  if (steps.some((s) => s.minutes > MAX_STEP_MINUTES)) return `A step takes at most ${MAX_STEP_MINUTES} minutes.`;
  if (steps.some((s) => byteLength(s.label) > MAX_TEXT_BYTES)) return `A step name takes at most ${MAX_TEXT_BYTES} bytes.`;
  return null;
}

/** The steps stored in a field of `phase` (the plan's `before` or `after`, by default); none if the field was never set. */
export function segmentsOf(data: readonly PluginData[], plugin: string, key: string, phase: Phase = "plan"): Segment[] {
  const value = data.find((d) => d.plugin === plugin)?.[phase].find((f) => f.key === key)?.value;
  return value && "segments" in value ? value.segments : [];
}

/** A step list as a field value. */
export const segmentsValue = (segments: Segment[]): FieldValue => ({ segments });

/** Minutes a step list takes. */
export const totalMinutes = (segments: readonly Segment[]): number =>
  segments.reduce((sum, s) => sum + s.minutes, 0);

/** The step a new row starts as. */
export const NEW_STEP: Segment = { label: "Step", minutes: 10 };

/** `segments` with a new step at the end. */
export const addStep = (segments: readonly Segment[]): Segment[] => [...segments, { ...NEW_STEP }];

/** `segments` without step `i`. */
export const removeStep = (segments: readonly Segment[], i: number): Segment[] =>
  segments.filter((_, at) => at !== i);

/** `segments` with step `i` swapped with the one before it (the first stays). */
export function moveStepUp(segments: readonly Segment[], i: number): Segment[] {
  const out = [...segments];
  const a = out[i - 1];
  const b = out[i];
  if (i < 1 || !a || !b) return out;
  out[i - 1] = b;
  out[i] = a;
  return out;
}

/** `segments` with step `i` replaced by its changed fields. */
export const changeStep = (segments: readonly Segment[], i: number, change: Partial<Segment>): Segment[] =>
  segments.map((s, at) => (at === i ? { ...s, ...change } : s));

/** Whole minutes from typed text, or `null` unless it is a non-negative whole number. */
export function parseMinutes(text: string): number | null {
  const t = text.trim();
  return /^\d{1,4}$/.test(t) ? Number(t) : null;
}

