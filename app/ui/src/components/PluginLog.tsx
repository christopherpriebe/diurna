import { For, Show } from "solid-js";
import type { Plugin } from "../lib/api";
import { logLineText } from "../lib/pluginStatus";
import type { PluginLogs } from "../state/pluginLogs";
import { Button } from "./Button";

/** Props for {@link PluginLog}. */
export interface PluginLogProps {
  /** The plugin whose log is open. */
  plugin: Plugin;
  /** The log state. */
  logs: PluginLogs;
}

/**
 * The full log of a plugin, in the detail panel: what the plugin logged and
 * the calls of it that failed, oldest first, as the host kept them (the last
 * 200 lines).
 */
export function PluginLog(props: PluginLogProps) {
  const lines = () => props.logs.lines(props.plugin.id);
  return (
    <section class="st-block" aria-label={`${props.plugin.name} log`}>
      <div class="st-block-head">
        <h3 class="st-eyebrow">Log</h3>
        <Button variant="ghost" size="sm" onClick={props.logs.hide}>
          Hide log
        </Button>
      </div>
      <Show when={props.logs.error()}>
        {(message) => (
          <p class="st-error" role="alert">
            Could not read the log: {message()}
          </p>
        )}
      </Show>
      <Show
        when={lines().length > 0}
        fallback={
          <p class="st-note" aria-busy={props.logs.loading()}>
            {props.logs.loading() ? "Reading the log…" : "Nothing logged yet."}
          </p>
        }
      >
        <ol class="st-log st-log-full" aria-label="Log lines" tabindex="0">
          <For each={lines()}>{(line) => <li>{logLineText(line)}</li>}</For>
        </ol>
      </Show>
    </section>
  );
}
