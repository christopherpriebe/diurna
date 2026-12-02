import { Show } from "solid-js";
import type { Item, Rule } from "../lib/api";
import type { DateString } from "../lib/dates";
import { REPEAT_OPTIONS } from "../lib/recur";
import { CommitInput } from "./CommitInput";
import { DetailField } from "./DetailField";

/** Props for {@link RepeatEditor}. */
export interface RepeatEditorProps {
  /** The stored item or series. */
  item: Item;
  /** Called with the chosen rule, `null` for Never. Resolves to whether it was accepted. */
  onRepeat: (rule: Rule | null) => Promise<boolean>;
  /** Called with the last day, `null` for none. Resolves to whether it was accepted. */
  onUntil: (date: DateString | null) => Promise<boolean>;
}

/**
 * The Repeat select (Never / Every day / Weekdays / Weekly) and, for a series,
 * the "Ends" date (committed on blur or Enter). Renders cells of the detail
 * panel's field grid. The controls show what is stored: after a rejected
 * change they go back to it.
 */
export function RepeatEditor(props: RepeatEditorProps) {
  const rule = () => props.item.recur ?? "";
  const until = () => props.item.until ?? "";
  return (
    <>
      <DetailField label="Repeat" area="repeat">
        {(id) => (
          <select
            id={id}
            class="select dp-control"
            value={rule()}
            onChange={async (e) => {
              const el = e.currentTarget;
              const value = el.value as Rule | "";
              await props.onRepeat(value === "" ? null : value);
              if (el.isConnected) el.value = rule(); // not if the panel moved to another item meanwhile
            }}
          >
            {REPEAT_OPTIONS.map((o) => (
              <option value={o.value} selected={o.value === rule()}>
                {o.label}
              </option>
            ))}
          </select>
        )}
      </DetailField>
      <Show when={props.item.recur}>
        <DetailField label="Ends" area="until">
          {(id) => (
            <CommitInput
              id={id}
              type="date"
              min={props.item.date}
              value={until()}
              onCommit={(value) => props.onUntil(value === "" ? null : value)}
            />
          )}
        </DetailField>
      </Show>
    </>
  );
}
