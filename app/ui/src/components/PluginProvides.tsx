import { For, Show } from "solid-js";
import { ALL_TYPES, type FieldDef, type Plugin } from "../lib/api";
import { hookNames } from "../lib/pluginStatus";

const fieldKeys = (fields: readonly FieldDef[]) => fields.map((f) => f.key).join(", ");

/** Props for {@link PluginProvides}. */
export interface PluginProvidesProps {
  /** The plugin. */
  plugin: Plugin;
}

/** What the plugin provides (item types and extensions with their fields), the hooks it declares (what it does besides adding item types), what it reads and the permissions it requests (the host grants none yet, so they are labelled "requested, not granted"). */
export function PluginProvides(props: PluginProvidesProps) {
  const manifest = () => props.plugin.provides;
  /** The item types its history request reads, then the collections of other plugins it reads. */
  const reads = () => [...props.plugin.reads, ...props.plugin.reads_collections];
  return (
    <section class="st-block" aria-label="Provides">
      <h3 class="st-eyebrow">Provides</h3>
      <dl class="st-facts">
        <For each={manifest().item_types}>
          {(type) => (
            <>
              <dt>Item type</dt>
              <dd>
                <span class="st-mono">{type.id}</span>
                {type.fields.length > 0 && ` · ${fieldKeys(type.fields)}`}
              </dd>
            </>
          )}
        </For>
        <For each={manifest().extensions}>
          {(extension) => (
            <>
              <dt>Extension</dt>
              <dd>
                <span class="st-mono">{extension.id}</span>
                {` · on ${extension.applies_to.includes(ALL_TYPES) ? "every type" : extension.applies_to.join(", ")}`}
                {extension.fields.length > 0 && ` · ${fieldKeys(extension.fields)}`}
              </dd>
            </>
          )}
        </For>
        <For each={manifest().collections}>
          {(collection) => (
            <>
              <dt>Collection</dt>
              <dd>
                <span class="st-mono">{collection.id}</span>
                {collection.fields.length > 0 && ` · ${fieldKeys(collection.fields)}`}
              </dd>
            </>
          )}
        </For>
        <Show when={manifest().item_types.length + manifest().extensions.length + manifest().collections.length === 0}>
          <dt>Item type</dt>
          <dd>None</dd>
        </Show>
        <dt>Hooks</dt>
        <dd>
          <Show when={hookNames(props.plugin.hooks).length > 0} fallback="No hooks">
            {hookNames(props.plugin.hooks).join(" · ")}
          </Show>
        </dd>
        <dt>Reads</dt>
        <dd>
          <Show when={reads().length > 0} fallback="Nothing">
            <span class="st-mono">{reads().join(", ")}</span>
          </Show>
        </dd>
        <dt>Permissions</dt>
        <dd>
          <Show when={props.plugin.permissions.length > 0} fallback="None">
            <span class="st-mono">{props.plugin.permissions.join(", ")}</span>
            {" · requested, not granted"}
          </Show>
        </dd>
      </dl>
    </section>
  );
}
