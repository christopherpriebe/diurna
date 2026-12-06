/**
 * Pure rules for the slash part of the quick-add line (D65): which command the
 * first token is being typed as, how a command completes, which commands the
 * type picker offers, how choosing a type rewrites the first token, and the
 * habit hint and the reserved-command hint. The backend resolves a typed command exactly (`diurna_core::slash`);
 * everything here only helps typing.
 *
 * @module
 */
import type { QuickReading, SlashCommand } from "./api";
import { isApplePlatform } from "./platform";

/** The id of the built-in event type, whose command `/event` is the default and the escape for a title that starts with `/`. */
export const EVENT_TYPE_ID = "core/event";

/** The first whitespace-separated token of a line: where it is and what it says. */
export interface Token {
  /** Index of its first character. */
  start: number;
  /** Index after its last character. */
  end: number;
  /** The token as typed. */
  text: string;
}

/** The first token of `input`, or `null` for a blank line. */
export function firstToken(input: string): Token | null {
  const match = /\S+/.exec(input);
  return match ? { start: match.index, end: match.index + match[0].length, text: match[0] } : null;
}

/** A token as the quick-add parser compares it: lower case, with one trailing comma removed (`diurna_core::quick`'s `clean`). */
export function cleanToken(token: string): string {
  const lower = token.toLowerCase();
  return lower.endsWith(",") ? lower.slice(0, -1) : lower;
}

/**
 * The command name a token that starts with `/` spells: lower case, without
 * the slash and without a trailing comma, as the backend reads it
 * (`diurna_core::slash::resolve`).
 */
export function commandNameOf(token: string): string {
  return cleanToken(token.slice(1));
}

/**
 * The first command token, lower case without the slash, while it is being
 * typed: the line starts with a `/` token and the caret is at the end of it
 * (`""` for a lone `/`, `"sl"` for `/sl`). `null` with the caret anywhere
 * else (inside a token that is already there, before it, or in the argument),
 * so Enter and Tab then act on the line and never rewrite a typed command.
 */
export function commandPrefix(input: string, caret: number): string | null {
  const token = firstToken(input);
  if (!token || !token.text.startsWith("/") || caret !== token.end) return null;
  return commandNameOf(token.text);
}

/** Every name a command answers to, the primary one first. */
export function commandNames(command: SlashCommand): string[] {
  return [command.name, ...command.aliases];
}

/**
 * The commands whose name or alias starts with `prefix` (all of them for `""`),
 * in the order of the list, except that a command named exactly `prefix` (by
 * its name or an alias) comes first. So `/run` and Enter complete `/run`, never
 * a longer `/runner` that happens to be listed before it.
 */
export function matchingCommands(commands: readonly SlashCommand[], prefix: string): SlashCommand[] {
  const matching = commands.filter((command) => commandNames(command).some((name) => name.startsWith(prefix)));
  const exact = matching.filter((command) => commandNames(command).includes(prefix));
  return [...exact, ...matching.filter((command) => !exact.includes(command))];
}

/** A line and where the caret goes in it. */
export interface Edit {
  text: string;
  caret: number;
}

/**
 * The line with its first token replaced by `/<name> ` (one space, whatever
 * stood after the token), and the caret after that space, ready for the
 * argument.
 */
export function completeCommand(input: string, command: SlashCommand): Edit {
  const token = firstToken(input);
  const rest = token ? input.slice(token.end).trimStart() : "";
  const head = `/${command.name} `;
  return { text: head + rest, caret: head.length };
}

/** The commands the type picker offers: every command that makes a type, and `/todo`. */
export function typeChoices(commands: readonly SlashCommand[]): SlashCommand[] {
  return commands.filter((command) => command.kind === "todo" || (command.kind === "type" && !!command.type_id));
}

/** The key the picker uses for a command: its type id, `todo` for `/todo`. */
export function choiceKey(command: SlashCommand): string {
  return command.kind === "todo" ? "todo" : (command.type_id ?? command.name);
}

/** The key the picker uses for the type a reading has: `todo` for a `/todo` reading, else its type id. See {@link choiceKey}. */
export function readingKey(reading: QuickReading): string {
  return reading.todo ? "todo" : reading.type_id;
}

/** Whether `command` is `/event`. */
export function isEvent(command: SlashCommand): boolean {
  return command.kind === "type" && command.type_id === EVENT_TYPE_ID;
}

/** The command a plain word names (a primary name, or an alias that is a word), lower case without a trailing comma. */
function commandOfWord(commands: readonly SlashCommand[], word: string): SlashCommand | null {
  const name = cleanToken(word);
  return commands.find((command) => commandNames(command).some((n) => n === name && !n.includes("/"))) ?? null;
}

/**
 * The line retyped as `command`: its first token is replaced by `/<name>`, or
 * `/<name> ` is put in front of a plain line. When a plain line starts with
 * the command's own word (`sleep 11pm`), that word becomes the command instead
 * of being repeated in the title. Choosing `/event` removes a command token
 * (an unknown `/slep` too); `/event` stays in front if what remains starts
 * with `/` itself, since it is the escape for such a title. The caret goes to
 * the end.
 */
export function retype(input: string, command: SlashCommand, commands: readonly SlashCommand[]): Edit {
  const token = firstToken(input);
  const isCommandToken = !!token && token.text.startsWith("/");
  const rest = token ? input.slice(token.end).trimStart() : "";
  // A plain line keeps all its words, unless the first one is this command's own name.
  const plain = token && !isCommandToken ? input.trim() : rest;
  const sameWord = token && !isCommandToken && commandOfWord(commands, token.text) === command;
  const body = sameWord ? rest : plain;
  const text = isEvent(command) && !body.startsWith("/") ? body : `/${command.name}${body ? ` ${body}` : " "}`;
  return { text, caret: text.length };
}

/** The habit hint's command: the non-event command that the first word of a plain line names, or `null`. */
export function habitCommand(input: string, commands: readonly SlashCommand[]): SlashCommand | null {
  const token = firstToken(input);
  if (!token || token.text.startsWith("/")) return null;
  const command = commandOfWord(commands, token.text);
  return command && !isEvent(command) ? command : null;
}

/** The quiet hint for a plain line that starts with a command's name: `/sleep makes it a Sleep`. */
export function habitHint(input: string, commands: readonly SlashCommand[]): string | null {
  const command = habitCommand(input, commands);
  if (!command) return null;
  return command.kind === "todo" ? `/${command.name} adds it as a todo` : `/${command.name} makes it a ${command.label}`;
}

/**
 * The quiet hint for a line that starts with a command name the core reserves
 * for later and does not build (D118): `/go` goes to the search palette
 * (`⌘K` on a Mac, `Ctrl+K` elsewhere) and `/help` to the command list. `null`
 * for any other first token, for a plain line, and when the command table has a
 * real command of that name or alias. The first token is read as the backend
 * reads it (any case, one trailing comma). It never applies together with the
 * habit hint, which needs a plain line.
 */
export function reservedHint(
  input: string,
  commands: readonly SlashCommand[],
  platform: string = typeof navigator === "undefined" ? "" : navigator.platform || navigator.userAgent,
): string | null {
  const token = firstToken(input);
  if (!token || !token.text.startsWith("/")) return null;
  const name = commandNameOf(token.text);
  if (name !== "go" && name !== "help") return null;
  if (commands.some((command) => commandNames(command).includes(name))) return null;
  return name === "go" ? `${isApplePlatform(platform) ? "⌘K" : "Ctrl+K"} goes to dates and places` : "Type / to list the commands";
}
