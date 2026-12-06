/**
 * The Settings screen: whether it is open, which section and which plugin are
 * selected, and the actions on a plugin row. The plugin list itself is the
 * plugin view's (so a health change from the backend shows up at once); the
 * screen reads it when it opens.
 *
 * @module
 */
import { type Accessor, createEffect, createMemo, createSignal, on } from "solid-js";
import { type Api, type Plugin, type PluginWarning, normalizeError } from "../lib/api";
import type { GridView } from "./gridView";
import type { HideStale } from "./hideStale";
import type { PluginView } from "./plugins";
import type { Todos } from "./todos";
import { type AppLog, createAppLog } from "./appLog";
import { type Backup, createBackup } from "./backup";
import { type PluginLogs, createPluginLogs } from "./pluginLogs";
import { type PluginManage, createPluginManage } from "./pluginManage";
import { type PluginSettings, createPluginSettings } from "./pluginSettings";
import { type ThemeSetting, createThemeSetting } from "./themeSetting";

/** The sections of the Settings nav, in the design's order. */
export const SETTINGS_SECTIONS = [
  { id: "general", label: "General" },
  { id: "calendar", label: "Calendar" },
  { id: "keyboard", label: "Keyboard" },
  { id: "plugins", label: "Plugins" },
  { id: "data", label: "Data and backup" },
] as const;

/** A section of the Settings nav. */
export type SettingsSection = (typeof SETTINGS_SECTIONS)[number]["id"];

/** Everything the Settings screen shows and acts on. */
export interface Settings {
  /** Whether the screen is shown instead of the calendar. */
  open: Accessor<boolean>;
  /** Show the screen (reading the plugin state afresh). */
  show: () => void;
  /** Back to the calendar. */
  hide: () => void;
  /** `,`: open it, or close it when it is open. */
  toggle: () => void;
  /** The section on screen. */
  section: Accessor<SettingsSection>;
  /** Show another section. */
  setSection: (section: SettingsSection) => void;
  /** Plugins that are not built in, in registry order. */
  installed: Accessor<Plugin[]>;
  /** Plugins linked into the app. */
  builtin: Accessor<Plugin[]>;
  /** Installed plugins first, then the built-in ones: the order of the list on screen and of its keys. */
  ordered: Accessor<Plugin[]>;
  /** The plugin whose detail is shown: the chosen one, else the first of the list; `null` without plugins. */
  selected: Accessor<Plugin | null>;
  /** Choose a plugin by id. */
  select: (id: string) => void;
  /** The theme choice (General). */
  theme: ThemeSetting;
  /** The todo preferences (General): the split threshold, which the todo state keeps. */
  todos: Pick<Todos, "threshold" | "thresholdError" | "setThreshold">;
  /** The grid's visible hours (General); the zoom level is changed by its keys and the toolbar buttons. */
  grid: Pick<GridView, "hours" | "setStart" | "setEnd">;
  /** The database location and the backup form (Data and backup). */
  backup: Backup;
  /** The app log block of Data and backup (D120). */
  log: AppLog;
  /** The stored settings of {@link Settings.selected}. */
  pluginSettings: PluginSettings;
  /** Installing, switching off and uninstalling plugins, and the files that did not load. */
  manage: PluginManage;
  /** The plugin logs: the latest lines for the notices, and the open full log. */
  logs: PluginLogs;
  /** Open the full log of a plugin (Full log, View log): selects it and reads the log. */
  viewLog: (id: string) => void;
  /** Read the open plugin's settings again (after an undo). */
  reloadSettings: () => Promise<void>;
  /** Whether a retry is running for this plugin id. */
  retrying: Accessor<string | null>;
  /** The message of the retry that failed, with the id of its plugin. */
  retryError: Accessor<{ plugin: string; message: string } | null>;
  /** "Retry now": let the plugin run again, then read the state. */
  retry: (id: string) => Promise<void>;
  /** The stale ghosts of a plugin, hidden or not. */
  staleGhosts: (id: string) => number;
  /** Whether the stale ghosts of a plugin are hidden. */
  staleHidden: (id: string) => boolean;
  /** The warnings of a plugin's rules about the plugin itself, worst first (its block in the plugin detail). */
  pluginWarnings: (id: string) => PluginWarning[];
  /** "Hide stale proposals" / "Show stale proposals". */
  toggleStale: (id: string) => void;
}

