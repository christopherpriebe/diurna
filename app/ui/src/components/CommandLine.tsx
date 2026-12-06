import { type Accessor, Show, createEffect, createMemo, createSignal, createUniqueId, on } from "solid-js";
import type { QuickReading, SlashCommand } from "../lib/api";
import { type KindLabels, TODO_LABEL, kindLabel, quickDetails } from "../lib/quickSummary";
import { completeCommand, habitHint, readingKey, reservedHint, retype, typeChoices } from "../lib/slashLine";
import { createCommandList } from "../state/commandList";
import type { Presets } from "../state/overheadPresets";
import type { QuickAdd } from "../state/quickAdd";
import { CommandOptions, ReadingOptions } from "./CommandLineLists";
import { Kbd } from "./Kbd";
import { TypeChip } from "./TypeChip";
import { TypePicker } from "./TypePicker";

/** The empty line's example: a plain event, then one slash command of each kind. The input's CSS ends it with an ellipsis where the panel narrows the line. */
const PLACEHOLDER = "gym tue 6pm 1h · /block essay 9-11am · /sleep 11:30pm 7am · /todo report due fri";

/** Props for {@link CommandLine}. */
export interface CommandLineProps {
  /** The quick-add state: text, readings and the actions on them. */
  quickAdd: QuickAdd;
  /** The overhead presets, to show the minutes a selected preset adds; read again whenever a reading selects one. */
  presets?: Presets;
  /** The slash commands (D65), for the command list, the type chip and picker and the habit and reserved-command hints; none until they are read. */
  commands?: Accessor<readonly SlashCommand[]>;
  /** The item type labels of the registry, for the summary; without them a type is named by its id. */
  kinds?: Accessor<KindLabels>;
  /** The display names of the plugins by id, shown on the right of the command list; an id stands in for a name not known. */
  pluginNames?: Accessor<ReadonlyMap<string, string>>;
  /** Receives the text input, so the app can focus it from a shortcut. */
  inputRef?: (input: HTMLInputElement) => void;
}

/**
 * Terminal-style quick-add line at the bottom of the main column: a `›` prompt,
 * the input and, to the right, the parse of what was typed as a summary line
 * with the Tab and Enter hints. Empty, it shows an example placeholder and the
 * shortcut hints.
 *
 * The field is a combobox (D55) with one listbox above the line, of two kinds.
 *
 * - **Readings.** With more than one reading (the core's alternatives, and the
 *   readings of the plugin that owns the typed command) they are listed best
 *   first, the current one selected; a plugin's reading says which plugin made
 *   it.
 * - **Commands (D65).** While the caret is in a first token that starts with
 *   `/`, the slash commands that match it are listed instead, each with its
 *   colour, description and plugin. Tab or Enter completes the name (with a
 *   space) and adds nothing; ↑ and ↓ move; Escape closes the list. After the
 *   space the readings return.
 *
 * While a list is open the combobox announces the active option, so the
 * summary's live region is switched off then.
 *
 * The summary starts with the **type chip**: a button with the reading's type
 * (a colour dot and its label). Clicking it, or pressing Alt+↓ in the field,
 * opens the `TypePicker`; choosing a type rewrites the first token of the line
 * (`/sleep`; Event removes it) and the line is parsed again. A plain line that
 * starts with a command's name gets a quiet hint (`/sleep makes it a Sleep`):
 * it is not a reading, and Enter still adds the event.
 *
 * Keys in the input: Enter adds the current reading; Tab / Shift+Tab and
 * ↓ / ↑ step through the readings (Tab keeps focus from moving on only while
 * there are others); Escape closes a command list, else clears the text and
 * leaves the field.
 */
