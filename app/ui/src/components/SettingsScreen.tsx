import { For, Match, Show, Switch, onMount } from "solid-js";
import type { Plugin } from "../lib/api";
import { APP_VERSION } from "../lib/appVersion";
import { unhealthyCount } from "../lib/pluginStatus";
import { SETTINGS_SECTIONS, type Settings } from "../state/settings";
import type { ShortcutPrefs } from "../state/shortcutPrefs";
import { DataSection } from "./DataSection";
import { GeneralSection } from "./GeneralSection";
import { KeyboardSection } from "./KeyboardSection";
import { PluginsSection } from "./PluginsSection";

/**
 * The plugin API version the host speaks (major.minor of the SDK's
 * `CONTRACT_VERSION`, the version of the WIT package). The Rust test
 * `ui_version_line_names_the_sdk_contract_version` fails if this drifts.
 */
export const PLUGIN_API_VERSION = "0.2";

/**
 * The version line at the foot of the nav (screen 2e): the app version as
 * major.minor (the nav is narrow), then the plugin API version.
 */
export function versionLine(appVersion: string, pluginApi: string = PLUGIN_API_VERSION): string {
  return `Diurna ${appVersion.split(".").slice(0, 2).join(".")} · plugin API ${pluginApi}`;
}

/** The version line of this build, from `package.json` through {@link APP_VERSION}. */
export const VERSION_LINE = versionLine(APP_VERSION);

/** Props for {@link SettingsScreen}. */
export interface SettingsScreenProps {
  /** The Settings state. */
  settings: Settings;
  /** The plugins, to flag an unhealthy one on the nav. */
  plugins: readonly Pick<Plugin, "health" | "enabled">[];
  /** The keyboard preference of Settings → Keyboard. */
  shortcuts: Pick<ShortcutPrefs, "singleKeys" | "setSingleKeys">;
}

/**
 * The Settings screen (2e): the section nav on the left with the version line
 * at its foot, the section on the right. General, Keyboard, Plugins and Data
 * and backup are built; Calendar keeps its place in the nav and says so (no
 * calendar setting exists yet). A red dot on Plugins flags an unhealthy plugin.
 * It is a layer over the calendar and takes focus when it opens. Escape or
 * "Back to calendar" returns to the calendar.
 */
export function SettingsScreen(props: SettingsScreenProps) {
  const s = () => props.settings;
  const attention = () => unhealthyCount(props.plugins);
  let nav: HTMLElement | undefined;
  // Focus starts on the current section, so the keyboard is in the screen that opened.
  onMount(() => nav?.querySelector<HTMLElement>("[aria-current=page]")?.focus());
  return (
    <div class="settings">
      <nav class="st-nav" aria-label="Settings sections" ref={nav}>
        <h1 class="st-nav-title">Settings</h1>
        <For each={SETTINGS_SECTIONS}>
          {(section) => (
            <button
              type="button"
              class="st-nav-item"
              classList={{ "is-current": s().section() === section.id }}
              aria-current={s().section() === section.id ? "page" : undefined}
              onClick={() => s().setSection(section.id)}
            >
              <span>{section.label}</span>
              <Show when={section.id === "plugins" && attention() > 0}>
                <span class="st-dot" role="img" aria-label={`${attention()} plugin${attention() === 1 ? "" : "s"} need attention`} />
              </Show>
            </button>
          )}
        </For>
        <button type="button" class="st-nav-item st-back" onClick={s().hide}>
          ← Back to calendar
        </button>
        <div class="st-version st-mono">{VERSION_LINE}</div>
      </nav>
      <main class="st-main">
        <Switch
          fallback={
            <div class="st-head">
              <h2 class="st-title">{SETTINGS_SECTIONS.find((x) => x.id === s().section())?.label}</h2>
              <p class="st-lead">Coming in a later update.</p>
            </div>
          }
        >
          <Match when={s().section() === "general"}>
            <GeneralSection settings={s()} />
          </Match>
          <Match when={s().section() === "keyboard"}>
            <KeyboardSection shortcuts={props.shortcuts} />
          </Match>
          <Match when={s().section() === "plugins"}>
            <PluginsSection settings={s()} />
          </Match>
          <Match when={s().section() === "data"}>
            <DataSection settings={s()} />
          </Match>
        </Switch>
      </main>
    </div>
  );
}
