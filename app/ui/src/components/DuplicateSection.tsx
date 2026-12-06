import { createEffect, createSignal, on } from "solid-js";
import { type DateString, addDays } from "../lib/dates";
import { Button } from "./Button";
import { DetailField } from "./DetailField";

/** Props for {@link DuplicateSection}. */
export interface DuplicateSectionProps {
  /** The selected occurrence's date; Duplicate defaults to the day after. */
  date: DateString;
  /** Identifies the selection; the chosen date resets when it changes. */
  selectionKey: string;
  /** Copy to the given day. */
  onDuplicate: (target: DateString) => void;
}

/**
 * The "Duplicate to" date field and button, at the end of the detail panel's
 * scrolling body. The date starts at the day after the occurrence and resets
 * when another occurrence is selected.
 */
export function DuplicateSection(props: DuplicateSectionProps) {
  const [target, setTarget] = createSignal(addDays(props.date, 1));
  createEffect(
    on(
      () => props.selectionKey,
      () => setTarget(addDays(props.date, 1)),
      { defer: true },
    ),
  );
  return (
    <section class="dp-section" aria-label="Duplicate">
      <div class="dp-dup">
        <DetailField label="Duplicate to" area="auto">
          {(id) => (
            <input
              id={id}
              class="input dp-control"
              type="date"
              value={target()}
              onInput={(e) => setTarget(e.currentTarget.value)}
            />
          )}
        </DetailField>
        <Button size="sm" disabled={target() === ""} onClick={() => props.onDuplicate(target())}>
          Duplicate
        </Button>
      </div>
      <p class="dp-hint">Copies the time, overhead and notes as a one-off.</p>
    </section>
  );
}
