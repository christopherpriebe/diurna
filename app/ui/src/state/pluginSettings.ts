/**
 * The stored settings of the plugin selected in Settings → Plugins: loaded
 * when the selection changes, written one setting at a time and reset to the
 * default its manifest declares. The backend checks every write against the
 * manifest (and the plugin's own validator); its `invalid` message, with the
 * row and column of each problem for a table, is handed back to the form to
 * show beside the setting.
 *
 * @module
 */
import { type Accessor, createEffect, createMemo, createSignal, on, onCleanup } from "solid-js";
import { type Api, type Field, type FieldValue, type Problem, normalizeError } from "../lib/api";

/** What came of writing a setting: it was stored, or refused (or failed) with a message and, for a table, its problems. */
export type SettingWrite = { ok: true } | { invalid: string; problems?: readonly Problem[] };

/** The settings of one plugin. */
export interface PluginSettings {
  /** The stored value of a setting; `null` if it was never set (the plugin applies its default). */
  valueOf: (key: string) => FieldValue | null;
  /** Whether the settings are being loaded. */
  loading: Accessor<boolean>;
  /** Why the settings could not be loaded, else `null`. */
  loadError: Accessor<string | null>;
  /** Read the stored values again (after an undo, which may have reverted a write). Keeps what is shown when the read fails. */
  reload: () => Promise<void>;
  /**
   * Write a setting. Resolves to `ok`, or to the message of a refused or failed
   * write (with the problems the backend named, for a table); the stored value
   * follows only a write that succeeded.
   */
  write: (key: string, value: FieldValue) => Promise<SettingWrite>;
  /**
   * Reset a setting to the default its manifest declares (the stored value is
   * removed). Resolves to the message of a failed reset, else `null`; the
   * stored value goes only when it succeeded.
   */
  reset: (key: string) => Promise<string | null>;
}

/** The plugin whose settings are shown: its id and version (a new version may declare its settings differently). */
export interface SettingsTarget {
  id: string;
  version: string;
}

/** Load the settings of the plugin `plugin()` names (none for `null`) and write them. Call it inside a reactive owner. */
export function createPluginSettings(
  api: Pick<Api, "pluginSettings" | "setPluginSetting" | "clearPluginSetting">,
  target: Accessor<SettingsTarget | null>,
): PluginSettings {
  const [fields, setFields] = createSignal<readonly Field[]>([]);
  const [loading, setLoading] = createSignal(false);
  const [loadError, setLoadError] = createSignal<string | null>(null);
  let current = 0;
  let alive = true;
  onCleanup(() => {
    alive = false;
  });

  /** Read the settings of `id` and show them, unless the selection moved on meanwhile. */
  const read = async (id: string, ticket: number, clear: boolean): Promise<void> => {
    if (clear) setLoading(true);
    try {
      const loaded = await api.pluginSettings(id);
      if (alive && ticket === current) setFields(loaded);
    } catch (error) {
      if (alive && ticket === current && clear) setLoadError(normalizeError(error).message);
    } finally {
      if (alive && ticket === current && clear) setLoading(false);
    }
  };

  // The selected plugin object is replaced by every plugin update; only another plugin, or another version of it, is a new selection (a re-read would blank what is on screen).
  const selected = createMemo(target, undefined, { equals: (a, b) => a?.id === b?.id && a?.version === b?.version });
  const plugin = () => selected()?.id ?? null;
  createEffect(
    on(selected, (chosen) => {
      const id = chosen?.id ?? null;
      const ticket = ++current;
      setFields([]);
      setLoadError(null);
      if (id !== null) void read(id, ticket, true);
    }),
  );

  return {
    valueOf: (key) => fields().find((f) => f.key === key)?.value ?? null,
    loading,
    loadError,
    reload: async () => {
      const id = plugin();
      if (id !== null) await read(id, current, false);
    },
    write: async (key, value) => {
      const id = plugin();
      if (id === null) return { invalid: "No plugin is selected." };
      try {
        await api.setPluginSetting(id, key, value);
      } catch (error) {
        const e = normalizeError(error);
        return e.code === "invalid" ? { invalid: e.message, problems: e.problems } : { invalid: `Could not save: ${e.message}` };
      }
      // The user may have moved to another plugin while the write ran.
      if (alive && plugin() === id) setFields((held) => [...held.filter((f) => f.key !== key), { key, value }]);
      return { ok: true };
    },
    reset: async (key) => {
      const id = plugin();
      if (id === null) return "No plugin is selected.";
      try {
        await api.clearPluginSetting(id, key);
      } catch (error) {
        return `Could not reset: ${normalizeError(error).message}`;
      }
      if (alive && plugin() === id) setFields((held) => held.filter((f) => f.key !== key));
      return null;
    },
  };
}
