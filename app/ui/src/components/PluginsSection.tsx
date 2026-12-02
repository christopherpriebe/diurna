import { For, Show } from "solid-js";
import type { Plugin } from "../lib/api";
import type { Settings } from "../state/settings";
import { Button } from "./Button";
import { PluginDetail } from "./PluginDetail";
import { PluginInstall } from "./PluginInstall";
import { PluginNotice } from "./PluginNotice";
import { PluginRow } from "./PluginRow";
import { UnloadedPlugins } from "./UnloadedPlugins";

/** Props for {@link PluginsSection}. */
export interface PluginsSectionProps {
  /** The Settings state. */
  settings: Settings;
}

const ROW_KEYS = ["ArrowDown", "ArrowUp", "Home", "End"];

/** The row the key moves to from row `at` of `count` (↑ and ↓ wrap around), or `null` for a key that does not move. */
function targetRow(key: string, at: number, count: number): number | null {
  switch (key) {
    case "Home":
      return 0;
    case "End":
      return count - 1;
    case "ArrowDown":
      return (at + 1) % count;
    case "ArrowUp":
      return (at - 1 + count) % count;
    default:
      return null;
  }
}

/**
 * Settings → Plugins (screen 2e): the installed plugins, each row followed by
 * a notice when the plugin is on and not healthy, the built-in plugins under
 * their own heading with their call times, the files that did not load with
 * their reason, "Install from file", and the detail of the selected one. The
 * rows are one list for the keyboard: ↑ and ↓ move to the neighbouring plugin
 * and select it, Home and End jump to the ends.
 */
export function PluginsSection(props: PluginsSectionProps) {
  const s = () => props.settings;
  let list: HTMLDivElement | undefined;

  const onKeyDown = (e: KeyboardEvent) => {
    if (!ROW_KEYS.includes(e.key) || e.altKey || e.ctrlKey || e.metaKey) return;
    const rows = [...(list?.querySelectorAll<HTMLButtonElement>("[data-plugin-row]") ?? [])];
    const at = rows.indexOf(document.activeElement as HTMLButtonElement);
    if (at < 0) return;
    const to = targetRow(e.key, at, rows.length);
    const plugin = to === null ? undefined : s().ordered()[to];
    if (to === null || !plugin) return;
    e.preventDefault();
    s().select(plugin.id);
    rows[to]?.focus();
  };

  /** One plugin: its row and, when it is not healthy, the notice under it. */
  const item = (plugin: Plugin) => (
    <li class="st-item">
      <PluginRow
        plugin={plugin}
        selected={s().selected()?.id === plugin.id}
        onSelect={() => s().select(plugin.id)}
        onToggle={(enabled) => void s().manage.setEnabled(plugin.id, enabled)}
        toggleBusy={s().manage.toggling() !== null}
      />
      <Show when={s().manage.toggleError()?.plugin === plugin.id}>
        <p class="st-error st-row-error" role="alert">
          Could not switch {plugin.name} {plugin.enabled ? "off" : "on"}: {s().manage.toggleError()?.message}
        </p>
      </Show>
      <Show when={plugin.enabled && plugin.health.state !== "healthy"}>
        <PluginNotice
          plugin={plugin}
          log={s().logs.lines(plugin.id)}
          onViewLog={() => s().viewLog(plugin.id)}
          staleCount={s().staleGhosts(plugin.id)}
          staleHidden={s().staleHidden(plugin.id)}
          retrying={s().retrying() === plugin.id}
          retryError={s().retryError()?.plugin === plugin.id ? (s().retryError()?.message ?? null) : null}
          onRetry={() => void s().retry(plugin.id)}
          onToggleStale={() => s().toggleStale(plugin.id)}
        />
      </Show>
    </li>
  );

  return (
    <div class="st-plugins">
      <div class="st-plugins-main">
        <div class="st-head-row">
          <header class="st-head">
            <h2 class="st-title">Plugins</h2>
            <p class="st-lead">
              Plugins add item types, planners, rules and stats. They run sandboxed and only ever propose changes to your calendar.
            </p>
          </header>
          <div class="st-head-actions">
            <Button variant="primary" size="sm" aria-expanded={s().manage.installOpen()} onClick={s().manage.toggleInstall}>
              Install from file…
            </Button>
          </div>
        </div>
        <PluginInstall manage={s().manage} />
        {/* The arrow keys move between the rows; the rows are buttons, so this is a keyboard enhancement, not a widget role. */}
        <div class="st-lists" ref={list} onKeyDown={onKeyDown}>
          <Show when={s().installed().length > 0}>
            <ul class="st-list" aria-label="Installed plugins">
              <For each={s().installed()}>{item}</For>
            </ul>
          </Show>
          <section class="st-builtin" aria-labelledby="st-builtin-heading">
            <h3 class="st-eyebrow" id="st-builtin-heading">
              Built in
            </h3>
            <ul class="st-list" aria-label="Built-in plugins">
              <For each={s().builtin()}>{item}</For>
            </ul>
          </section>
          <Show when={s().manage.unloaded().length > 0}>
            <UnloadedPlugins files={s().manage.unloaded()} folder={s().manage.folder()} />
          </Show>
        </div>
      </div>
      <Show when={s().selected()}>
        {(plugin) => (
          <PluginDetail
            plugin={plugin()}
            warnings={s().pluginWarnings(plugin().id)}
            settings={s().pluginSettings}
            manage={s().manage}
            logs={s().logs}
            onViewLog={() => s().viewLog(plugin().id)}
          />
        )}
      </Show>
    </div>
  );
}
