/**
 * The demo's slash command table, a TypeScript twin of `diurna_core::slash`
 * (D65): `buildTable` is `table` and `resolve` is `resolve`. Both run the cases
 * in `crates/diurna-core/tests/slash_cases.json` (see `slashTable.test.ts`), so
 * they cannot drift apart; change the rules in both and in that file.
 *
 * Names are decided in rounds, one per candidate (the first word of the
 * label, the local id, the hyphenated label, the full id), so the order of the
 * types does not matter and a contested word goes to no one. Reserved names
 * win over plugins. A plugin type's aliases are its local and full ids. A
 * plugin's parse keywords are further names of its first type's command.
 *
 * @module
 */
import { EVENT_TYPE_ID, commandNameOf } from "../lib/slashLine";
import { BLOCK_TYPE_ID } from "../lib/todos";

/** The plugin id given to the built-in entries. */
export const CORE_PLUGIN = "core";

/** Names kept for commands that do not exist yet. No plugin gets them. */
const RESERVED_LATER: readonly string[] = ["go", "log", "note", "help"];

/** The names of the built-in commands, which no plugin may take either. */
const BUILTIN_NAMES: readonly string[] = ["event", "block", "task", "todo"];

/** One item type, as found in a plugin manifest. */
export interface TypeInfo {
  /** The full type id, such as `core-sleep/night`. */
  id: string;
  /** The label, such as `Sleep`. */
  label: string;
  /** The id of the plugin that provides the type. */
  plugin: string;
}

/** The parser side of one plugin. */
export interface PluginKeywords {
  /** The plugin id. */
  plugin: string;
  /** Its parse keywords (lower case words). */
  keywords: readonly string[];
  /** Whether it provides the `parse` hook. Keywords of a plugin without it are not names. */
  parse: boolean;
}

/** What a command makes: an item of a type, or a todo (`/todo`). */
export type Target = { kind: "type"; typeId: string; plugin: string } | { kind: "todo" };

/** One command of the table. */
export interface Entry {
  /** The primary name, lower case, without the slash. */
  name: string;
  /** Other names: `task` for `block`, the local and full ids of a type. */
  aliases: string[];
  /** Parse keywords of the entry's plugin that are names of this entry, apart from the ones already in `name` or `aliases`. */
  keywords: string[];
  /** What the command makes. */
  target: Target;
  /** The label of the type; "Todo" for `/todo`. */
  label: string;
  /** Whether the entry's plugin provides `parse`. Always false for the built-ins. */
  parse: boolean;
}

/** Why a parse keyword is not a name. */
export type DropReason = "reserved" | "contested" | "no_type";

/** A parse keyword that did not become a name. */
export interface DroppedKeyword {
  /** The plugin that listed the keyword. */
  plugin: string;
  /** The keyword. */
  word: string;
  /** Why it is not a name. */
  reason: DropReason;
}

/** The slash commands: built-ins first, then plugin types in the order given. */
export interface Table {
  /** The commands in the order of the list. */
  entries: Entry[];
  /** The parse keywords that are not names, for the plugin's log. */
  droppedKeywords: DroppedKeyword[];
}

/** The result of reading a line against a table. */
export type Resolved =
  | { kind: "plain" }
  | { kind: "command"; entry: Entry; rest: string }
  | { kind: "unknown"; name: string; warning: string };

/** Every name of the entry: the primary name, the aliases and the parse keywords. */
export const namesOf = (entry: Entry): string[] => [entry.name, ...entry.aliases, ...entry.keywords];

/** The entry that has `name` (lower case, no slash) as its name, an alias or a keyword. */
export const findEntry = (table: Table, name: string): Entry | undefined => table.entries.find((e) => namesOf(e).includes(name));

/** Every command name of the table. */
export const commandNames = (table: Table): string[] => table.entries.flatMap(namesOf);

/** The command names that warn "Put /name first" when they appear later in the argument of `entry`: all of them, except after `/event`. */
export function commandNamesAfter(table: Table, entry: Entry): string[] {
  const isEvent = entry.target.kind === "type" && entry.target.typeId === EVENT_TYPE_ID;
  return isEvent ? [] : commandNames(table);
}

const isReserved = (name: string): boolean => BUILTIN_NAMES.includes(name) || RESERVED_LATER.includes(name);

