import { For, Show } from "solid-js";
import type { LogLine, Plugin } from "../lib/api";
import { NOTICE_LOG_LINES, logLineText, noticeTitle } from "../lib/pluginStatus";
import { Button } from "./Button";

/** Props for {@link PluginNotice}. */
export interface PluginNoticeProps {
  /** The plugin that is not healthy. */
  plugin: Plugin;
  /** How many of its ghost proposals are stale. */
  staleCount: number;
  /** Whether those are hidden from the calendar. */
  staleHidden: boolean;
  /** A retry is running. */
  retrying: boolean;
  /** Why the last retry failed, else `null`. */
  retryError: string | null;
  /** The plugin's log, oldest first (the notice shows the latest few); empty if it could not be read. */
  log: readonly LogLine[];
  /** "Full log": open the whole log. */
  onViewLog: () => void;
  /** "Retry now". */
  onRetry: () => void;
  /** "Hide stale proposals" / "Show stale proposals". */
  onToggleStale: () => void;
}

/**
 * The notice under a plugin row that is not healthy (screen 2e): what
 * happened, the latest few lines of the plugin's log, and what the user can do
 * about it (Retry now, Full log and, when it has stale proposals, Hide stale
 * proposals), with the reassurance that their data is safe. While the log has
 * no lines (not read yet, or it could not be read) the last error stands in
 * for it.
 */
export function PluginNotice(props: PluginNoticeProps) {
  const health = () => props.plugin.health;
  /** The sentence on what became of the plugin's stale proposals; empty when it has none. */
  const staleSentence = () => {
    if (props.staleCount === 0) return "";
    const many = props.staleCount !== 1;
    if (props.staleHidden) return `Its last ${many ? `${props.staleCount} proposals are` : "proposal is"} hidden from the calendar. `;
    return `Its last ${many ? `${props.staleCount} proposals stay` : "proposal stays"} on the calendar marked stale. `;
  };
  return (
    <section
      class="st-notice"
      classList={{ "st-notice-warning": health().state !== "paused" }}
      role="group"
      aria-label={`${props.plugin.name} problem`}
    >
      <h3 class="st-notice-title">{noticeTitle(health())}</h3>
      <p class="st-notice-text">
        {staleSentence()}Your items and logged data are untouched, and every other plugin keeps running.
      </p>
      <Show
        when={props.log.length > 0}
        fallback={
          <Show when={health().error}>
            {(error) => (
              <pre class="st-log" aria-label="Last error">
                {error()}
              </pre>
            )}
          </Show>
        }
      >
        <ol class="st-log st-log-lines" aria-label="Recent log">
          <For each={props.log.slice(-NOTICE_LOG_LINES)}>{(line) => <li>{logLineText(line)}</li>}</For>
        </ol>
      </Show>
      <div class="st-notice-actions">
        <Button variant="primary" size="sm" disabled={props.retrying} onClick={props.onRetry}>
          Retry now
        </Button>
        <Button variant="secondary" size="sm" onClick={props.onViewLog}>
          Full log
        </Button>
        <Show when={props.staleCount > 0 || props.staleHidden}>
          <Button variant="ghost" size="sm" aria-pressed={props.staleHidden} onClick={props.onToggleStale}>
            {props.staleHidden ? "Show stale proposals" : "Hide stale proposals"}
          </Button>
        </Show>
      </div>
      <Show when={props.retryError}>
        {(message) => (
          <p class="st-error" role="alert">
            Could not retry: {message()}
          </p>
        )}
      </Show>
    </section>
  );
}
