import { Show, createEffect, createMemo, createSignal, createUniqueId, on } from "solid-js";
import type { ItemOccupancy, PluginData, Segment } from "../lib/api";
import type { DateString } from "../lib/dates";
import { occupiedText, otherAttachments, stepsDiffer } from "../lib/overheadChain";
import type { FieldSlot } from "../lib/fieldSlots";
import { OVERHEAD_PLUGIN, findPreset } from "../lib/presets";
import { segmentsOf, segmentsValue } from "../lib/steps";
import { formatDuration } from "../lib/timeInput";
import { type Detail, type FieldWrite, invalidMessage } from "../state/detail";
import type { Presets } from "../state/overheadPresets";
import { OtherAttachments } from "./OtherAttachments";
import { OverheadSteps } from "./OverheadSteps";
import { PresetBar } from "./PresetBar";

/** Props for {@link OverheadSection}. */
export interface OverheadSectionProps {
  /** The actions that write a field. */
  detail: Pick<Detail, "setPluginField" | "clearPluginField">;
  /** The fields of the overhead chain (the `before` and `after` step lists of the `steps` extension). */
  slots: readonly FieldSlot[];
  /** The stored values of the occurrence's plugin fields. */
  data: readonly PluginData[];
  /** The series-level values of a repeating item's fields, to tell a day's own chain; absent for a one-off. */
  seriesData?: readonly PluginData[];
  /** What the plugins attached to the occurrence, or `undefined` while they have not computed it. */
  occupancy?: ItemOccupancy;
  /** The occurrence's day, which the occupied span counts from. */
  date?: DateString;
  /** The item's title and planned length, for the chain's core row. */
  title: string;
  planMinutes: number;
  /** Minutes the occupied time cuts into sleep (0 if clear), or `null`/absent if the nights are not known. */
  cut?: number | null;
  /** The overhead presets. */
  presets: Presets;
  /** Editing is off, with this as the reason (scope `This and later`). */
  locked?: string | null;
  /** The scope is `All days`: edits go to the series, which a day's own chain shadows. */
  scopeAll?: boolean;
  /** Called after a preset was applied, to say what it did. */
  onApplied?: (presetName: string) => void;
}

/** Which side of the item a step list is on, by its key within the overhead extension (`before`, `after`). */
const slotOf = (slots: readonly FieldSlot[], key: "before" | "after") => slots.find((s) => s.def.key === key);

/**
 * The "Overhead" section of the detail panel (screen 2b): the full chain of
 * what the item occupies, labelled with the plugin that owns it. The owner's
 * steps before and after are editable rows around the item's own row;
 * attachments of other plugins are listed read-only with their plugin (in time
 * order, those that start before the plan above it, those inside it and after
 * it below), and the line under the chain gives the occupied span the plugins
 * computed and whether it is clear of sleep. Every edit writes the `before` or
 * `after` plan field in the current scope. On a repeating item a day's own
 * chain is marked, with a way back to the series' chain. Presets of
 * `core-overhead` replace both lists; the current chain can be saved as one.
 */