/** Whether `name` can be typed as the first token after a slash. */
const isUsable = (name: string): boolean => name !== "" && !name.startsWith("/") && !/\s/u.test(name);

/** The label's ASCII letters and digits, lower-cased, of one word. */
const asciiWord = (word: string): string => word.replace(/[^A-Za-z0-9]/gu, "").toLowerCase();

/** The part of a type id after the plugin id (or after the first `/`). */
function localId(id: string, plugin: string): string {
  if (id.startsWith(`${plugin}/`)) return id.slice(plugin.length + 1);
  const slash = id.indexOf("/");
  return slash >= 0 ? id.slice(slash + 1) : id;
}

/** The four primary-name candidates of a type, in order. */
function candidates(ty: TypeInfo): string[] {
  const words = ty.label.split(/\s+/u).filter((w) => w !== "");
  const hyphenated = words
    .map(asciiWord)
    .filter((w) => w !== "")
    .join("-");
  return [asciiWord(words[0] ?? ""), localId(ty.id, ty.plugin).toLowerCase(), hyphenated, ty.id.toLowerCase()];
}

const CANDIDATE_COUNT = 4;

/**
 * The primary name of each type (or `null` if no candidate was free), in the
 * order of `types`. Decided in rounds, one per candidate: a candidate is
 * given out when it is usable, not reserved, not yet taken, and wanted by one
 * type only in that round.
 */
function primaryNames(types: readonly TypeInfo[]): (string | null)[] {
  const all = types.map(candidates);
  const names: (string | null)[] = types.map(() => null);
  const taken = new Set<string>();
  for (let step = 0; step < CANDIDATE_COUNT; step++) {
    const wanted = new Map<string, number>();
    all.forEach((c, i) => {
      if (names[i] === null) wanted.set(c[step] ?? "", (wanted.get(c[step] ?? "") ?? 0) + 1);
    });
    // Names given in this round must not block each other: collect first.
    const given: [number, string][] = [];
    all.forEach((c, i) => {
      const word = c[step] ?? "";
      if (names[i] === null && isUsable(word) && !isReserved(word) && !taken.has(word) && wanted.get(word) === 1) given.push([i, word]);
    });
    for (const [i, word] of given) {
      taken.add(word);
      names[i] = word;
    }
  }
  return names;
}

/** `event`, `block` (alias `task`) and `todo`. */
function builtinEntries(): Entry[] {
  const type = (name: string, aliases: string[], typeId: string, label: string): Entry => ({
    name,
    aliases,
    keywords: [],
    target: { kind: "type", typeId, plugin: CORE_PLUGIN },
    label,
    parse: false,
  });
  return [
    type("event", [], EVENT_TYPE_ID, "Event"),
    type("block", ["task"], BLOCK_TYPE_ID, "Task block"),
    { name: "todo", aliases: [], keywords: [], target: { kind: "todo" }, label: "Todo", parse: false },
  ];
}

/** Gives each plugin entry its aliases: the local and full type ids, minus reserved ones, primary names and ones two entries share. */
function assignAliases(entries: Entry[], firstPlugin: number, types: readonly TypeInfo[]): void {
  const primaries = new Set(entries.map((e) => e.name));
  const wanted = types.map((ty) => {
    const aliases = [localId(ty.id, ty.plugin).toLowerCase(), ty.id.toLowerCase()];
    // `Vec::dedup` removes consecutive repeats.
    return aliases.filter((a, i) => i === 0 || a !== aliases[i - 1]);
  });
  const count = new Map<string, number>();
  for (const alias of wanted.flat()) count.set(alias, (count.get(alias) ?? 0) + 1);
  entries.slice(firstPlugin).forEach((entry, i) => {
    entry.aliases = (wanted[i] ?? []).filter(
      (a) => isUsable(a) && !isReserved(a) && a !== entry.name && !primaries.has(a) && count.get(a) === 1,
    );
  });
}

/** Why `word`, a keyword of the plugin that owns `entries[owner]`, cannot be a name; `null` if it can. */
function keywordDropReason(entries: readonly Entry[], owner: number, word: string, listed: ReadonlyMap<string, ReadonlySet<string>>): DropReason | null {
  if (isReserved(word)) return "reserved";
  const listedByTwo = (listed.get(word)?.size ?? 0) > 1;
  const namesAnother = entries.some((e, i) => i !== owner && namesOf(e).includes(word));
  return listedByTwo || namesAnother ? "contested" : null;
}

