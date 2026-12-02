/**
 * The two listboxes above the quick-add line. They are presentational: the
 * input keeps focus and owns the keys, so the options only report clicks, and
 * the input points at them with `aria-activedescendant` (`optionId`).
 *
 * @module
 */
import { For, Show } from "solid-js";
import type { QuickReading, SlashCommand } from "../lib/api";
import { classNames } from "../lib/classNames";
import { type KindLabels, quickSummary } from "../lib/quickSummary";
import type { Presets } from "../state/overheadPresets";
import { TypeDot } from "./TypeDot";

/** Props for {@link CommandOptions}. */
export interface CommandOptionsProps {
  /** The id of the list, for the input's `aria-controls`. */
  id: string;
  /** The DOM id of the option at an index, for the input's `aria-activedescendant`. */
  optionId: (index: number) => string;
  /** The commands on offer, in the order shown. */
  commands: readonly SlashCommand[];
  /** Index of the selected command. */
  index: number;
  /** The display names of the plugins by id; an id stands in for a name not known. */
  pluginNames?: ReadonlyMap<string, string>;
  /** A click on a command. */
  onComplete: (command: SlashCommand) => void;
}

/** The slash commands that match what is typed: each with its name, colour, label or description, and plugin. */
export function CommandOptions(props: CommandOptionsProps) {
  return (
    <ul class="cmdline-alts" id={props.id} role="listbox" aria-label="Commands">
      <For each={props.commands}>
        {(command, n) => (
          <li
            id={props.optionId(n())}
            class={classNames("cmdline-alt", "cmdline-cmd", n() === props.index && "cmdline-alt-active")}
            role="option"
            aria-selected={n() === props.index}
            // The input keeps focus; a click completes the command.
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => props.onComplete(command)}
          >
            <span class="cmdline-cmd-name">/{command.name}</span>
            <TypeDot color={command.color} />
            {/* A type command says its label; the plugin that provides it is on the right. Only /todo needs a description. */}
            <span class="cmdline-alt-text">{command.kind === "todo" ? command.description : command.label}</span>
            <Show when={command.plugin}>
              {(plugin) => <span class="cmdline-alt-plugin">{props.pluginNames?.get(plugin()) ?? plugin()}</span>}
            </Show>
          </li>
        )}
      </For>
    </ul>
  );
}

/** Props for {@link ReadingOptions}. */
export interface ReadingOptionsProps {
  /** The id of the list, for the input's `aria-controls`. */
  id: string;
  /** The DOM id of the option at an index, for the input's `aria-activedescendant`. */
  optionId: (index: number) => string;
  /** The readings of the line, best first. */
  readings: readonly QuickReading[];
  /** Index of the current reading. */
  index: number;
  /** The overhead presets, to show the minutes a selected preset adds. */
  presets?: Presets;
  /** The item type labels, for the summary. */
  labels?: KindLabels;
  /** A click on the reading at an index. */
  onSelect: (index: number) => void;
}

/** The alternative readings of the line, each as a summary with the plugin that made it. */
export function ReadingOptions(props: ReadingOptionsProps) {
  return (
    <ul class="cmdline-alts" id={props.id} role="listbox" aria-label="Readings">
      <For each={props.readings}>
        {(r, n) => (
          <li
            id={props.optionId(n())}
            class={classNames("cmdline-alt", n() === props.index && "cmdline-alt-active")}
            role="option"
            aria-selected={n() === props.index}
            // The input keeps focus; a click only moves the selection.
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => props.onSelect(n())}
          >
            <span class="cmdline-alt-text">{quickSummary(r, props.presets?.list(), props.labels)}</span>
            <Show when={r.plugin}>
              <span class="cmdline-alt-plugin">{r.plugin}</span>
            </Show>
          </li>
        )}
      </For>
    </ul>
  );
}
