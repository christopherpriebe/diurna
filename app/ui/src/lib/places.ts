/**
 * The places the search palette can go to (D115, design 2d's "Go to" group):
 * the Settings sections, Today and the three views, and one for each plugin's
 * settings ({@link pluginPlaces}, from the plugin list). A query
 * finds a place by the start of a word of its label (or of a synonym), and
 * each place shows the key caps of its shortcut, taken from the shortcut list
 * so they cannot drift from the keys the app listens to.
 *
 * @module
 */
import type { Plugin } from "./api";
import { type DateString, formatDayTitle } from "./dates";
import { MIN_QUERY_CHARS, words } from "./paletteCommands";
import { shortcutGroups } from "./shortcutList";
import type { ShortcutAction } from "./shortcuts";
import type { ViewMode } from "./view";

/** The sections of Settings a place can open; the ids of the Settings nav. */
export type SettingsPlaceSection = "general" | "calendar" | "keyboard" | "plugins" | "data";

/** What choosing a place does. */
export type PlaceTarget =
  | { kind: "settings"; section: SettingsPlaceSection }
  | { kind: "today" }
  | { kind: "view"; mode: ViewMode }
  /** Settings → Plugins with the detail of this plugin open. */
  | { kind: "plugin"; id: string };

/** One place of the "Go to" group. */
export interface Place {
  /** What the row says (the section's name and "settings", or the view's). */
  label: string;
  /** Other words that find it ("shortcuts" for the keyboard section). */
  synonyms: readonly string[];
  /** What choosing it does. */
  target: PlaceTarget;
  /** The shortcut whose key caps the row shows; none for a plugin's place. */
  shortcut?: ShortcutAction;
}

/** The places, in the order the rows are listed. */
export const PLACES: readonly Place[] = [
  { label: "Today", synonyms: ["now"], target: { kind: "today" }, shortcut: "today" },
  { label: "Day view", synonyms: [], target: { kind: "view", mode: "day" }, shortcut: "day" },
  { label: "Week view", synonyms: [], target: { kind: "view", mode: "week" }, shortcut: "week" },
  { label: "Month view", synonyms: [], target: { kind: "view", mode: "month" }, shortcut: "month" },
  { label: "General settings", synonyms: ["preferences", "options"], target: { kind: "settings", section: "general" }, shortcut: "settings" },
  { label: "Calendar settings", synonyms: [], target: { kind: "settings", section: "calendar" }, shortcut: "settings" },
  { label: "Keyboard settings", synonyms: ["shortcuts", "keys"], target: { kind: "settings", section: "keyboard" }, shortcut: "settings" },
  { label: "Plugins settings", synonyms: ["extensions"], target: { kind: "settings", section: "plugins" }, shortcut: "settings" },
  { label: "Data and backup settings", synonyms: ["export", "database"], target: { kind: "settings", section: "data" }, shortcut: "settings" },
];

/** One place per plugin, installed or built in, switched on or off: "<name> settings", found also by its id. */
export function pluginPlaces(plugins: readonly Pick<Plugin, "id" | "name">[]): Place[] {
  return plugins.map((plugin) => ({
    label: `${plugin.name} settings`,
    synonyms: [plugin.id],
    target: { kind: "plugin", id: plugin.id },
  }));
}

/** What identifies a place among the rows: its target, since two plugins may share a name with each other or with a section. */
export function placeKey(place: Place): string {
  const t = place.target;
  switch (t.kind) {
    case "settings":
      return `settings:${t.section}`;
    case "plugin":
      return `plugin:${t.id}`;
    case "view":
      return `view:${t.mode}`;
    case "today":
      return "today";
  }
}

/** Whether `word` starts a word of `text` (lower case): "plug" starts "plugins settings", "ugins" does not. A whole id such as "geometry-dash" counts, though its hyphen splits it. */
const startsAWord = (text: string, word: string): boolean =>
  text.startsWith(word) || text.split(/[^\p{L}\p{N}]+/u).some((piece) => piece.startsWith(word));

/**
 * The places `query` finds: every word of the query must start a word of the
 * label or of one synonym (case does not matter). Like the plugin commands, a
 * query of fewer than two characters finds nothing, so that Enter on a typed
 * letter does not mean a place. An empty query finds none. The fixed places
 * come first, then `extra` (the plugins' places), each in its own order.
 */
export function matchPlaces(query: string, extra: readonly Place[] = []): Place[] {
  const wanted = words(query);
  if (wanted.join(" ").length < MIN_QUERY_CHARS) return [];
  return [...PLACES, ...extra].filter((place) => {
    const label = place.label.toLowerCase();
    return wanted.every((w) => startsAWord(label, w) || place.synonyms.some((s) => startsAWord(s.toLowerCase(), w)));
  });
}

/**
 * The key caps of a place's shortcut, as Settings → Keyboard lists it: the
 * first combination that works. With `singleKeys` off (D109) only the
 * combinations with a modifier do, so Today and the views show none.
 */
export function placeCaps(place: Place, singleKeys: boolean): string[] {
  if (!place.shortcut) return [];
  for (const group of shortcutGroups()) {
    const row = group.rows.find((r) => r.action === place.shortcut);
    if (!row) continue;
    // The modified combination first (⌘, rather than the bare comma, as the design shows).
    const usable = row.combos.filter((combo) => combo.length > 1 || singleKeys);
    return [...usable].sort((a, b) => b.length - a.length)[0] ?? [];
  }
  return [];
}

/** What to say politely after going to `place` (the screen shows it, a screen reader would not know), or `null` when the place takes focus itself (Settings). */
export function placeMessage(place: Place, today: DateString): string | null {
  switch (place.target.kind) {
    case "today":
      return `Showing ${formatDayTitle(today)}`;
    case "view":
      return place.label;
    case "settings":
    case "plugin":
      return null;
  }
}
