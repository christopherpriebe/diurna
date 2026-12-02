import { Show, createEffect, createSignal, createUniqueId } from "solid-js";
import { DEFAULT_SPLIT_THRESHOLD_MIN, parseSplitThreshold } from "../lib/splitThreshold";
import { formatDuration } from "../lib/timeInput";
import type { Settings } from "../state/settings";
import { CommitInput } from "./CommitInput";
import { Switch } from "./Switch";

/** Props for {@link SplitThresholdRow}. */
export interface SplitThresholdRowProps {
  /** The todo preferences. */
  todos: Settings["todos"];
}

/**
 * The settings row "Split todos longer than": a duration in minutes (`1h 30m`,
 * `90`; 15 minutes to 8 hours) and a switch that turns the warning off. The
 * change applies at once, so the "Too long" chips follow, and is saved in the
 * backend; a value that cannot be read or is out of range is explained under
 * the row and the field goes back to the stored value. Switching on again
 * brings back the value it had while this row was shown (90 minutes when there
 * was none: the backend keeps only "off").
 */
export function SplitThresholdRow(props: SplitThresholdRowProps) {
  const id = createUniqueId();
  const hintId = `${id}-hint`;
  const errorId = `${id}-error`;
  const [problem, setProblem] = createSignal<string | null>(null);
  const threshold = () => props.todos.threshold();
  const [lastOn, setLastOn] = createSignal(threshold() ?? DEFAULT_SPLIT_THRESHOLD_MIN);
  createEffect(() => {
    const minutes = threshold();
    if (minutes !== null) setLastOn(minutes);
  });

  const commit = async (typed: string) => {
    const parsed = parseSplitThreshold(typed);
    if ("error" in parsed) return setProblem(parsed.error);
    setProblem(null);
    await props.todos.setThreshold(parsed.minutes);
  };
  const fieldText = () => {
    const minutes = threshold();
    return minutes === null ? "" : formatDuration(minutes);
  };
  const error = () => problem() ?? props.todos.thresholdError();
  return (
    <>
      <li class="st-pref">
        <div class="st-pref-text">
          <label class="st-label" for={id}>
            Split todos longer than
          </label>
          <span class="st-hint" id={hintId}>
            A todo with no open subtasks and a longer estimate is marked "Too long", with a Split… button.
          </span>
        </div>
        <span class="st-input st-input-fixed">
          <CommitInput
            id={id}
            type="text"
            class="input"
            inputMode="numeric"
            placeholder="Off"
            value={fieldText()}
            disabled={threshold() === null}
            invalid={error() !== null}
            describedBy={error() ? `${hintId} ${errorId}` : hintId}
            onCommit={commit}
          />
          <Switch
            label="Split long todos"
            checked={threshold() !== null}
            onChange={(on) => {
              setProblem(null);
              void props.todos.setThreshold(on ? lastOn() : null);
            }}
          />
        </span>
      </li>
      <Show when={error()}>
        {(message) => (
          <li class="st-pref">
            <span class="st-error" id={errorId} role="alert">
              {message()}
            </span>
          </li>
        )}
      </Show>
    </>
  );
}
