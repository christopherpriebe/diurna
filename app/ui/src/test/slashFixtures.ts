import type { SlashCommand } from "../lib/api";

/** The three built-in commands, as the backend lists them first. */
export const BUILTIN_COMMANDS: SlashCommand[] = [
  { name: "event", aliases: [], kind: "type", type_id: "core/event", plugin: null, label: "Event", description: "New Event", color: "#3553F0" },
  { name: "block", aliases: ["task"], kind: "type", type_id: "core/block", plugin: null, label: "Task block", description: "New Task block", color: "#0C8F6E" },
  { name: "todo", aliases: [], kind: "todo", type_id: null, plugin: null, label: "Todo", description: "Add a todo: due fri !high 45m", color: null },
];

/** The sleep command of the sleep plugin. */
export const SLEEP_COMMAND: SlashCommand = {
  name: "sleep",
  aliases: ["night", "core-sleep/night"],
  kind: "type",
  type_id: "core-sleep/night",
  plugin: "core-sleep",
  label: "Sleep",
  description: "New Sleep · Sleep",
  color: "#5A48C4",
};

/** A run command of a running plugin. */
export const RUN_COMMAND: SlashCommand = {
  name: "run",
  aliases: ["running/run"],
  kind: "type",
  type_id: "running/run",
  plugin: "running",
  label: "Run",
  description: "New Run · Running",
  color: "#0C8F6E",
};

/** The built-ins, then sleep and run: the table a typical install lists. */
export const COMMANDS: SlashCommand[] = [...BUILTIN_COMMANDS, SLEEP_COMMAND, RUN_COMMAND];
