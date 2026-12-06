import { For, Show, createEffect, onMount } from "solid-js";
import { logPath } from "../state/appLog";
import type { Settings } from "../state/settings";
import { Button } from "./Button";

/** Props for {@link AppLogBlock}. */
export interface AppLogBlockProps {
  /** The Settings state: the app log and, for the file's path, the database location. */
  settings: Settings;
}

/**
 * The "Log" block of Settings → Data and backup (D120): the newest lines of
 * the app's own log file (D86), oldest first so that the newest is at the
 * bottom, in a read-only, keyboard-scrollable region that is scrolled to the
 * bottom whenever the lines are read, with the file's path and a Refresh
 * button. A failed read keeps the lines and says why.
 */
export function AppLogBlock(props: AppLogBlockProps) {
  const log = () => props.settings.log;
  const path = () => logPath(props.settings.backup.info()?.db_path);
  let region: HTMLDivElement | undefined;
  onMount(() => void log().refresh());
  // The newest line is the last: show it.
  createEffect(() => {
    log().lines();
    if (region) region.scrollTop = region.scrollHeight;
  });
  return (
    <section class="st-block" aria-label="Log">
      <div class="st-block-head">
        <h3 class="st-eyebrow">Log</h3>
        <Button variant="ghost" size="sm" disabled={log().loading()} onClick={() => void log().refresh()}>
          Refresh
        </Button>
      </div>
      <p class="st-note">
        Failed starts, plugin recomputes that failed and daily backups that could not be made are written to this file.
        The newest line is last.
      </p>
      <p class="st-done st-mono">{path() ?? "logs/diurna.log in the data folder"}</p>
      <Show when={log().error()}>
        {(message) => (
          <p class="st-error" role="alert">
            Could not read the log: {message()}
          </p>
        )}
      </Show>
      <Show
        when={log().lines().length > 0}
        fallback={
          <Show when={log().read()}>
            <p class="st-note">Nothing logged.</p>
          </Show>
        }
      >
        <div ref={region} class="st-log st-log-full" role="log" aria-label="App log" tabindex="0">
          <ol class="st-log-lines">
            <For each={log().lines()}>{(line) => <li>{line}</li>}</For>
          </ol>
        </div>
      </Show>
    </section>
  );
}
