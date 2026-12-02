/**
 * Plugin field values as text: written out for a cell, read back from what was
 * typed and checked before it is sent.
 *
 * The checks here ({@link valueProblem}, {@link parseFieldInput}) are a
 * deliberate mirror of the Rust rules in `diurna_sdk::FieldDef::check`
 * (number bounds and step, duration bounds, times of day, choice options,
 * text length; the segment limits are mirrored in `steps`, the `rows` rules in
 * `rows`). The backend validates every write again, so they only spare the
 * round trip and put the message next to the field; when the Rust rules
 * change, change this file and its tests with them.
 *
 * Every kind of contract 0.2 is read and written here: `5:40 /km` and `45m`
 * (durations by their precision and unit), `24:00` (times of day), chips for
 * `choices` (kept in declared order), multi-line text and numbers on a step.
 */
import { MAX_TEXT_BYTES, byteLength, stepsProblem } from "./steps";
import { formatClock24, parseClock } from "./time";
import { formatDuration } from "./timeInput";
import type { DurationSpec, FieldDef, FieldKind, FieldValue } from "./api";
import { durationSpecOf, kindHolds, kindName, numberSpecOf, unitOf } from "./fieldKinds";

/** A number as written in a cell: at most two decimals, no trailing zeros. */
export function formatNumber(n: number): string {
  return String(Math.round(n * 100) / 100);
}

/** Seconds as `1h 5m`, `5m 40s` or `45s`; `0s` for none. */
export function formatSeconds(seconds: number): string {
  const total = Math.max(0, Math.round(seconds));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const parts = [h ? `${h}h` : "", m ? `${m}m` : "", s ? `${s}s` : ""].filter(Boolean);
  return parts.length === 0 ? "0s" : parts.join(" ");
}

/**
 * A duration as a cell shows it: under an hour as `m:ss` (`5:40`, as the design
 * writes a pace), longer ones as `1h 5m`. The text parses back to the same
 * seconds (see {@link parseDuration}).
 */
