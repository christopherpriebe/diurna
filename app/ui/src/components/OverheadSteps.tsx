import { Index, Show, createSignal } from "solid-js";
import type { Segment } from "../lib/api";
import { addStep, changeStep, moveStepUp, parseMinutes, removeStep, stepsProblem } from "../lib/steps";
import { Button } from "./Button";
import { CommitInput } from "./CommitInput";

/** Props for {@link OverheadSteps}. */
export interface OverheadStepsProps {
  /** Names the rows' controls (`before step 1 label`, `Move before step 2 up`); a list's name in lower case. */
  name: string;
  /** The add button's text. */
  addLabel: string;
  /** The steps in time order (the first happens first). */
  steps: readonly Segment[];
  /** Steps that cannot be edited now (the scope is `This and later`). */
  disabled: boolean;
  /**
   * Write the new list. Resolves to the message of a refused list, else
   * `null`; the list is shown again from the stored value either way.
   */
  onChange: (steps: Segment[]) => Promise<string | null>;
}

/**
 * A list of steps as editable rows (one side of the overhead chain, or any
 * plugin's `segments` field): label, minutes, move up and
 * remove for each step, then the add button. Every edit writes the
 * whole list through `onChange`. A step takes whole minutes and a label; a
 * value that does not fit is refused under the rows before anything is sent.
 */
export function OverheadSteps(props: OverheadStepsProps) {
  const [error, setError] = createSignal<string | null>(null);
  const write = async (next: Segment[]): Promise<void> => {
    // The limits of the SDK's `FieldDef::check`, so a list that would be refused is not sent.
    const problem = stepsProblem(next);
    setError(problem ?? (await props.onChange(next)));
  };
  const rowName = (i: number) => `${props.name} step ${i + 1}`;
  const cap = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

  return (
    <div class="oh-steps">
      {/* By position, so a row keeps its DOM (and focus) when the list is read again after a write. */}
      <Index each={props.steps}>
        {(step, i) => (
          <div class="oh-step">
            <CommitInput
              id={`${props.name}-label-${i}`}
              label={`${cap(rowName(i))} label`}
              type="text"
              class="input oh-label"
              disabled={props.disabled}
              normalize={(typed) => typed.trim()}
              value={step().label}
              onCommit={(label) => {
                if (label === "") {
                  setError("Give the step a name.");
                  return;
                }
                return write(changeStep(props.steps, i, { label }));
              }}
            />
            <CommitInput
              id={`${props.name}-minutes-${i}`}
              label={`${cap(rowName(i))} minutes`}
              type="text"
              class="input oh-minutes"
              disabled={props.disabled}
              value={String(step().minutes)}
              onCommit={(typed) => {
                const minutes = parseMinutes(typed);
                if (minutes === null) {
                  setError("Minutes must be a whole number.");
                  return;
                }
                return write(changeStep(props.steps, i, { minutes }));
              }}
            />
            <Button
              variant="ghost"
              size="sm"
              icon
              aria-label={`Move ${rowName(i)} up`}
              disabled={props.disabled || i === 0}
              onClick={() => void write(moveStepUp(props.steps, i))}
            >
              ↑
            </Button>
            <Button
              variant="ghost"
              size="sm"
              icon
              aria-label={`Remove ${rowName(i)}`}
              disabled={props.disabled}
              onClick={() => void write(removeStep(props.steps, i))}
            >
              ×
            </Button>
          </div>
        )}
      </Index>
      <Button
        variant="ghost"
        size="sm"
        class="oh-add"
        disabled={props.disabled}
        onClick={() => void write(addStep(props.steps))}
      >
        {props.addLabel}
      </Button>
      <Show when={error()}>
        {(message) => (
          <p class="dp-error" role="alert">
            {message()}
          </p>
        )}
      </Show>
    </div>
  );
}
