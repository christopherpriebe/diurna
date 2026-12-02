/**
 * The command list of the quick-add line (D65): while the caret is in a first
 * token that starts with `/`, the commands whose names start with what was
 * typed are offered, and the selected one completes the token. This module
 * holds the selection and whether the list was closed with Escape; the rules
 * for the token are in `lib/slashLine`, the key handling is in `CommandLine`.
 *
 * ## States
 *
 * - **off**: the caret is not in a slash token, or no command matches it. The
 *   line shows readings, as usual.
 * - **open**: some commands match. One is selected (the first after every
 *   change of the typed prefix).
 * - **dismissed**: Escape closed the list. It opens again as soon as the text
 *   changes in any way, even to the same text it had before (`/s`, Escape,
 *   Backspace, `s`).
 *
 * @module
 */
import { type Accessor, createEffect, createMemo, createSignal, on } from "solid-js";
import type { SlashCommand } from "../lib/api";
import { commandPrefix, matchingCommands } from "../lib/slashLine";

/** Reactive state of the command list. */
export interface CommandList {
  /** The commands on offer; empty when the list is off or dismissed. */
  matches: Accessor<SlashCommand[]>;
  /** Whether the list is open: some command is on offer. */
  open: Accessor<boolean>;
  /** Index of the selected command in {@link CommandList.matches}. */
  index: Accessor<number>;
  /** The selected command, or `null` while the list is closed. */
  selected: Accessor<SlashCommand | null>;
  /** Step the selection by `step`, wrapping around. */
  step: (step: 1 | -1) => void;
  /** Close the list until the text changes (Escape). */
  dismiss: () => void;
}

/**
 * Create the command list state for a line `input` with the caret at `caret`
 * (a character offset), offering from `commands`. Call it inside a reactive
 * owner.
 */
export function createCommandList(input: Accessor<string>, caret: Accessor<number>, commands: Accessor<readonly SlashCommand[]>): CommandList {
  const [chosen, setChosen] = createSignal(0);
  const [dismissed, setDismissed] = createSignal(false);
  const prefix = createMemo(() => commandPrefix(input(), caret()));
  const matches = createMemo(() => {
    const typed = prefix();
    if (typed === null || dismissed()) return [];
    return matchingCommands(commands(), typed);
  });
  // Any change of the text opens a dismissed list again.
  createEffect(on(input, () => setDismissed(false), { defer: true }));
  // A new prefix starts at the top of its list.
  createEffect(on(prefix, () => setChosen(0), { defer: true }));
  const index = () => Math.min(chosen(), Math.max(0, matches().length - 1));
  return {
    matches,
    open: () => matches().length > 0,
    index,
    selected: () => matches()[index()] ?? null,
    step: (step) => {
      const n = matches().length;
      if (n > 0) setChosen((index() + step + n) % n);
    },
    dismiss: () => setDismissed(true),
  };
}
