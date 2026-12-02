/**
 * The presets of the `core-overhead` plugin as the detail panel uses them: read
 * from the plugin's `presets` setting (a rows value; anything else offers
 * none) and saved back as rows through `setPluginSetting`, which runs the
 * plugin's validator and refuses what it does not accept. A save reads the
 * setting again first, so it adds to what is stored now.
 *
 * @module
 */
import { type Accessor, createSignal } from "solid-js";
import { type Api, type Segment, normalizeError } from "../lib/api";
import { OVERHEAD_PLUGIN, PRESETS_KEY, type Preset, presetsFromSettings, presetName, presetsProblem, presetsValue, upsertPreset } from "../lib/presets";

/** The overhead presets and the ways to read and save them. */
export interface Presets {
  /** The presets stored, in the order they were saved. */
  list: Accessor<Preset[]>;
  /** Read the setting again (the panel does so whenever it loads, which includes after an undo). Never rejects. */
  refresh: () => Promise<void>;
  /**
   * Save the chain as the preset `name`, normalised by `presetName` in `lib/presets` (an existing
   * preset of that name is replaced in its place). Resolves to the reason it was refused (no name, too
   * many presets, the backend's `invalid`), else `null`.
   */
  save: (name: string, before: readonly Segment[], after: readonly Segment[]) => Promise<string | null>;
}

/** Create the presets over `api`. */
export function createPresets(api: Api): Presets {
  const [list, setList] = createSignal<Preset[]>([]);
  let reads = 0;
  const refresh = async () => {
    const read = ++reads;
    try {
      const settings = await api.pluginSettings(OVERHEAD_PLUGIN);
      if (read === reads) setList(presetsFromSettings(settings));
    } catch {
      // No overhead plugin (or it cannot answer): no presets are offered.
      if (read === reads) setList([]);
    }
  };
  const save = async (name: string, before: readonly Segment[], after: readonly Segment[]) => {
    const trimmed = presetName(name);
    if (trimmed === "") return "Name the preset.";
    // Read the setting again so a preset saved elsewhere meanwhile is not overwritten; if it cannot be read, nothing is written.
    let stored: Preset[];
    try {
      const settings = await api.pluginSettings(OVERHEAD_PLUGIN);
      stored = presetsFromSettings(settings);
    } catch (e) {
      return `The saved presets could not be read, so nothing was saved: ${normalizeError(e).message}`;
    }
    const next = upsertPreset(stored, { name: trimmed, before: [...before], after: [...after] });
    const problem = presetsProblem(next);
    if (problem) return problem;
    try {
      await api.setPluginSetting(OVERHEAD_PLUGIN, PRESETS_KEY, presetsValue(next));
    } catch (e) {
      return normalizeError(e).message;
    }
    await refresh();
    return null;
  };
  return { list, refresh, save };
}