export function CommandLine(props: CommandLineProps) {
  const qa = () => props.quickAdd;
  createEffect(on(() => qa().current()?.preset, (name) => name && void props.presets?.refresh()));
  const commands = () => props.commands?.() ?? [];
  const labels = () => props.kinds?.();
  const others = () => Math.max(0, qa().readings().length - 1);
  /** What the current reading could not use, in one line; empty if nothing, or if the line is an error. */
  const warning = () => (qa().error() ? "" : (qa().current()?.warnings?.join(" · ") ?? ""));
  const listId = createUniqueId();
  const pickerId = createUniqueId();
  const optionId = (n: number) => `${listId}-${n}`;
  const [focused, setFocused] = createSignal(false);
  const [caret, setCaret] = createSignal(0);
  const [picking, setPicking] = createSignal(false);
  let input: HTMLInputElement | undefined;
  const list = createCommandList(() => qa().input(), caret, commands);
  // The command list is open while the field has focus and the caret is in a slash token that some command matches.
  const commandsOpen = () => focused() && list.open();
  // The readings list is open while the field has focus and there is something to choose between.
  const readingsOpen = () => !commandsOpen() && focused() && qa().input().trim() !== "" && !qa().error() && qa().readings().length > 1;
  const listed = () => commandsOpen() || readingsOpen();
  const activeIndex = () => (commandsOpen() ? list.index() : qa().index());
  // Keep the selected option visible in a long list.
  createEffect(() => {
    if (!listed()) return;
    document.getElementById(optionId(activeIndex()))?.scrollIntoView?.({ block: "nearest" });
  });

  /** The picker key of the current reading's type. */
  const currentKey = () => {
    const reading = qa().current();
    return reading ? readingKey(reading) : null;
  };
  // The habit hint needs a plain line and the reserved one a slash line, so at most one applies.
  const hint = createMemo(() => reservedHint(qa().input(), commands()) ?? habitHint(qa().input(), commands()));
  const choices = createMemo(() => typeChoices(commands()));
  /** The command that makes `reading`'s type, for its colour. */
  const commandOf = (reading: QuickReading) => commands().find((c) => c.kind === "type" && c.type_id === reading.type_id);

  const syncCaret = () => setCaret(input?.selectionStart ?? input?.value.length ?? 0);
  /** Put `text` in the line with the caret at `at`; an empty text clears it. */
  const writeLine = (text: string, at: number) => {
    qa().setInput(text);
    input?.setSelectionRange(at, at);
    setCaret(at);
  };
  const complete = (command: SlashCommand | null) => {
    if (!command) return;
    const edit = completeCommand(qa().input(), command);
    writeLine(edit.text, edit.caret);
  };
  const pick = (command: SlashCommand) => {
    const edit = retype(qa().input(), command, commands());
    setPicking(false);
    input?.focus();
    writeLine(edit.text, edit.caret);
  };
  const openPicker = () => {
    if (choices().length > 0) setPicking(true);
  };
  const toggleTypePicker = () => {
    if (!picking()) return openPicker();
    setPicking(false);
    input?.focus();
  };

  /** Keys of the open command list. Returns whether it handled the key. */
  const onCommandListKey = (e: KeyboardEvent, plain: boolean): boolean => {
    if (plain && (e.key === "Enter" || (e.key === "Tab" && !e.shiftKey))) {
      complete(list.selected());
    } else if (plain && (e.key === "Tab" || e.key === "ArrowDown" || e.key === "ArrowUp")) {
      list.step(e.key === "ArrowDown" || (e.key === "Tab" && !e.shiftKey) ? 1 : -1);
    } else if (e.key === "Escape") {
      // The first Escape closes the list; the next clears the line.
      list.dismiss();
    } else {
      return false;
    }
    e.preventDefault();
    return true;
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.isComposing) return;
    const plain = !e.altKey && !e.ctrlKey && !e.metaKey;
    if (e.key === "ArrowDown" && e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey) {
      e.preventDefault();
      openPicker();
    } else if (commandsOpen() && onCommandListKey(e, plain)) {
      // Handled by the command list.
    } else if (e.key === "Enter") {
      e.preventDefault();
      void qa().commit();
    } else if (e.key === "Escape") {
      // Handled here, including the blur: the document handler skips events that are already handled.
      e.preventDefault();
      qa().clear();
      (e.currentTarget as HTMLInputElement).blur();
    } else if (e.key === "Tab" && plain && others() > 0) {
      e.preventDefault();
      qa().cycle(e.shiftKey ? -1 : 1);
    } else if ((e.key === "ArrowDown" || e.key === "ArrowUp") && plain && !e.shiftKey && others() > 0) {
      e.preventDefault();
      qa().cycle(e.key === "ArrowDown" ? 1 : -1);
    }
  };

  return (
    <form class="cmdline" aria-label="Quick add" onSubmit={(e) => e.preventDefault()}>
      <Show when={commandsOpen()}>
        <CommandOptions
          id={listId}
          optionId={optionId}
          commands={list.matches()}
          index={list.index()}
          pluginNames={props.pluginNames?.()}
          onComplete={complete}
        />
      </Show>
      <Show when={readingsOpen()}>
        <ReadingOptions
          id={listId}
          optionId={optionId}
          readings={qa().readings()}
          index={qa().index()}
          presets={props.presets}
          labels={labels()}
          onSelect={(n) => qa().select(n)}
        />
      </Show>
      <Show when={picking()}>
        <TypePicker
          id={pickerId}
          choices={choices()}
          current={currentKey()}
          onPick={pick}
          onClose={(why) => {
            setPicking(false);
            if (why === "dismissed") input?.focus();
          }}
        />
      </Show>
      <span class="cmdline-prompt" aria-hidden="true">
        ›
      </span>
      <input
        ref={(el) => {
          input = el;
          props.inputRef?.(el);
        }}
        class="cmdline-input"
        type="text"
        aria-label="Quick add"
        placeholder={PLACEHOLDER}
        autocomplete="off"
        spellcheck={false}
        role="combobox"
        aria-haspopup="listbox"
        aria-autocomplete="list"
        aria-expanded={listed()}
        aria-controls={listed() ? listId : undefined}
        aria-activedescendant={listed() ? optionId(activeIndex()) : undefined}
        value={qa().input()}
        onInput={(e) => {
          qa().setInput(e.currentTarget.value);
          syncCaret();
        }}
        onKeyDown={onKeyDown}
        onKeyUp={syncCaret}
        onClick={syncCaret}
        onSelect={syncCaret}
        onFocus={() => {
          setFocused(true);
          syncCaret();
        }}
        onBlur={() => setFocused(false)}
      />
      <div class="cmdline-hints">
        <Show
          when={qa().input().trim() !== ""}
          fallback={
            <>
              <Show when={focused()}>
                <span class="cmdline-hint">
                  Type <Kbd>/</Kbd> for commands
                </span>
              </Show>
              <span class="cmdline-hint">
                <Kbd>/</Kbd>add
              </span>
              <span class="cmdline-hint">
                <Kbd>⌘</Kbd>
                <Kbd>K</Kbd>commands
              </span>
            </>
          }
        >
          <Show when={commandsOpen()}>
            <span class="cmdline-hint">
              <Kbd>Tab</Kbd>
              <Kbd>↵</Kbd>complete
            </span>
          </Show>
          {/* The live regions stay in the tree while the text is non-empty, so changes of the reading are announced.
              While a list is open they are off: the combobox announces the active option, and each ↓ would be read twice.
              While a command is being typed the readings are of an unknown name, so they are left empty: the command list is the answer. */}
          <span class="cmdline-summary" aria-live={listed() ? "off" : "polite"}>
            {/* keyed: the reading changes while it stays truthy, and the text must follow. */}
            <Show when={!commandsOpen() && !qa().error() && qa().current()} keyed>
              {(reading) => {
                const label = () => (reading.todo ? TODO_LABEL : kindLabel(reading.type_id, labels()));
                const color = () => (reading.todo ? null : commandOf(reading)?.color);
                return (
                  <>
                    <TypeChip
                      label={label()}
                      color={color()}
                      hideDot={!!reading.todo}
                      open={picking()}
                      pickerId={pickerId}
                      onToggle={toggleTypePicker}
                    />
                    {" · "}
                    {quickDetails(reading, props.presets?.list(), labels())}
                  </>
                );
              }}
            </Show>
          </span>
          {/* Always in the tree (hidden while empty), so a warning that appears is announced; off while the list is open, as for the summary. */}
          <span class="cmdline-warning" aria-live={listed() ? "off" : "polite"} hidden={commandsOpen() || !warning()}>
            {commandsOpen() ? "" : warning()}
          </span>
          <Show when={qa().error()}>
            {(error) => (
              <span class="cmdline-error" role="alert">
                {error().message}
              </span>
            )}
          </Show>
          <Show when={!commandsOpen() && hint()}>
            {(text) => <span class="cmdline-habit">{text()}</span>}
          </Show>
          <Show when={!commandsOpen() && others() > 0}>
            <span class="cmdline-hint">
              <Kbd>Tab</Kbd>
              <Kbd>↓</Kbd>
              {others()} more {others() === 1 ? "reading" : "readings"}
            </span>
          </Show>
          <Show when={!commandsOpen() && qa().current()}>
            <span class="cmdline-hint">
              <Kbd>↵</Kbd>add
            </span>
          </Show>
        </Show>
      </div>
    </form>
  );
}
