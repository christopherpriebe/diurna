import { createUniqueId } from "solid-js";
import type { PluginData, Segment } from "../lib/api";
import type { FieldSlot } from "../lib/fieldSlots";
import { segmentsOf, segmentsValue } from "../lib/steps";
import { type Detail, invalidMessage } from "../state/detail";
import { OverheadSteps } from "./OverheadSteps";

/** Props for {@link StepListSection}. */
export interface StepListSectionProps {
  /** The action that writes a field. */
  detail: Pick<Detail, "setPluginField">;
  /** A `segments` field of a plugin other than the overhead chain's owner. */
  slot: FieldSlot;
  /** The stored values of the occurrence's plugin fields. */
  data: readonly PluginData[];
  /** Editing is off, with this as the reason. */
  locked?: string | null;
}

/**
 * Any plugin's list of steps (a `segments` field that is not the overhead
 * chain) as a section of its own, labelled with the field and its plugin and
 * edited with the same rows as the chain. It is written in the field's phase
 * (the plan for a field of both phases).
 */
export function StepListSection(props: StepListSectionProps) {
  const headingId = createUniqueId();
  const phase = () => (props.slot.def.phase === "actual" ? "actual" : "plan");
  const steps = (): Segment[] => segmentsOf(props.data, props.slot.plugin, props.slot.def.key, phase());
  return (
    <section class="dp-section oh" aria-labelledby={headingId}>
      <div class="oh-head">
        <h3 class="dp-label" id={headingId}>
          {props.slot.def.label}
        </h3>
        <span class="oh-owner">{props.slot.plugin}</span>
      </div>
      <OverheadSteps
        name={props.slot.def.label.toLowerCase()}
        addLabel="Add a step"
        steps={steps()}
        disabled={Boolean(props.locked)}
        onChange={async (next) =>
          invalidMessage(await props.detail.setPluginField(props.slot.plugin, props.slot.def.key, phase(), segmentsValue(next)))
        }
      />
    </section>
  );
}
