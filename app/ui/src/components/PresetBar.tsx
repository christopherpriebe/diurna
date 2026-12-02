import { For, Show, createSignal } from "solid-js";
import { type Preset, presetLabel } from "../lib/presets";
import { Button } from "./Button";

/** Props for {@link PresetBar}. */
export interface PresetBarProps {
  /** The presets to pick from; the picker is left out when there are none. */
  presets: readonly Preset[];
  /** Neither picking nor saving is wanted now (the picker is disabled). */
  disabled: boolean;
  /** A preset was picked, by name. */
  onApply: (name: string) => void;
  /** Save the current chain under the typed name; resolves to whether it was saved, which empties the name field. */
  onSave: (name: string) => Promise<boolean>;
}

/**
 * The preset controls under the overhead chain: a picker that applies a
 * preset (and springs back to its prompt, so the same preset can be picked
 * again) and a name field with "Save as preset".
 */
export function PresetBar(props: PresetBarProps) {
  const [name, setName] = createSignal("");
  const save = async () => {
    if (await props.onSave(name())) setName("");
  };
  return (
    <div class="oh-presets">
      <Show when={props.presets.length > 0}>
        <select
          class="select oh-preset-pick"
          aria-label="Apply preset"
          disabled={props.disabled}
          onChange={(e) => {
            const picked = e.currentTarget.value;
            e.currentTarget.value = "";
            if (picked !== "") props.onApply(picked);
          }}
        >
          <option value="">Apply a preset…</option>
          <For each={props.presets}>{(p) => <option value={p.name}>{presetLabel(p)}</option>}</For>
        </select>
      </Show>
      <input
        class="input oh-preset-name"
        aria-label="Preset name"
        placeholder="Name, e.g. gym"
        value={name()}
        onInput={(e) => setName(e.currentTarget.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.isComposing) void save();
        }}
      />
      <Button size="sm" onClick={() => void save()}>
        Save as preset
      </Button>
    </div>
  );
}