/** Adds the parse keywords of each plugin with `parse` to its first entry and returns the ones dropped. */
function assignKeywords(entries: Entry[], firstPlugin: number, types: readonly TypeInfo[], keywords: readonly PluginKeywords[]): DroppedKeyword[] {
  const hasEntry = (plugin: string) => types.some((t) => t.plugin === plugin);
  const listed = new Map<string, Set<string>>();
  for (const k of keywords.filter((p) => p.parse && hasEntry(p.plugin))) {
    for (const word of k.keywords) {
      const key = word.toLowerCase();
      listed.set(key, (listed.get(key) ?? new Set()).add(k.plugin));
    }
  }
  const dropped: DroppedKeyword[] = [];
  const seen = new Set<string>();
  for (const k of keywords.filter((p) => p.parse)) {
    const first = types.findIndex((t) => t.plugin === k.plugin);
    const owner = first >= 0 ? firstPlugin + first : null;
    for (const raw of k.keywords) {
      const word = raw.toLowerCase();
      const once = `${k.plugin}\u0000${word}`;
      if (!isUsable(word) || seen.has(once)) continue;
      seen.add(once);
      if (owner === null) {
        dropped.push({ plugin: k.plugin, word, reason: "no_type" });
        continue;
      }
      const reason = keywordDropReason(entries, owner, word, listed);
      const entry = entries[owner];
      if (reason !== null) dropped.push({ plugin: k.plugin, word, reason });
      else if (entry && !namesOf(entry).includes(word)) entry.keywords.push(word);
    }
  }
  return dropped;
}

/**
 * Builds the table of slash commands from the item types (in registration
 * order; `core/event` and `core/block` may be among them and are skipped, the
 * built-in entries stand in for them; a type id listed twice counts once) and
 * the plugins' parse keywords.
 */
export function buildTable(types: readonly TypeInfo[], keywords: readonly PluginKeywords[]): Table {
  const ids = new Set<string>();
  const pluginTypes = types.filter((t) => {
    if (t.id === EVENT_TYPE_ID || t.id === BLOCK_TYPE_ID || ids.has(t.id)) return false;
    ids.add(t.id);
    return true;
  });
  const primaries = primaryNames(pluginTypes);
  // Types that found no free name get no entry; the others keep their order.
  const named = pluginTypes.flatMap((ty, i) => {
    const name = primaries[i];
    return name ? [{ ty, name }] : [];
  });
  const entries = builtinEntries();
  const firstPlugin = entries.length;
  for (const { ty, name } of named) {
    entries.push({
      name,
      aliases: [],
      keywords: [],
      target: { kind: "type", typeId: ty.id, plugin: ty.plugin },
      label: ty.label,
      parse: keywords.some((k) => k.plugin === ty.plugin && k.parse),
    });
  }
  const namedTypes = named.map((n) => n.ty);
  assignAliases(entries, firstPlugin, namedTypes);
  const droppedKeywords = assignKeywords(entries, firstPlugin, namedTypes, keywords);
  return { entries, droppedKeywords };
}

/**
 * Splits a line whose first token starts with `/` into the command name (the
 * token lower-cased, without the slash and one trailing comma) and the rest of
 * the line. `null` for any other line.
 */
export function splitCommand(line: string): { name: string; rest: string } | null {
  const trimmed = line.trimStart();
  const end = trimmed.search(/\s/u);
  const token = end < 0 ? trimmed : trimmed.slice(0, end);
  if (!token.startsWith("/")) return null;
  return { name: commandNameOf(token), rest: (end < 0 ? "" : trimmed.slice(end)).trimStart() };
}

/**
 * Reads `line` against `table`: plain text, a command, or an unknown name.
 * Names match exactly. A lone `/`, or `/` followed by a space, is plain text
 * with no warning.
 */
export function resolve(table: Table, line: string): Resolved {
  const split = splitCommand(line);
  if (!split || split.name === "") return { kind: "plain" };
  const entry = findEntry(table, split.name);
  if (entry) return { kind: "command", entry, rest: split.rest };
  return { kind: "unknown", name: split.name, warning: `No command /${split.name}; added as an event` };
}
