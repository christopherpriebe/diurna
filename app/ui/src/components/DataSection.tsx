import { Show, createUniqueId, onMount } from "solid-js";
import type { Settings } from "../state/settings";
import { Button } from "./Button";

/** Props for {@link DataSection}. */
export interface DataSectionProps {
  /** The Settings state. */
  settings: Settings;
}

/**
 * Settings → Data and backup: where the database file is, and "Back up now",
 * which writes a copy of the whole database to the path in the field. The
 * field starts with a dated path in a `backups` folder next to the database;
 * the backend creates the folder, and refuses a relative path and a file that
 * already exists, which is written under the field. A finished backup says
 * where it went.
 */
export function DataSection(props: DataSectionProps) {
  const backup = () => props.settings.backup;
  const fieldId = createUniqueId();
  const errorId = `${fieldId}-error`;
  onMount(() => void backup().load());
  const onSubmit = (e: SubmitEvent) => {
    e.preventDefault();
    void backup().run();
  };
  return (
    <section class="st-page" aria-labelledby="st-data-title">
      <header class="st-head">
        <h2 class="st-title" id="st-data-title">
          Data and backup
        </h2>
        <p class="st-lead">Everything lives in one database file on this computer.</p>
      </header>
      <section class="st-block" aria-label="Database">
        <h3 class="st-eyebrow">Database</h3>
        <dl class="st-facts st-facts-wide">
          <dt>Location</dt>
          <dd class="st-mono">{backup().info()?.db_path ?? "…"}</dd>
        </dl>
        <Show when={backup().loadError()}>
          {(message) => (
            <p class="st-error" role="alert">
              Could not read the data location: {message()}
            </p>
          )}
        </Show>
      </section>
      <form class="st-block" aria-label="Backup" onSubmit={onSubmit}>
        <h3 class="st-eyebrow">Backup</h3>
        <p class="st-note">
          A backup is a copy of the whole database, made while Diurna runs. It never replaces a file that already exists.
        </p>
        <label class="st-label" for={fieldId}>
          Back up to
        </label>
        <div class="st-input">
          <input
            id={fieldId}
            class="input st-mono"
            type="text"
            spellcheck={false}
            autocomplete="off"
            value={backup().path()}
            onInput={(e) => backup().setPath(e.currentTarget.value)}
            aria-invalid={backup().error() ? "true" : undefined}
            aria-describedby={backup().error() ? errorId : undefined}
          />
          <Button type="submit" variant="primary" disabled={backup().running() || backup().path().trim() === ""}>
            {backup().running() ? "Backing up…" : "Back up now"}
          </Button>
        </div>
        <Show when={backup().error()}>
          {(message) => (
            <p class="st-error" role="alert" id={errorId}>
              {message()}
            </p>
          )}
        </Show>
        <Show when={backup().done()}>
          {(path) => (
            <p class="st-done st-mono" role="status">
              Backed up to {path()}
            </p>
          )}
        </Show>
      </form>
    </section>
  );
}
