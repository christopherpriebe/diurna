/**
 * A tiny stand-in for the backend's quick-add parser (D65), enough for the
 * preview. A line is routed like the backend's `api/slash.rs` does:
 *
 * - **Plain text** is always an event, whatever the words. A later `/name` that
 *   names a command stays in the title with the warning "Put /name first to
 *   use it".
 * - **`/todo ...`** is one reading that carries the todo's fields, read by
 *   the task-line twin (`taskLine`), with the warnings of the line.
 * - **A type command** (`/sleep`, `/block`, `/run`, ...) reads the rest of the
 *   line as an item of that type: the type's label is the title when there are
 *   no words, its manifest length is the default length, and a night starts at
 *   23:00 by default and is filed under the date it starts on (D52).
 * - **An unknown command** reads the whole line as an event with the warning
 *   "No command /slep; added as an event"; the token stays in the title.
 *
 * Inside a line, the tokens are read by `quickLine.ts`, the token-for-token copy of
 * `diurna_core::quick` that `quick_cases.json` holds to the core: times, ranges,
 * dates (`tue`, `10/14`, `2026-10-14`), lengths, repeats, `+name` presets and the
 * reserved `+todos`. Only the demo's run type also reads a distance (`8k`).
 *
 * @module
 */
import type { QuickReading } from "../lib/api";
import type { DateString } from "../lib/dates";
import { EVENT_TYPE_ID, cleanToken } from "../lib/slashLine";
import type { Moment } from "../lib/todos";
import { fileIfNight } from "./filing";
import { type QuickInput, putFirst, readItem } from "./quickLine";
import type { DemoQuickType, DemoSlash } from "./slash";
import { type Table, commandNames, commandNamesAfter, resolve } from "./slashTable";
import { parseTaskLine } from "./taskLine";

/**
 * The readings of `input` against `selected` (the date a line names none; weekday names mean the next such day
 * from `moment.today`). `presets` are the names of the known overhead presets and `slash` the slash commands and
 * their types.
 */
export function parseReadings(input: string, selected: DateString, presets: readonly string[], moment: Moment, slash: DemoSlash): QuickReading[] {
  const line = input.trim();
  if (!line) return [];
  const resolved = resolve(slash.table, line);
  const context = (type: DemoQuickType, commands: readonly string[]): QuickInput => ({ today: moment.today, now: moment.now, selected, presets, type, commands });
  if (resolved.kind === "command" && resolved.entry.target.kind === "todo") {
    return todoReadings(resolved.rest, selected, moment.today, presets, slash.table);
  }
  if (resolved.kind === "command" && resolved.entry.target.kind === "type") {
    const type = slash.types.get(resolved.entry.target.typeId);
    if (type) return [fileIfNight(readItem(resolved.rest, context(type, commandNamesAfter(slash.table, resolved.entry))))];
  }
  // Plain text, and the line of an unknown command, read as an event with the words as typed.
  const event = slash.types.get(EVENT_TYPE_ID) ?? FALLBACK_EVENT;
  const reading = readItem(line, context(event, commandNames(slash.table)));
  const warnings = resolved.kind === "unknown" ? [resolved.warning, ...(reading.warnings ?? [])] : reading.warnings;
  return [fileIfNight({ ...reading, warnings })];
}

/** The event type, if the manifests do not list `core/event` (they always do). */
const FALLBACK_EVENT: DemoQuickType = { typeId: EVENT_TYPE_ID, label: "Event", defaultMinutes: 60, night: false, color: "", pluginName: "Events and blocks" };

/** The reading of `/todo <rest>`: the task line's fields and warnings; none while no text is left once the fields are taken out. */
function todoReadings(rest: string, selected: DateString, today: DateString, presets: readonly string[], table: Table): QuickReading[] {
  const { fields, warnings } = parseTaskLine(rest, today);
  if (!fields.text) return [];
  const commands = commandNames(table);
  const found = [...warnings];
  const add = (warning: string | null) => {
    if (warning && !found.includes(warning)) found.push(warning);
  };
  for (const raw of rest.split(/\s+/u)) {
    const token = cleanToken(raw);
    if (token === "+todos") add("+todos only opens a task block; it is a word of the todo here");
    else if (token.startsWith("+") && presets.some((p) => p.toLowerCase() === token.slice(1))) add(`${token} is a word of the todo here, not a preset`);
    else if (token.startsWith("/") && commands.includes(token.slice(1))) add(putFirst(token.slice(1)));
  }
  return [
    { type_id: "", title: rest.trim(), date: selected, start_min: 0, dur_min: 0, recur: null, preset: null, open: false, warnings: found, todo: fields },
  ];
}