export function formatMinSec(seconds: number): string {
  const total = Math.max(0, Math.round(seconds));
  if (total >= 3600) return formatSeconds(total);
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, "0")}`;
}

/** A duration for a whole-minute field as `45m`, `2h` or `1h 20m` (`formatSeconds` if it is not a whole number of minutes). */
function formatMinutePrecision(seconds: number): string {
  return seconds % 60 === 0 ? formatDuration(seconds / 60) : formatSeconds(seconds);
}

/** A duration as the field edits it: `5:40` for seconds precision, `45m` for minutes; the unit is not part of it. */
function durationInput(seconds: number, kind: FieldKind | null): string {
  const precision = (kind && durationSpecOf(kind)?.precision) || "seconds";
  return precision === "minutes" ? formatMinutePrecision(seconds) : formatMinSec(seconds);
}

/** A duration with its unit after it, the way a cell reads: `5:40 /km`, `45m`, `1h 20m`. */
export function formatDurationText(seconds: number, kind: FieldKind): string {
  const unit = durationSpecOf(kind)?.unit;
  return `${durationInput(seconds, kind)}${unit ? ` ${unit}` : ""}`;
}

/** What an editing control for a stored value starts with: the number alone (the unit is drawn beside it), a duration as {@link formatMinSec} writes it (`5:40`, `1h 5m`) or by its precision (`45m`), a time as `HH:MM`. `kind` is the field's declared kind, which decides a duration's precision. */
export function inputText(value: FieldValue | null, kind: FieldKind | null = null): string {
  if (!value) return "";
  if ("number" in value) return formatNumber(value.number);
  if ("duration" in value) return durationInput(value.duration, kind);
  if ("text" in value) return value.text;
  if ("choice" in value) return value.choice;
  if ("day" in value) return value.day;
  if ("time" in value) return formatClock24(value.time);
  if ("ref" in value) return value.ref;
  return "";
}

/**
 * A value as read-only text, whatever the declared kind (a value of an older
 * declaration is shown this way): a number or duration with its unit, a time
 * as `HH:MM`, a flag as Yes or No, steps as `Shower 10m, Walk 5m`, `None` for
 * an empty list, `2 rows` for a table.
 */
export function formatValue(kind: FieldKind, value: FieldValue): string {
  if ("number" in value) {
    const unit = numberSpecOf(kind)?.unit;
    return `${formatNumber(value.number)}${unit ? ` ${unit}` : ""}`;
  }
  if ("duration" in value) return durationSpecOf(kind) ? formatDurationText(value.duration, kind) : formatSeconds(value.duration);
  if ("time" in value) return formatClock24(value.time);
  if ("flag" in value) return value.flag ? "Yes" : "No";
  if ("choices" in value) return value.choices.length > 0 ? value.choices.join(", ") : "None";
  if ("segments" in value) {
    return value.segments.length > 0 ? value.segments.map((s) => `${s.label} ${formatDuration(s.minutes)}`).join(", ") : "None";
  }
  if ("rows" in value) return `${value.rows.length} ${value.rows.length === 1 ? "row" : "rows"}`;
  return inputText(value, kind);
}

/**
 * The actual written against the plan, for numbers and durations that are
 * both set: a number as a percentage of the plan (`+3%`, as the design writes
 * it; `+0.2 km` when the plan is 0), a duration as time (`−8s`, `+12m 5s`).
 */
export function fieldDiff(kind: FieldKind, plan: FieldValue | null, actual: FieldValue | null): string | null {
  if (!plan || !actual) return null;
  const sign = (n: number) => (n > 0 ? "+" : "−");
  if ("number" in plan && "number" in actual) {
    const delta = Math.round((actual.number - plan.number) * 100) / 100;
    const unit = unitOf(kind);
    if (plan.number === 0) {
      const text = formatNumber(Math.abs(delta));
      return delta === 0 ? `0${unit ? ` ${unit}` : ""}` : `${sign(delta)}${text}${unit ? ` ${unit}` : ""}`;
    }
    const percent = Math.round(Math.abs(delta / plan.number) * 100);
    return percent === 0 ? "0%" : `${sign(delta)}${percent}%`;
  }
  if ("duration" in plan && "duration" in actual) {
    const delta = actual.duration - plan.duration;
    return delta === 0 ? "0s" : `${sign(delta)}${formatSeconds(Math.abs(delta))}`;
  }
  return null;
}

/**
 * Seconds for a typed duration: a plain number is minutes (`45`, `7.5`),
 * `5:40` is minutes and seconds, `1:05:00` hours, minutes and seconds, and
 * `1h 20m 5s` spells the parts out. `null` if it is none of these.
 */
export function parseDuration(text: string): number | null {
  const t = text.trim();
  let match = /^(\d+(?:[.,]\d+)?)$/.exec(t);
  if (match?.[1]) return Math.round(Number(match[1].replace(",", ".")) * 60);
  match = /^(\d+):([0-5]\d)$/.exec(t);
  if (match?.[1] && match[2]) return Number(match[1]) * 60 + Number(match[2]);
  match = /^(\d+):([0-5]\d):([0-5]\d)$/.exec(t);
  if (match?.[1] && match[2] && match[3]) return Number(match[1]) * 3600 + Number(match[2]) * 60 + Number(match[3]);
  match = /^(?:(\d+)\s*h)?\s*(?:(\d+)\s*m)?\s*(?:(\d+)\s*s)?$/.exec(t);
  if (match && t !== "") return Number(match[1] ?? 0) * 3600 + Number(match[2] ?? 0) * 60 + Number(match[3] ?? 0);
  return null;
}

/**
 * Seconds for a duration typed into a field of `spec`: the unit may follow
 * (`5:40 /km`), and with minutes precision `h:mm` is hours and minutes
 * (`1:20`), where seconds precision reads it as minutes and seconds. Other
 * forms are those of {@link parseDuration}. `null` if unreadable.
 */
export function parseDurationFor(text: string, spec: Pick<DurationSpec, "unit" | "precision">): number | null {
  let t = text.trim();
  if (spec.unit && t.endsWith(spec.unit)) t = t.slice(0, t.length - spec.unit.length).trim();
  if (spec.precision === "minutes") {
    const match = /^(\d+):([0-5]\d)$/.exec(t);
    if (match?.[1] && match[2]) return Number(match[1]) * 3600 + Number(match[2]) * 60;
  }
  return parseDuration(t);
}

/** The longest duration a field holds: seconds in a `u32`. */
export const MAX_DURATION_SECONDS = 4_294_967_295;

/** The outcome of reading what was typed into a field. */
export type Parsed =
  | { ok: true; value: FieldValue }
  /** Nothing typed: there is nothing to write (a value cannot be cleared). */
  | { ok: "empty" }
  | { ok: false; message: string };

/** How far from the step grid a number may be (the SDK's `STEP_TOLERANCE`). */
const STEP_TOLERANCE = 1e-9;

/** The longest time of day: `24:00`, in minutes. */
const MAX_TIME = 1440;

/** The unit after a value in a message, with the space (`" km"`), or nothing. */
const suffix = (unit: string | null | undefined): string => (unit ? ` ${unit}` : "");

/** Why a number does not fit the bounds or step of `def`'s number kind, or `null`. */
function numberProblem(def: FieldDef, spec: ReturnType<typeof numberSpecOf> & object, n: number): string | null {
  const { min, max, unit, step } = spec;
  if (!Number.isFinite(n)) return `${def.label} must be a number.`;
  if (min !== null && n < min) return `${def.label} must be at least ${formatNumber(min)}${suffix(unit)}.`;
  if (max !== null && n > max) return `${def.label} must be at most ${formatNumber(max)}${suffix(unit)}.`;
  if (step !== null && step > 0 && Number.isFinite(step)) {
    const base = min ?? 0;
    const nearest = base + Math.round((n - base) / step) * step;
    if (Math.abs(nearest - n) > STEP_TOLERANCE) {
      const from = base === 0 ? "" : ` counted from ${formatNumber(base)}`;
      return `${def.label} must be a multiple of ${formatNumber(step)}${suffix(unit)}${from}.`;
    }
  }
  return null;
}

/**
 * Why `value` does not fit `def`, or `null` if it does: the SDK's `FieldDef::check` for every kind but `rows` (see
 * `rowsProblems`), which `field_check_cases.json` holds it to. That is the kind of the value, number bounds and step,
 * duration bounds, the length of text and references, times of day, the options of a choice or choices field, and the
 * limits of a step list. The demo api and the input fields use it to answer a write like the backend would.
 */
export function valueProblem(def: FieldDef, value: FieldValue): string | null {
  const kind = def.kind;
  if (!kindHolds(kind, value)) return `${def.label} must be a ${kindName(kind)} value.`;
  const number = numberSpecOf(kind);
  if (number && "number" in value) return numberProblem(def, number, value.number);
  if (typeof kind === "object" && "text" in kind && "text" in value && byteLength(value.text) > MAX_TEXT_BYTES) {
    return `${def.label} takes at most ${MAX_TEXT_BYTES} bytes.`;
  }
  if (typeof kind === "object" && "ref" in kind && "ref" in value) {
    if (value.ref === "") return `${def.label} needs an entry.`;
    if (byteLength(value.ref) > MAX_TEXT_BYTES) return `${def.label} takes at most ${MAX_TEXT_BYTES} bytes.`;
  }
  if (kind === "segments" && "segments" in value) return stepsProblem(value.segments);
  const duration = durationSpecOf(kind);
  if (duration && "duration" in value) {
    if (value.duration > MAX_DURATION_SECONDS) return `${def.label} is too long.`;
    if (duration.min !== null && value.duration < duration.min) {
      return `${def.label} must be at least ${formatDurationText(duration.min, kind)}.`;
    }
    if (duration.max !== null && value.duration > duration.max) {
      return `${def.label} must be at most ${formatDurationText(duration.max, kind)}.`;
    }
  }
  if (kind === "time" && "time" in value && !(value.time >= 0 && value.time <= MAX_TIME)) {
    return `${def.label} must be a time of day, 0:00 to 24:00.`;
  }
  if (typeof kind === "object" && "choice" in kind && "choice" in value && !kind.choice.includes(value.choice)) {
    return `${def.label} must be one of ${kind.choice.join(", ")}.`;
  }
  if (typeof kind === "object" && "choices" in kind && "choices" in value) {
    if (!value.choices.every((c) => kind.choices.includes(c))) return `${def.label} must be some of ${kind.choices.join(", ")}.`;
    const twice = value.choices.find((c, i) => value.choices.indexOf(c) !== i);
    if (twice !== undefined) return `${def.label} lists ${twice} twice.`;
  }
  return null;
}

/** `value` as a parse result: accepted unless it breaks the bounds or options of `def`. */
function checked(def: FieldDef, value: FieldValue): Parsed {
  const problem = valueProblem(def, value);
  return problem === null ? { ok: true, value } : { ok: false, message: problem };
}

/** Read a typed duration for a field of `spec`. */
function parseDurationInput(def: FieldDef, spec: Required<DurationSpec>, text: string): Parsed {
  const seconds = parseDurationFor(text, spec);
  if (seconds === null) {
    const example = spec.precision === "minutes" ? "minutes, 45m or 1h 20m" : "minutes, 5:40 or 1h 20m";
    return { ok: false, message: `${def.label}: use ${example}.` };
  }
  if (seconds > MAX_DURATION_SECONDS) return { ok: false, message: `${def.label} is too long.` };
  if (spec.precision === "minutes" && seconds % 60 !== 0) {
    return { ok: false, message: `${def.label} takes whole minutes, like 45m or 1h 20m.` };
  }
  return checked(def, { duration: seconds });
}

/** Read the text typed for a field of `def`, checking number bounds and step, duration bounds, times of day, choice options and the shape of days. */
export function parseFieldInput(def: FieldDef, raw: string): Parsed {
  const text = raw.trim();
  if (text === "") return { ok: "empty" };
  const kind = def.kind;
  if (typeof kind === "object" && "number" in kind) {
    const n = Number(text.replace(",", "."));
    if (!Number.isFinite(n)) return { ok: false, message: `${def.label} must be a number.` };
    return checked(def, { number: n });
  }
  if (typeof kind === "object" && "choice" in kind) return checked(def, { choice: text });
  const duration = durationSpecOf(kind);
  if (duration) return parseDurationInput(def, duration, text);
  switch (kindName(kind)) {
    case "time": {
      const minutes = parseClock(text);
      return minutes === null ? { ok: false, message: `${def.label}: use a time like 23:00.` } : { ok: true, value: { time: minutes } };
    }
    case "day":
      return /^\d{4}-\d{2}-\d{2}$/.test(text)
        ? { ok: true, value: { day: text } }
        : { ok: false, message: `${def.label} must be a date.` };
    case "flag":
      return { ok: true, value: { flag: text === "true" } };
    case "text":
      return checked(def, { text });
    case "ref":
      return checked(def, { ref: text });
    default:
      return { ok: false, message: `${def.label} cannot be edited here.` };
  }
}
