import { For, Show, createEffect, createUniqueId, on } from "solid-js";
import type { Plugin, PluginWarning } from "../lib/api";
import { callTime } from "../lib/pluginStatus";
import type { PluginLogs } from "../state/pluginLogs";
import type { PluginManage } from "../state/pluginManage";
import type { PluginSettings } from "../state/pluginSettings";
import { Badge } from "./Badge";
import { Button } from "./Button";
import { ByKey } from "./ByKey";
import { CollectionEditor } from "./CollectionEditor";
import { PluginLog } from "./PluginLog";
import { PluginProvides } from "./PluginProvides";
import { SettingControl } from "./SettingControl";
import { UnavailableButton } from "./UnavailableButton";
import { UninstallConfirm } from "./UninstallConfirm";

/** Props for {@link PluginDetail}. */
export interface PluginDetailProps {
  /** The selected plugin. */
  plugin: Plugin;
  /** The warnings its rules raise about the plugin itself, worst first. */
  warnings: readonly PluginWarning[];
  /** Its stored settings. */
  settings: PluginSettings;
  /** Switching off and uninstalling. */
  manage: PluginManage;
  /** Its log. */
  logs: PluginLogs;
  /** "View log": open the full log. */
  onViewLog: () => void;
}

/**
 * The right-hand panel of Settings → Plugins (screen 2e) for the selected
 * plugin: the warnings its rules raise about the plugin itself (if any), a
 * form generated from the settings its manifest declares, an editor for each
 * collection it owns ({@link CollectionEditor}), then what
 * it provides (item types, extensions and collections with their fields), what it reads,
 * its permissions and its last call. (The switch that turns a plugin off is on
 * its row in the list.) View log opens its full log; Uninstall
 * asks for confirmation first and removes the plugin and its file, leaving the
 * data it stored. Built-in plugins are never removable, so their Uninstall is
 * disabled with the reason beside it.
 */
export function PluginDetail(props: PluginDetailProps) {
  const uninstallNoteId = createUniqueId();
  let trigger: HTMLButtonElement | undefined;
  let confirmButton: HTMLButtonElement | undefined;
  const asking = () => props.manage.confirming() === props.plugin.id;
  // The question takes the focus; closing it without an answer gives the focus back to the button that asked.
  createEffect(
    on(
      asking,
      (now, was) => {
        if (now) confirmButton?.focus();
        else if (was) trigger?.focus();
      },
      { defer: true },
    ),
  );
  const manifest = () => props.plugin.provides;
  const health = () => props.plugin.health;
  return (
    <aside class="st-detail" aria-label={`${props.plugin.name} details`}>
      <div class="st-detail-head">
        <h2 class="st-detail-title">{props.plugin.name}</h2>
        <span class="st-mono st-muted">
          {props.plugin.id} {props.plugin.version}
        </span>
        <Show when={!props.plugin.enabled}>
          <Badge>Off</Badge>
        </Show>
        <Show when={!props.plugin.enabled && manifest().item_types.length > 0}>
          <p class="st-note">While it is off its item types stay available and your items stay on the calendar; it adds no proposals, warnings or stats.</p>
        </Show>
      </div>
      <Show when={props.warnings.length > 0}>
        <ul class="st-warnings" aria-label={`Warnings about ${props.plugin.name}`}>
          <For each={props.warnings}>
            {(warning) => (
              <li
                class={`st-warning st-warning--${warning.severity}`}
                data-stale={warning.stale ? "true" : undefined}
                title={warning.stale ? "Last known: the plugin could not check again" : undefined}
              >
                {warning.message}
              </li>
            )}
          </For>
        </ul>
      </Show>
      <Show when={manifest().settings.length > 0}>
        <section class="st-block" aria-label="Settings">
          <h3 class="st-eyebrow">Settings</h3>
          <Show when={props.settings.loadError()}>
            {(message) => (
              <p class="st-error" role="alert">
                Could not load the settings: {message()}
              </p>
            )}
          </Show>
          <div class="st-form" aria-busy={props.settings.loading()}>
            {/* By the setting's own key, folded with the plugin and its version, never by position: every plugin update brings fresh definitions, and a setting being edited (a table's unsaved rows, typed text) must survive it, on its own setting. A new version of the plugin may declare the setting differently, so it builds fresh controls. */}
            <ByKey items={manifest().settings} key={(def) => `${props.plugin.id}@${props.plugin.version}\u0000${def.key}`}>
              {(def) => (
                <SettingControl
                  plugin={props.plugin.id}
                  def={def()}
                  value={props.settings.valueOf(def().key)}
                  onWrite={(value) => props.settings.write(def().key, value)}
                  onReset={() => props.settings.reset(def().key)}
                />
              )}
            </ByKey>
          </div>
        </section>
      </Show>
      {/* By collection id, folded with the version like the settings: a form being edited survives plugin updates. */}
      <ByKey items={manifest().collections} key={(c) => `${props.plugin.id}@${props.plugin.version}\u0000${c.id}`}>
        {(def) => <CollectionEditor def={def()} />}
      </ByKey>
      <PluginProvides plugin={props.plugin} />
      <section class="st-block" aria-label="Last run">
        <h3 class="st-eyebrow">Last run</h3>
        <p class="st-mono st-muted">
          {props.plugin.call_micros === null ? "Not called yet" : `Latest call ${callTime(props.plugin.call_micros)}`}
          {health().state !== "healthy" && ` · ${health().state}`}
          {health().error && ` · ${health().error}`}
        </p>
      </section>
      <Show when={props.logs.open() === props.plugin.id}>
        <PluginLog plugin={props.plugin} logs={props.logs} />
      </Show>
      <div class="st-detail-foot">
        <div class="st-detail-actions">
          <Button size="sm" aria-expanded={props.logs.open() === props.plugin.id} onClick={props.onViewLog}>
            View log
          </Button>
          <Show
            when={!props.plugin.builtin}
            fallback={
              <UnavailableButton noteId={uninstallNoteId} variant="danger">
                Uninstall
              </UnavailableButton>
            }
          >
            <Button ref={(el) => (trigger = el)} size="sm" variant="danger" onClick={() => props.manage.askUninstall(props.plugin.id)}>
              Uninstall
            </Button>
          </Show>
        </div>
        <Show when={props.plugin.builtin}>
          <p class="st-note" id={uninstallNoteId}>
            Uninstall: built-in plugins can't be uninstalled.
          </p>
        </Show>
        <Show when={asking()}>
          <UninstallConfirm plugin={props.plugin} manage={props.manage} confirmRef={(el) => (confirmButton = el)} />
        </Show>
        <Show when={props.manage.uninstallError()?.plugin === props.plugin.id}>
          <p class="st-error" role="alert">
            Could not uninstall: {props.manage.uninstallError()?.message}
          </p>
        </Show>
      </div>
    </aside>
  );
}
