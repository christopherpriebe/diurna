import { Show, createEffect, createSignal, createUniqueId, onMount } from "solid-js";
import { BACKUPS_KEPT_RANGE } from "../state/backup";
import type { Settings } from "../state/settings";
import { AppLogBlock } from "./AppLogBlock";
import { Button } from "./Button";
import { Switch } from "./Switch";

/** Props for {@link DataSection}. */
export interface DataSectionProps {
  /** The Settings state. */
  settings: Settings;
}

/** The ids of the hints that apply, space separated, or no attribute when none does. */
function describedBy(...ids: (string | false | null)[]): string | undefined {
  const present = ids.filter((id): id is string => Boolean(id));
  return present.length > 0 ? present.join(" ") : undefined;
}

/**
 * Settings → Data and backup: where the database file is, and "Back up now",
 * which writes a copy of the whole database to the path in the field. The
 * field starts with a dated path in a `backups` folder next to the database;
 * the backend creates the folder, and refuses a relative path and a file that
 * already exists, which is written under the field. A finished backup says
 * where it went. Below it, the number of daily backups kept (Diurna makes one
 * a day; a new number applies from the next one). That form is not validated
 * by the browser, so that a number outside 1 to 60 gets the app's own message
 * (the same one for a blank or fractional number) instead of a native bubble.
 * Above that field the switch "Daily backup" (D119): off, there is no daily
 * backup and nothing is deleted, so the number is disabled, with the reason
 * under it. The last block is the app's log (D120, {@link AppLogBlock}).
 */
export function DataSection(props: DataSectionProps) {
  const backup = () => props.settings.backup;
  const fieldId = createUniqueId();
  const errorId = `${fieldId}-error`;
  const keptId = `${fieldId}-kept`;
  const keptErrorId = `${keptId}-error`;
  const dailyHintId = `${keptId}-daily-hint`;
  const dailyErrorId = `${keptId}-daily-error`;
  const offId = `${keptId}-off`;
  const [keptText, setKeptText] = createSignal(String(backup().kept()));
  // The field follows the saved number while nothing was typed in it: the number may be read after the section opens, and must not
  // replace what is being typed.
  let edited = false;
  createEffect(() => {
    const saved = String(backup().kept());
    if (!edited) setKeptText(saved);
  });
  onMount(() => void backup().load());
  const onSubmit = (e: SubmitEvent) => {
    e.preventDefault();
    void backup().run();
  };
  const onSaveKept = async (e: SubmitEvent) => {
    e.preventDefault();
    const typed = keptText().trim();
    // `Number("")` is 0 and `Number("2.5")` is not whole: both are refused by `saveKept`.
    if (await backup().saveKept(/^\d+$/.test(typed) ? Number(typed) : Number.NaN)) {
      // Saved: the field shows the number as saved ("03" as 3) and follows it again.
      edited = false;
      setKeptText(String(backup().kept()));
    }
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
      <form class="st-block" aria-label="Daily backups" onSubmit={onSaveKept} noValidate>
        <h3 class="st-eyebrow">Daily backups</h3>
        <p class="st-note">
          Diurna makes one backup a day, in the backups folder next to the database, and keeps the newest few. A new
          number applies from the next daily backup; nothing is deleted before then.
        </p>
        <div class="st-pref st-pref-flush">
          <div class="st-pref-text">
            <span class="st-label" aria-hidden="true">
              Daily backup
            </span>
            <span class="st-hint" id={dailyHintId}>
              Copies the whole database into the backups folder once a day, the first time Diurna runs that day.
            </span>
          </div>
          <Switch
            label="Daily backup"
            aria-describedby={dailyHintId}
            checked={backup().dailyOn()}
            onChange={(on) => void backup().setDailyOn(on)}
          />
        </div>
        <Show when={backup().dailyError()}>
          {(message) => (
            <p class="st-error" role="alert" id={dailyErrorId}>
              {message()}
            </p>
          )}
        </Show>
        <label class="st-label" for={keptId}>
          Daily backups to keep
        </label>
        <div class="st-input">
          <span class="st-input-fixed">
            <input
              id={keptId}
              class="input"
              type="number"
              inputMode="numeric"
              min={BACKUPS_KEPT_RANGE.min}
              max={BACKUPS_KEPT_RANGE.max}
              step="1"
              value={keptText()}
              onInput={(e) => {
                edited = true;
                setKeptText(e.currentTarget.value);
              }}
              disabled={!backup().dailyOn()}
              aria-invalid={backup().keptError() ? "true" : undefined}
              aria-describedby={describedBy(!backup().dailyOn() && offId, backup().keptError() && keptErrorId)}
            />
          </span>
          <Button type="submit" disabled={!backup().dailyOn()}>
            Save
          </Button>
        </div>
        <Show when={!backup().dailyOn()}>
          <p class="st-hint" id={offId}>
            The daily backup is off
          </p>
        </Show>
        <Show when={backup().keptError()}>
          {(message) => (
            <p class="st-error" role="alert" id={keptErrorId}>
              {message()}
            </p>
          )}
        </Show>
        <Show when={backup().keptSaved()}>
          {(count) => (
            <p class="st-done" role="status">
              Saved. The next daily backup keeps {count() === 1 ? "only the last one" : `the last ${count()}`}.
            </p>
          )}
        </Show>
      </form>
      <AppLogBlock settings={props.settings} />
    </section>
  );
}
