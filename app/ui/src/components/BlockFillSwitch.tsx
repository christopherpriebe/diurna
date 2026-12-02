import { Show, createEffect, createSignal, on } from "solid-js";
import type { BlockOpenState } from "../lib/todoFill";
import { type Detail, type FieldWrite, invalidMessage } from "../state/detail";
import { Switch } from "./Switch";

/** Props for {@link BlockFillSwitch}. */
export interface BlockFillSwitchProps {
  /** The panel's actions for the `open` flag, and which occurrence is shown (a refusal belongs to that one only). */
  detail: Pick<Detail, "setBlockOpen" | "clearBlockOpenDay" | "selectedKey">;
  /** The flag of the shown block. */
  open: BlockOpenState;
}

/**
 * The switch "Fill this block with todos" (D59), the `open` plan flag of the
 * shown task block. On a repeating block the switch is the series' value; this
 * day alone can be turned the other way, or put back to the series' value. A
 * refused write says why under the switch, until another occurrence is shown.
 */
export function BlockFillSwitch(props: BlockFillSwitchProps) {
  /** Why the latest write was refused, shown under the switch. */
  const [error, setError] = createSignal<string | null>(null);
  // The reason belongs to the occurrence it was written for.
  createEffect(on(() => props.detail.selectedKey(), () => setError(null), { defer: true }));
  const write = async (pending: Promise<FieldWrite>) => {
    const key = props.detail.selectedKey();
    const message = invalidMessage(await pending);
    if (props.detail.selectedKey() === key) setError(message);
  };
  return (
    <div class="bt-fill">
      <div class="bt-fill-row">
        <span class="bt-fill-label" aria-hidden="true">
          Fill this block with todos
        </span>
        <Switch
          label="Fill this block with todos"
          checked={props.open.checked}
          onChange={(on) => void write(props.detail.setBlockOpen(on, "series"))}
        />
      </div>
      <Show when={props.open.recurring}>
        <p class="bt-fill-note">
          <Show
            when={props.open.dayOverride !== null}
            fallback={
              <button
                type="button"
                class="linkbtn"
                onClick={() => void write(props.detail.setBlockOpen(!props.open.checked, "day"))}
              >
                {props.open.checked ? "Turn off for this day only" : "Turn on for this day only"}
              </button>
            }
          >
            This day is {props.open.dayOverride ? "open" : "closed"}, unlike the series.{" "}
            <button type="button" class="linkbtn" onClick={() => void write(props.detail.clearBlockOpenDay())}>
              Use series value
            </button>
          </Show>
        </p>
      </Show>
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
