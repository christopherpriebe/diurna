import { For, Show } from "solid-js";
import type { UnloadedPlugin } from "../lib/api";
import { Badge } from "./Badge";

/** Props for {@link UnloadedPlugins}. */
export interface UnloadedPluginsProps {
  /** The files of the plugins folder that are not running. */
  files: readonly UnloadedPlugin[];
  /** The plugins folder, if known. */
  folder: string | null;
}

/**
 * The files in the plugins folder that did not load, each with why: a file
 * that is not a valid plugin (broken) or a second file for a plugin that
 * another file already provides (duplicate), or a valid plugin the app
 * refused. They are not plugins, so they are not selectable; the note under the
 * heading names the folder, since the fix is to delete the file there and
 * restart.
 */
export function UnloadedPlugins(props: UnloadedPluginsProps) {
  return (
    <section class="st-builtin" aria-labelledby="st-unloaded-heading">
      <h3 class="st-eyebrow" id="st-unloaded-heading">
        Not loaded
      </h3>
      <p class="st-note">
        <Show when={props.folder} fallback="Delete the file from the plugins folder and restart.">
          {(folder) => (
            <>
              Delete the file from <span class="st-mono">{folder()}</span> and restart.
            </>
          )}
        </Show>
      </p>
      <ul class="st-list" aria-label="Plugin files that did not load">
        <For each={props.files}>
          {(file) => (
            <li class="st-item st-unloaded">
              <div class="st-row-name">
                <span class="st-row-title st-mono">{file.file}</span>
                <span class="st-note">{file.reason}</span>
              </div>
              <span class="st-row-end">
                <Badge tone={file.kind === "broken" ? "danger" : "warning"}>{file.kind === "broken" ? "Broken" : "Duplicate"}</Badge>
              </span>
            </li>
          )}
        </For>
      </ul>
    </section>
  );
}
