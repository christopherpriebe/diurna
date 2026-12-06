/**
 * The plugin commands the palette offers (design 2d, D57): which ones apply to
 * what is on screen ({@link offeredCommands}), which ones a query finds
 * ({@link matchCommands}) and how a label is highlighted
 * ({@link commandSegments}). All pure; `state/paletteCommands` adds the
 * previews and running them.
 *
 * @module
 */
import type { CommandDef, CommandTarget, Plugin } from "./api";
import type { DateString } from "./dates";
import type { Segment } from "./highlight";

/** The id of a plugin's migration command (D56): a one-off, so a search finds it but the empty palette does not list it. */
export const UPGRADE_COMMAND = "upgrade";

/** One command the palette can run, with the target it would be run on. */
export interface PaletteCommand {
  /** `plugin/command`: unique among the commands offered. */
  key: string;
  /** The plugin's id. */
  plugin: string;
  /** The plugin's name, shown beside the label. */
  pluginName: string;
  /** The command's id within the plugin. */
  id: string;
  /** The label the manifest declares. */
  label: string;
  /** Lower case words that find it. */
  keywords: string[];
  /** What to hand to `previewCommand` and `runCommand`: the selected occurrence, the day in view or `null`. */
  target: CommandTarget | null;
}

/** What is on screen, which decides what a command can act on. */
export interface CommandContext {
  /** The occurrence selected in the detail panel, if any. */
  selection: { itemId: string; date: DateString } | null;
  /** The day in view (the selected date). */
  day: DateString;
}

/** The target a command of kind `def.target` takes in `context`, or `undefined` when it has nothing to act on. */
function targetFor(def: CommandDef, context: CommandContext): CommandTarget | null | undefined {
  switch (def.target) {
    case "none":
      return null;
    case "day":
      return { date: context.day };
    case "item":
      return context.selection ? { item_id: context.selection.itemId, date: context.selection.date } : undefined;
  }
}

/**
 * The commands of the plugins that are on and not paused (a paused or
 * switched-off plugin is not asked, D55) that can act on `context`, in plugin
 * order: a command on an item needs a selected occurrence.
 */
export function offeredCommands(plugins: readonly Plugin[], context: CommandContext): PaletteCommand[] {
  const out: PaletteCommand[] = [];
  for (const plugin of plugins) {
    if (!plugin.enabled || plugin.health.state === "paused") continue;
    for (const def of plugin.provides.commands) {
      const target = targetFor(def, context);
      if (target === undefined) continue;
      out.push({
        key: `${plugin.id}/${def.id}`,
        plugin: plugin.id,
        pluginName: plugin.name,
        id: def.id,
        label: def.label,
        keywords: def.keywords,
        target,
      });
    }
  }
  return out;
}

/** The words of a query, lower case. */
export const words = (query: string): string[] => query.toLowerCase().split(/\s+/).filter(Boolean);

/**
 * The fewest characters a query needs to find a command at all (a single typed
 * letter would put commands before the hits that Enter means), and the shortest
 * word that finds one by its keywords.
 */
export const MIN_QUERY_CHARS = 2;

/** Whether `word` (from two characters on) starts a word of one of `keywords` (lower case letters and digits, but they may hold other characters). */
const findsKeyword = (keywords: readonly string[], word: string): boolean =>
  word.length >= MIN_QUERY_CHARS &&
  keywords.some((keyword) =>
    keyword
      .toLowerCase()
      .split(/[^\p{L}\p{N}]+/u)
      .some((piece) => piece.startsWith(word)),
  );

/**
 * The commands `query` finds: every word of the query must be in the label
 * (anywhere in it, lower case) or start a word of one of the keywords (from two
 * characters on). The plugin's name finds nothing: it is shown beside the label,
 * but a plugin called "Running" would otherwise put all its commands under
 * "run", and Enter on a typed query may run the first one. For the same reason
 * a query of one character finds nothing, not even in a label. Matches in the
 * label come first, then those that needed a keyword, each in the order
 * given. An empty query finds all but the {@link UPGRADE_COMMAND}.
 */
export function matchCommands(commands: readonly PaletteCommand[], query: string): PaletteCommand[] {
  const wanted = words(query);
  if (wanted.length === 0) return commands.filter((c) => c.id !== UPGRADE_COMMAND);
  if (wanted.join(" ").length < MIN_QUERY_CHARS) return [];
  const inLabel: PaletteCommand[] = [];
  const byKeyword: PaletteCommand[] = [];
  for (const command of commands) {
    const label = command.label.toLowerCase();
    if (wanted.every((w) => label.includes(w))) inLabel.push(command);
    else if (wanted.every((w) => label.includes(w) || findsKeyword(command.keywords, w))) byKeyword.push(command);
  }
  return [...inLabel, ...byKeyword];
}

/** The code points of `text`, lower-cased one by one so that a character whose lower case is longer (`İ`) keeps its place. */
const foldedPoints = (text: string): string[] =>
  [...text].map((c) => {
    const lower = c.toLowerCase();
    return [...lower].length === 1 ? lower : c;
  });

/** `label` with every place a word of `query` is in it marked; plain when none is. */
export function commandSegments(label: string, query: string): Segment[] {
  const points = [...label];
  const folded = foldedPoints(label);
  const marked = new Array<boolean>(points.length).fill(false);
  for (const word of words(query)) {
    const wanted = [...word];
    for (let at = 0; at + wanted.length <= folded.length; at++) {
      if (wanted.every((c, k) => folded[at + k] === c)) marked.fill(true, at, at + wanted.length);
    }
  }
  const out: Segment[] = [];
  points.forEach((c, i) => {
    const last = out[out.length - 1];
    if (last && last.match === marked[i]) last.text += c;
    else out.push({ text: c, match: marked[i] ?? false });
  });
  return out;
}
