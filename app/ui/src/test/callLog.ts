/**
 * Call recording for the {@link Api} doubles that keep a memory
 * (`loggedApi`, `todoApi`).
 */
import type { Api } from "../lib/api";

/** What {@link recordCalls} returns. */
export interface RecordedCommands {
  /** The commands, each logging its arguments before it runs. */
  commands: Partial<Api>;
  /** The arguments of every call of `command` so far, in order. */
  calls: (command: keyof Api) => unknown[][];
}

/** Wrap `commands` so that every call is logged (with its arguments) before it runs. */
export function recordCalls(commands: Partial<Api>): RecordedCommands {
  const log: { command: string; args: unknown[] }[] = [];
  const recorded = Object.fromEntries(
    Object.entries(commands).map(([command, impl]) => [
      command,
      (...args: unknown[]) => {
        log.push({ command, args });
        return (impl as (...a: unknown[]) => unknown)(...args);
      },
    ]),
  ) as Partial<Api>;
  return {
    commands: recorded,
    calls: (command) => log.filter((c) => c.command === command).map((c) => c.args),
  };
}
