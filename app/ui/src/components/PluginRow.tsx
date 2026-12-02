import { Show } from "solid-js";
import type { Plugin } from "../lib/api";
import { callTime, pluginBadge, providesSummary } from "../lib/pluginStatus";
import { Badge } from "./Badge";
import { Switch } from "./Switch";

/** Props for {@link PluginRow}. */
export interface PluginRowProps {
  /** The plugin. */
  plugin: Plugin;
  /** Its detail is shown. */
  selected: boolean;
  /** Choose it. */
  onSelect: () => void;
  /** The user flipped its switch to this state. */
  onToggle: (enabled: boolean) => void;
  /** A switch is being flipped: this one ignores flips until it is done (it keeps the focus). */
  toggleBusy: boolean;
}

/**
 * One plugin in the list (screen 2e): a button with its name, `id version ·
 * wasm` (built-in plugins say `built in`), what it provides (one line, cut
 * short with an ellipsis; the title has the full list) and, on the right,
 * a status badge (Degraded, Partial, Off) or the time of its latest call, then
 * its on/off switch (a sibling of the button, as buttons cannot hold controls).
 * Only the selected row's button is in the tab order; the list moves between
 * rows with the arrow keys.
 */
export function PluginRow(props: PluginRowProps) {
  // "Off" is already said by the switch beside the row; the detail panel carries the badge.
  const badge = () => {
    const b = pluginBadge(props.plugin);
    return b?.label === "Off" ? null : b;
  };
  const provides = () => providesSummary(props.plugin);
  return (
    <div class="st-rowline" classList={{ "is-selected": props.selected }}>
      <button
        type="button"
        class="st-row"
        data-plugin-row=""
        aria-pressed={props.selected}
        tabIndex={props.selected ? 0 : -1}
        onClick={props.onSelect}
      >
        <span class="st-row-name">
          <span class="st-row-title">{props.plugin.name}</span>
          <span class="st-mono st-muted">
            {props.plugin.id} {props.plugin.version} · {props.plugin.builtin ? "built in" : "wasm"}
          </span>
        </span>
        <span class="st-mono st-muted st-row-provides" title={provides()}>
          {provides()}
        </span>
        <span class="st-row-end">
          <Show when={badge()} fallback={<span class="st-mono st-subtle">{callTime(props.plugin.call_micros)}</span>}>
            {(b) => <Badge tone={b().tone}>{b().label}</Badge>}
          </Show>
        </span>
      </button>
      <div class="st-switch-cell">
        <Switch
          label={`Run ${props.plugin.name}`}
          checked={props.plugin.enabled}
          busy={props.toggleBusy}
          onChange={props.onToggle}
        />
      </div>
    </div>
  );
}
