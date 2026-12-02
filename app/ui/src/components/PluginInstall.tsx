import { Show, createUniqueId } from "solid-js";
import type { PluginManage } from "../state/pluginManage";
import { Button } from "./Button";

/** Props for {@link PluginInstall}. */
export interface PluginInstallProps {
  /** The plugin manager. */
  manage: PluginManage;
}

/**
 * The form behind "Install from file…" (the button is in the section header):
 * the path of a plugin component (`.wasm`). The webview cannot hand the app a
 * file's path, and there is no file dialog yet, so the path is typed or
 * pasted. The backend checks the component, copies it into the plugins folder
 * and starts it; why a file was refused is shown under the field.
 */
export function PluginInstall(props: PluginInstallProps) {
  const m = () => props.manage;
  const inputId = createUniqueId();
  const hintId = createUniqueId();
  const submit = (e: SubmitEvent) => {
    e.preventDefault();
    void m().install();
  };
  return (
    <div class="st-install">
      <Show when={m().installOpen()}>
        <form class="st-setting" aria-label="Install a plugin" onSubmit={submit}>
          <label class="st-label" for={inputId}>
            Plugin file
          </label>
          <div class="st-input">
            <input
              id={inputId}
              class="input mono"
              type="text"
              spellcheck={false}
              autocomplete="off"
              placeholder="/Users/you/Downloads/running.wasm"
              aria-describedby={hintId}
              aria-invalid={m().installError() !== null}
              value={m().path()}
              onInput={(e) => m().setPath(e.currentTarget.value)}
            />
            <Button type="submit" variant="primary" size="sm" disabled={m().installing() || m().path().trim() === ""}>
              {m().installing() ? "Installing…" : "Install"}
            </Button>
          </div>
          <span class="st-hint" id={hintId}>
            The full path of a plugin component (.wasm). It is checked, copied into the plugins folder and started; a plugin with the
            same id is replaced.
          </span>
          <Show when={m().installError()}>
            {(message) => (
              <p class="st-error" role="alert">
                {message()}
              </p>
            )}
          </Show>
        </form>
      </Show>
      <Show when={m().installed()}>
        {(message) => (
          <p class="st-note" role="status">
            {message()}
          </p>
        )}
      </Show>
    </div>
  );
}