/** Create the Settings state. Call it inside a reactive owner. */
export function createSettings(
  api: Pick<
    Api,
    | "reEnablePlugin"
    | "pluginSettings"
    | "setPluginSetting"
    | "clearPluginSetting"
    | "getTheme"
    | "setTheme"
    | "dataInfo"
    | "backupDb"
    | "getBackupsKept"
    | "setBackupsKept"
    | "getDailyBackupOn"
    | "setDailyBackupOn"
    | "readLogTail"
    | "installPlugin"
    | "uninstallPlugin"
    | "setPluginEnabled"
    | "unloadedPlugins"
    | "pluginLogs"
  >,
  plugins: Pick<PluginView, "state" | "refresh" | "staleGhosts" | "pluginWarnings">,
  hideStale: HideStale,
  todos: Settings["todos"],
  grid: Settings["grid"],
): Settings {
  const [open, setOpen] = createSignal(false);
  const [section, setSection] = createSignal<SettingsSection>("plugins");
  const [chosen, setChosen] = createSignal<string | null>(null);
  const [retrying, setRetrying] = createSignal<string | null>(null);
  const [retryError, setRetryError] = createSignal<{ plugin: string; message: string } | null>(null);

  const list = () => plugins.state().plugins;
  const installed = createMemo(() => list().filter((p) => !p.builtin));
  const builtin = createMemo(() => list().filter((p) => p.builtin));
  const ordered = createMemo(() => [...installed(), ...builtin()]);
  const selected = createMemo(() => ordered().find((p) => p.id === chosen()) ?? ordered()[0] ?? null);
  const pluginSettings = createPluginSettings(api, () => {
    const plugin = open() && section() === "plugins" ? selected() : null;
    return plugin ? { id: plugin.id, version: plugin.version } : null;
  });

  const logs = createPluginLogs(api);
  const manage = createPluginManage(api, {
    refresh: plugins.refresh,
    onInstalled: setChosen,
    onUninstalled: (id) => {
      if (logs.open() === id) logs.hide();
    },
  });
  // The notices show the latest lines of the plugins that are not healthy: read them when the screen opens and when
  // one of those plugins changes (a new failure), and keep the open full log current the same way.
  const troubledPlugins = () => list().filter((p) => p.enabled && p.health.state !== "healthy");
  const troubled = createMemo(() =>
    troubledPlugins()
      .map((p) => `${p.id}\u0000${p.health.consecutive_failures}\u0000${p.health.error ?? ""}`)
      .join("\n"),
  );
  createEffect(
    on([open, troubled], ([isOpen]) => {
      if (!isOpen) return;
      const ids = new Set(troubledPlugins().map((p) => p.id));
      const viewed = logs.open();
      if (viewed !== null) ids.add(viewed);
      if (ids.size > 0) void logs.refresh([...ids]);
    }),
  );

  // The plugins folder loads after the window opens, and the files that did not load are known only then: an update (which
  // the backend always sends once the folder is loaded) while the screen is open reads the list again.
  createEffect(
    on(
      () => plugins.state().revision,
      () => {
        if (open()) void manage.reloadUnloaded();
      },
      { defer: true },
    ),
  );

  const show = () => {
    setOpen(true);
    void plugins.refresh();
    void manage.reloadUnloaded();
  };
  return {
    open,
    show,
    hide: () => setOpen(false),
    toggle: () => (open() ? setOpen(false) : show()),
    section,
    setSection,
    installed,
    builtin,
    ordered,
    selected,
    select: setChosen,
    theme: createThemeSetting(api),
    todos,
    grid,
    backup: createBackup(api),
    log: createAppLog(api),
    pluginSettings,
    manage,
    logs,
    viewLog: (id) => {
      setChosen(id);
      void logs.show(id);
    },
    reloadSettings: () => (open() ? pluginSettings.reload() : Promise.resolve()),
    retrying,
    retryError,
    retry: async (id) => {
      if (retrying() !== null) return;
      setRetrying(id);
      setRetryError(null);
      try {
        await api.reEnablePlugin(id);
        await plugins.refresh();
      } catch (error) {
        setRetryError({ plugin: id, message: normalizeError(error).message });
      } finally {
        setRetrying(null);
      }
    },
    staleGhosts: plugins.staleGhosts,
    pluginWarnings: plugins.pluginWarnings,
    staleHidden: (id) => hideStale.hidden().has(id),
    toggleStale: hideStale.toggle,
  };
}
