import { Show, createUniqueId, onMount } from "solid-js";
import type { ThemeMode } from "../lib/theme";
import type { Settings } from "../state/settings";
import { Segmented } from "./Segmented";
import { SplitThresholdRow } from "./SplitThresholdRow";
import { VisibleHoursRows } from "./VisibleHoursRows";

/** Props for {@link GeneralSection}. */
export interface GeneralSectionProps {
  /** The Settings state. */
  settings: Settings;
}

/** The theme choices in display order. */
const THEMES: { value: ThemeMode; label: string }[] = [
  { value: "light", label: "Light" },
  { value: "dark", label: "Dark" },
  { value: "system", label: "System" },
];

/**
 * Settings → General: the theme (light, dark, or follow the system), the hours
 * the calendar grid draws ("Day starts at" / "Day ends at", see
 * {@link VisibleHoursRows}) and the todo preferences ("Split todos longer than", see {@link SplitThresholdRow}).
 * A theme choice applies at once and is saved in the backend, which applies it
 * before the first paint of the next start. When saving fails the choice stays
 * for this session and the message says so.
 */
export function GeneralSection(props: GeneralSectionProps) {
  const theme = () => props.settings.theme;
  const hintId = createUniqueId();
  onMount(() => void theme().load());
  return (
    <section class="st-page" aria-labelledby="st-general-title">
      <header class="st-head">
        <h2 class="st-title" id="st-general-title">
          General
        </h2>
        <p class="st-lead">How Diurna looks and behaves.</p>
      </header>
      <ul class="st-list">
        <li class="st-pref">
          <div class="st-pref-text">
            <span class="st-label">Theme</span>
            <span class="st-hint" id={hintId}>
              System follows the light or dark setting of your computer.
            </span>
          </div>
          <Segmented options={THEMES} value={theme().mode()} onChange={(mode) => void theme().choose(mode)} aria-label="Theme" aria-describedby={hintId} />
        </li>
      </ul>
      <section class="st-block" aria-labelledby="st-general-grid">
        <h3 class="st-eyebrow" id="st-general-grid">
          Calendar grid
        </h3>
        <ul class="st-list">
          <VisibleHoursRows grid={props.settings.grid} />
        </ul>
      </section>
      <section class="st-block" aria-labelledby="st-general-todos">
        <h3 class="st-eyebrow" id="st-general-todos">
          Todos
        </h3>
        <ul class="st-list">
          <SplitThresholdRow todos={props.settings.todos} />
        </ul>
      </section>
      <Show when={theme().error()}>
        {(message) => (
          <p class="st-error" role="alert">
            {message()}
          </p>
        )}
      </Show>
    </section>
  );
}
