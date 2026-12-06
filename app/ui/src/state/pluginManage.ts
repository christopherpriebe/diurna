/**
 * Managing plugins from Settings → Plugins: installing a component from a
 * file, switching plugins off and on, uninstalling, and the list of files in
 * the plugins folder that did not load.
 *
 * Every action goes to the backend and then reads the plugin state again, so
 * what is shown is what the host has. A refusal is kept as a message beside the
 * thing that was tried (`invalid` carries the reason, for example why a file
 * is not a valid plugin).
 *
 * @module
 */
import { type Accessor, createSignal } from "solid-js";
import { type Api, type InstalledPlugin, type UnloadedPlugin, normalizeError } from "../lib/api";

/** Why an action on one plugin failed. */
export interface PluginError {
  /** The plugin the action was for. */
  plugin: string;
  /** The reason, as the backend gave it. */
  message: string;
}

/** What a user can do to the set of plugins. */
export interface PluginManage {
  /** Files of the plugins folder that are not running, with the reason. */
  unloaded: Accessor<UnloadedPlugin[]>;
  /** The plugins folder (where to delete a file), `null` if unknown. */
  folder: Accessor<string | null>;
  /** Read that list again. */
  reloadUnloaded: () => Promise<void>;

  /** Whether the "Install from file" form is open. */
  installOpen: Accessor<boolean>;
  /** Open or close the form. */
  toggleInstall: () => void;
  /** The path typed into the form. */
  path: Accessor<string>;
  /** Type a path. */
  setPath: (path: string) => void;
  /** An install is running. */
  installing: Accessor<boolean>;
  /** Why the last install was refused, else `null`. */
  installError: Accessor<string | null>;
  /** What the last install did (`Installed Sample 0.1.0.`), else `null`. */
  installed: Accessor<string | null>;
  /** Install the file at {@link PluginManage.path}. */
  install: () => Promise<void>;

  /** The plugin whose switch is being flipped. */
  toggling: Accessor<string | null>;
  /** Why the last switch failed, with its plugin. */
  toggleError: Accessor<PluginError | null>;
  /** Switch a plugin on or off. */
  setEnabled: (plugin: string, enabled: boolean) => Promise<void>;

  /** The plugin whose uninstall awaits confirmation. */
  confirming: Accessor<string | null>;
  /** Ask to uninstall a plugin (shows the confirmation). */
  askUninstall: (plugin: string) => void;
  /** Withdraw the request. */
  cancelUninstall: () => void;
  /** An uninstall is running. */
  uninstalling: Accessor<boolean>;
  /** Why the last uninstall failed, with its plugin. */
  uninstallError: Accessor<PluginError | null>;
  /** Uninstall the plugin that is awaiting confirmation. */
  confirmUninstall: () => Promise<void>;
}

/** What the manager tells the screen about. */
export interface ManageHooks {
  /** Read the plugin state again. */
  refresh: () => Promise<void>;
  /** A plugin was installed: show it. */
  onInstalled: (plugin: string) => void;
  /** A plugin was removed. */
  onUninstalled: (plugin: string) => void;
}

/** The sentence about an install's outcome. */
export function installedMessage(result: InstalledPlugin): string {
  const { plugin, replaced } = result;
  return replaced === null
    ? `Installed ${plugin.name} ${plugin.version}.`
    : replaced === plugin.version
      ? `Reinstalled ${plugin.name} ${plugin.version}.`
      : `Replaced ${plugin.name} ${replaced} with ${plugin.version}.`;
}

/** Create the plugin manager. Call it inside a reactive owner. */
export function createPluginManage(
  api: Pick<Api, "installPlugin" | "uninstallPlugin" | "setPluginEnabled" | "unloadedPlugins">,
  hooks: ManageHooks,
): PluginManage {
  const [unloaded, setUnloaded] = createSignal<UnloadedPlugin[]>([]);
  const [folder, setFolder] = createSignal<string | null>(null);
  const [installOpen, setInstallOpen] = createSignal(false);
  const [path, setPath] = createSignal("");
  const [installing, setInstalling] = createSignal(false);
  const [installError, setInstallError] = createSignal<string | null>(null);
  const [installed, setInstalled] = createSignal<string | null>(null);
  const [toggling, setToggling] = createSignal<string | null>(null);
  const [toggleError, setToggleError] = createSignal<PluginError | null>(null);
  const [confirming, setConfirming] = createSignal<string | null>(null);
  const [uninstalling, setUninstalling] = createSignal(false);
  const [uninstallError, setUninstallError] = createSignal<PluginError | null>(null);

  // Every plugin update while the screen is open asks for the list again, and the answers can arrive in any order: only the
  // answer to the latest request is kept, so an old one cannot put back a list an install or an uninstall has since changed.
  let latest = 0;
  const reloadUnloaded = async () => {
    const request = ++latest;
    try {
      const list = await api.unloadedPlugins();
      if (request !== latest) return;
      setUnloaded(list.files);
      setFolder(list.folder);
    } catch {
      // Keep the list held: it changes with installs, uninstalls and the plugins folder finishing its load, and the next of those reads it again.
    }
  };
  return {
    unloaded,
    folder,
    reloadUnloaded,
    installOpen,
    toggleInstall: () => {
      setInstallOpen((open) => !open);
      setInstallError(null);
    },
    path,
    setPath,
    installing,
    installError,
    installed,
    install: async () => {
      const file = path().trim();
      if (installing() || file === "") return;
      setInstalling(true);
      setInstallError(null);
      setInstalled(null);
      try {
        const result = await api.installPlugin(file);
        setInstalled(installedMessage(result));
        setPath("");
        await Promise.all([hooks.refresh(), reloadUnloaded()]);
        hooks.onInstalled(result.plugin.id);
      } catch (e) {
        setInstallError(normalizeError(e).message);
      } finally {
        setInstalling(false);
      }
    },
    toggling,
    toggleError,
    setEnabled: async (plugin, enabled) => {
      if (toggling() !== null) return;
      setToggling(plugin);
      setToggleError(null);
      try {
        await api.setPluginEnabled(plugin, enabled);
        await hooks.refresh();
      } catch (e) {
        setToggleError({ plugin, message: normalizeError(e).message });
      } finally {
        setToggling(null);
      }
    },
    confirming,
    askUninstall: (plugin) => {
      setUninstallError(null);
      setConfirming(plugin);
    },
    cancelUninstall: () => setConfirming(null),
    uninstalling,
    uninstallError,
    confirmUninstall: async () => {
      const plugin = confirming();
      if (plugin === null || uninstalling()) return;
      setUninstalling(true);
      try {
        await api.uninstallPlugin(plugin);
        setConfirming(null);
        await Promise.all([hooks.refresh(), reloadUnloaded()]);
        hooks.onUninstalled(plugin);
      } catch (e) {
        setUninstallError({ plugin, message: normalizeError(e).message });
      } finally {
        setUninstalling(false);
      }
    },
  };
}
