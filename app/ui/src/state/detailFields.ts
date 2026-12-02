/**
 * The plugin-field actions of the detail panel: writing and clearing the
 * values that plugins declare on an item (`Detail.setPluginField` and
 * `Detail.clearPluginField`). They run on the panel's action queue like every
 * other action (see `detailQueue`); this module decides which day a value
 * belongs to and how a refused value is told apart from a failed action.
 *
 * @module
 */
import { type Api, ApiError, type FieldValue, type Phase, type Problem, type Scope, normalizeError } from "../lib/api";
import type { DateString } from "../lib/dates";
import { stay } from "./detailNext";
import type { Selection } from "./detailPanel";
import type { ActionQueue } from "./detailQueue";

/**
 * What came of a plugin field write or clear: `ok`; `invalid` with the
 * backend's message for the field to show beside itself (nothing changed),
 * and, when the backend names them, the `problems` with their row and column
 * for a table to show under its cells; or `failed`, any other failure (shown in the panel's error line) or an
 * action dropped because the user moved on. A caller that does several writes
 * in a row stops at the first that is not `ok`.
 */
export type FieldWrite = { ok: true } | { invalid: string; problems?: readonly Problem[] } | { failed: true };

/** The message of an `invalid` answer, else `null`. */
export const invalidMessage = (result: FieldWrite): string | null => ("invalid" in result ? result.invalid : null);

/** Which value a clear removes: the one the scope reaches, or this day's own value of a repeating item. */
export type ClearFrom = "scope" | "day";

/** Which level a plan value is written at: the whole series, or just the shown day. */
export type PlanLevel = "series" | "day";

/** The plugin-field actions of the panel. */
export interface FieldActions {
  /** See {@link Detail.setPluginField}. */
  setPluginField: (plugin: string, key: string, phase: Phase, value: FieldValue) => Promise<FieldWrite>;
  /** See {@link Detail.clearPluginField}. */
  clearPluginField: (plugin: string, key: string, phase: Phase, from?: ClearFrom) => Promise<FieldWrite>;
  /**
   * Write a plan value at a level of its own, whatever the scope selector
   * says: `series` is the series' value of a repeating item (a one-off has
   * only its own day), `day` the shown day's own value.
   */
  setPlanField: (plugin: string, key: string, value: FieldValue, at: PlanLevel) => Promise<FieldWrite>;
}

/**
 * Create the field actions over the panel's queue. `scope` reads the scope
 * chosen in the panel at the moment an action is called.
 */
export function createFieldActions(
  api: Pick<Api, "setPluginField" | "clearPluginField">,
  scope: () => Scope,
  perform: ActionQueue["perform"],
): FieldActions {
  /**
   * A plugin field write or clear on the selected occurrence, with the day it
   * addresses: the day for an actual, a one-off or "this day"; `null` (the
   * series) for a plan value of a repeating item with scope `all`.
   */
  const fieldAction = async (
    phase: Phase,
    from: ClearFrom | "series",
    call: (sel: Selection, day: DateString | null) => Promise<void>,
  ): Promise<FieldWrite> => {
    const sc = scope();
    const refusal: { value: { message: string; problems: readonly Problem[] } | null } = { value: null };
    const ran = await perform(async (sel, current) => {
      const planOfSeries = phase === "plan" && current.recur !== null;
      if (planOfSeries && from === "scope" && sc === "future") {
        throw new ApiError("invalid", "A field applies to one day or the whole series: pick This day or All days.");
      }
      const day = planOfSeries && (from === "series" || (from === "scope" && sc === "all")) ? null : sel.date;
      try {
        await call(sel, day);
      } catch (e) {
        const error = normalizeError(e);
        // A refused value is shown by its field and changes nothing; anything else is the panel's error.
        if (error.code !== "invalid") throw e;
        refusal.value = { message: error.message, problems: error.problems };
      }
      return stay(sel);
    }, true);
    if (refusal.value !== null) return { invalid: refusal.value.message, problems: refusal.value.problems };
    return ran ? { ok: true } : { failed: true };
  };

  return {
    setPluginField: (plugin, key, phase, value) =>
      fieldAction(phase, "scope", (sel, day) => api.setPluginField({ item_id: sel.itemId, date: day, plugin, key, phase }, value)),
    clearPluginField: (plugin, key, phase, from = "scope") =>
      fieldAction(phase, from, (sel, day) => api.clearPluginField({ item_id: sel.itemId, date: day, plugin, key, phase })),
    setPlanField: (plugin, key, value, at) =>
      fieldAction("plan", at === "series" ? "series" : "day", (sel, day) =>
        api.setPluginField({ item_id: sel.itemId, date: day, plugin, key, phase: "plan" }, value),
      ),
  };
}
