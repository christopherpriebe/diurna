/**
 * The plugin logs the Settings screen shows: the last lines of each plugin
 * that is not healthy (the notice under its row shows the latest three) and
 * the full log of the one plugin whose log is open (Full log, View log).
 *
 * Lines are read from the backend (`plugin_logs`) when asked for; a read that
 * fails keeps the lines held, and the open log says why it could not be read.
 *
 * @module
 */
import { type Accessor, createSignal } from "solid-js";
import { type Api, type LogLine, normalizeError } from "../lib/api";

/** What Settings → Plugins reads of the plugin logs. */
export interface PluginLogs {
  /** The lines last read for a plugin, oldest first; empty until read. */
  lines: (plugin: string) => LogLine[];
  /** The plugin whose full log is open. */
  open: Accessor<string | null>;
  /** Whether the open log is being read. */
  loading: Accessor<boolean>;
  /** Why the open log could not be read, else `null`. */
  error: Accessor<string | null>;
  /** Open the full log of a plugin and read it. */
  show: (plugin: string) => Promise<void>;
  /** Close the full log. */
  hide: () => void;
  /** Read the logs of these plugins again. Failures keep what is held. */
  refresh: (plugins: readonly string[]) => Promise<void>;
}

/** Create the log state. Call it inside a reactive owner. */
export function createPluginLogs(api: Pick<Api, "pluginLogs">): PluginLogs {
  const [held, setHeld] = createSignal<Readonly<Record<string, LogLine[]>>>({});
  const [open, setOpen] = createSignal<string | null>(null);
  const [loading, setLoading] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);

  const read = async (plugin: string) => {
    const lines = await api.pluginLogs(plugin);
    setHeld((all) => ({ ...all, [plugin]: lines }));
  };
  return {
    lines: (plugin) => held()[plugin] ?? [],
    open,
    loading,
    error,
    show: async (plugin) => {
      setOpen(plugin);
      setError(null);
      setLoading(true);
      try {
        await read(plugin);
      } catch (e) {
        if (open() === plugin) setError(normalizeError(e).message);
      } finally {
        if (open() === plugin) setLoading(false);
      }
    },
    hide: () => {
      setOpen(null);
      setError(null);
      setLoading(false);
    },
    refresh: async (plugins) => {
      await Promise.all(
        plugins.map((plugin) =>
          read(plugin).catch(() => {
            // Keep the lines held; the notice falls back to the last error.
          }),
        ),
      );
    },
  };
}