export function OverheadSection(props: OverheadSectionProps) {
  const headingId = createUniqueId();
  const [error, setError] = createSignal<string | null>(null);
  const before = () => slotOf(props.slots, "before");
  const after = () => slotOf(props.slots, "after");
  const owner = () => props.slots[0]?.plugin ?? OVERHEAD_PLUGIN;
  const steps = (slot: FieldSlot | undefined, from: readonly PluginData[] = props.data): Segment[] =>
    slot ? segmentsOf(from, slot.plugin, slot.def.key) : [];
  const write = (slot: FieldSlot | undefined) => async (next: Segment[]) =>
    slot ? invalidMessage(await props.detail.setPluginField(slot.plugin, slot.def.key, "plan", segmentsValue(next))) : null;
  const hasPresets = () => owner() === OVERHEAD_PLUGIN;
  const others = createMemo(() => otherAttachments(props.occupancy, owner()));
  // The panel reads the occurrence's fields again after every action and undo; the presets setting is read with them.
  createEffect(on(() => props.data, () => void props.presets.refresh()));

  /** The lists this day overrides: those that differ from the series' (none for a one-off). */
  const overridden = (): FieldSlot[] => {
    const series = props.seriesData;
    if (!series) return [];
    return [before(), after()].filter((s): s is FieldSlot => s !== undefined && stepsDiffer(steps(s), steps(s, series)));
  };

  /** Run the writes in order, stopping at the first that is not `ok`; resolves to whether all went through. */
  const inOrder = async (writes: (() => Promise<FieldWrite>)[]): Promise<boolean> => {
    for (const run of writes) {
      const result = await run();
      setError(invalidMessage(result));
      if (!("ok" in result)) return false;
    }
    return true;
  };
  const apply = async (picked: string) => {
    const preset = findPreset(props.presets.list(), picked);
    const b = before();
    const a = after();
    if (!preset || !b || !a) return;
    // Two writes, one per list: each is its own undo step.
    const done = await inOrder([
      () => props.detail.setPluginField(b.plugin, b.def.key, "plan", segmentsValue(preset.before)),
      () => props.detail.setPluginField(a.plugin, a.def.key, "plan", segmentsValue(preset.after)),
    ]);
    if (done) props.onApplied?.(preset.name);
  };
  const useSeriesChain = async () => {
    // Only the lists this day overrides: clearing another would change nothing.
    await inOrder(overridden().map((s) => () => props.detail.clearPluginField(s.plugin, s.def.key, "plan", "day")));
  };
  /** Save the current chain as a preset; resolves to whether it was saved (the refusal is shown under the section). */
  const save = async (presetName: string): Promise<boolean> => {
    const problem = await props.presets.save(presetName, steps(before()), steps(after()));
    setError(problem);
    return problem === null;
  };

  return (
    <section class="dp-section oh" aria-labelledby={headingId}>
      <div class="oh-head">
        <h3 class="dp-label" id={headingId}>
          Overhead
        </h3>
        <span class="oh-owner">{owner()}</span>
      </div>
      <Show when={overridden().length > 0}>
        <p class="pa-origin oh-origin">
          This day has its own chain{props.scopeAll ? ". All days will not change it." : ""}
          <button type="button" class="pa-link" onClick={() => void useSeriesChain()}>
            Use series chain
          </button>
        </p>
      </Show>
      <div class="oh-chain">
        <OtherAttachments list={others().before} />
        <p class="dp-sublabel">Before</p>
        <OverheadSteps
          name="before"
          addLabel="Add a step before"
          steps={steps(before())}
          disabled={Boolean(props.locked)}
          onChange={write(before())}
        />
        <div class="oh-core">
          <span>{props.title}</span>
          <span class="mono">{formatDuration(props.planMinutes)}</span>
        </div>
        <OtherAttachments list={others().during} />
        <p class="dp-sublabel">After</p>
        <OverheadSteps
          name="after"
          addLabel="Add a step after"
          steps={steps(after())}
          disabled={Boolean(props.locked)}
          onChange={write(after())}
        />
        <OtherAttachments list={others().after} />
      </div>
      <Show when={props.occupancy}>{(o) => <p class="dp-hint">{occupiedText(o().occupied, props.cut, props.date)}</p>}</Show>
      <Show when={props.locked}>{(reason) => <p class="dp-hint">{reason()}</p>}</Show>
      <Show when={hasPresets()}>
        <PresetBar presets={props.presets.list()} disabled={Boolean(props.locked)} onApply={(picked) => void apply(picked)} onSave={save} />
      </Show>
      <Show when={error()}>
        {(message) => (
          <p class="dp-error" role="alert">
            {message()}
          </p>
        )}
      </Show>
    </section>
  );
}
