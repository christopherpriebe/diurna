import { For, type JSX, Show, createEffect, createMemo, createUniqueId, on, onCleanup } from "solid-js";
import { classNames } from "../lib/classNames";
import type { DateString } from "../lib/dates";
import { trapTab } from "../lib/focus";
import type { Segment } from "../lib/highlight";
import { type PaletteCommand, commandSegments } from "../lib/paletteCommands";
import { type RowGroup, type SearchRow, groupRows, rowLabel, searchRow } from "../lib/searchRows";
import type { PaletteCommands } from "../state/paletteCommands";
import type { Search } from "../state/search";
import { Kbd } from "./Kbd";

/** Props for {@link SearchPalette}. */
export interface SearchPaletteProps {
  /** The search state. */
  search: Search;
  /** The plugin commands: the preview of the active one and the message of a failed run. */
  commands: PaletteCommands;
  /** Today, for the labels of the blocks that todo hits are linked to. */
  today: DateString;
}

/**
 * Whether `e` types a character (not a shortcut, not Space, which scrolls the
 * focused details pane).
 */
function isTypedCharacter(e: KeyboardEvent): boolean {
  return [...e.key].length === 1 && e.key !== " " && !e.ctrlKey && !e.metaKey && !e.altKey;
}

/** Text with its match in bold (`<mark>`, styled without a background). */
function Highlighted(props: { segments: Segment[] }): JSX.Element {
  return (
    <For each={props.segments}>{(piece) => (piece.match ? <mark>{piece.text}</mark> : <>{piece.text}</>)}</For>
  );
}

/** One result row: a glyph, the highlighted title, the line under it and the note excerpt. Its accessible name is the plain text of all of them. */
function SearchOption(props: {
  id: string;
  row: SearchRow;
  active: boolean;
  onHover: () => void;
  onPick: () => void;
}): JSX.Element {
  return (
    <div
      id={props.id}
      class={classNames("palette-option", props.active && "palette-option-active")}
      role="option"
      aria-selected={props.active}
      aria-label={rowLabel(props.row)}
      onMouseMove={props.onHover}
      onClick={props.onPick}
    >
      <span
        class={classNames(
          "palette-glyph",
          props.row.kind === "todo" && "palette-glyph-todo",
          props.row.done && "palette-glyph-done",
        )}
        aria-hidden="true"
      />
      <span class="palette-title" aria-hidden="true">
        <Highlighted segments={props.row.title} />
      </span>
      <span class="palette-sub" aria-hidden="true">
        {props.row.sub}
      </span>
      <Show when={props.row.note}>
        {(note) => (
          <span class="palette-note" aria-hidden="true">
            <Highlighted segments={note()} />
          </span>
        )}
      </Show>
    </div>
  );
}

/**
 * One command row (design 2d): the highlighted label, the plugin it comes from
 * in mono, and, on the active row only, the plugin's summary of what it would
 * do and ↵. Its accessible name is `Plugin: Label`; the summary is read from
 * the live region the field is described by.
 */
function CommandOption(props: {
  id: string;
  command: PaletteCommand;
  query: string;
  active: boolean;
  summary: string | null;
  onHover: () => void;
  onPick: () => void;
}): JSX.Element {
  return (
    <div
      id={props.id}
      class={classNames("palette-option", "palette-option-command", props.active && "palette-option-active")}
      role="option"
      aria-selected={props.active}
      aria-label={`${props.command.pluginName}: ${props.command.label}`}
      onMouseMove={props.onHover}
      onClick={props.onPick}
    >
      <span class="palette-title" aria-hidden="true">
        <Highlighted segments={commandSegments(props.command.label, props.query)} />
      </span>
      <span class="palette-plugin" aria-hidden="true">
        {props.command.pluginName}
      </span>
      <span class="palette-summary" aria-hidden="true">
        {props.active ? props.summary : null}
      </span>
      <span class="palette-run" aria-hidden="true">
        {props.active ? "↵" : ""}
      </span>
    </div>
  );
}

/**
 * What the preview has besides the summary (the row shows that): the detail
 * lines, or the plugin's refusal or the error in its words. Muted mono text under the
 * list, not another option. It collapses when empty. The refusal line is the live
 * region (polite, whole), so it is announced when it comes; the details are not.
 * With content it can take focus (Tab from the field), to be read line by line.
 */
function CommandDetails(props: { id: string; commands: PaletteCommands; ref: (el: HTMLDivElement) => void }): JSX.Element {
  const view = () => props.commands.view();
  const details = () => {
    const v = view();
    return v.status === "ready" ? v.details : [];
  };
  const problem = () => {
    const v = view();
    return v.status === "refused" || v.status === "error" ? v : null;
  };
  const hasContent = () => details().length > 0 || problem() !== null;
  return (
    <div
      ref={props.ref}
      id={props.id}
      class={classNames("palette-preview", !hasContent() && "palette-preview-empty")}
      role="group"
      aria-label="Preview details"
      tabindex={hasContent() ? 0 : -1}
    >
      <p
        class={classNames("palette-preview-note", problem()?.status === "error" && "palette-preview-error")}
        aria-live="polite"
        aria-atomic="true"
      >
        {problem()?.message}
      </p>
      <Show when={details().length > 0}>
        <ul class="palette-preview-details">
          <For each={details()}>{(line) => <li>{line}</li>}</For>
        </ul>
      </Show>
    </div>
  );
}

/** The "Commands" group of the list: the plugin commands that fit what is on screen, first in the option order. */
function CommandGroup(props: {
  search: Search;
  commands: PaletteCommands;
  listId: string;
  optionId: (index: number) => string;
}): JSX.Element {
  const labelId = `${props.listId}-commands`;
  return (
    <Show when={props.search.commands().length > 0}>
      <div class="palette-group" role="group" aria-labelledby={labelId}>
        <div id={labelId} class="palette-label">
          Commands
        </div>
        <For each={props.search.commands()}>
          {(command, index) => (
            <CommandOption
              id={props.optionId(index())}
              command={command}
              query={props.search.query()}
              active={index() === props.search.active()}
              summary={props.commands.summary()}
              onHover={() => props.search.setActive(index())}
              onPick={() => props.search.pick(index())}
            />
          )}
        </For>
      </div>
    </Show>
  );
}

/** The "Items" or "Todos" group of the list; its options follow the commands in the option order. */
function ItemGroup(props: {
  search: Search;
  section: RowGroup;
  listId: string;
  optionId: (index: number) => string;
}): JSX.Element {
  const labelId = `${props.listId}-group-${props.section.start}`;
  const first = () => props.search.commands().length + props.section.start;
  return (
    <div class="palette-group" role="group" aria-labelledby={labelId}>
      <div id={labelId} class="palette-label">
        {props.section.kind === "item" ? "Items" : "Todos"}
      </div>
      <For each={props.section.rows}>
        {(row, offset) => {
          const index = () => first() + offset();
          return (
            <SearchOption
              id={props.optionId(index())}
              row={row}
              active={index() === props.search.active()}
              onHover={() => props.search.setActive(index())}
              onPick={() => props.search.pick(index())}
            />
          );
        }}
      </For>
    </div>
  );
}

/** The key hints under the palette; decoration only, so hidden from screen readers. */
function PaletteFooter(props: { search: Search }): JSX.Element {
  return (
    <div class="palette-foot" aria-hidden="true">
      <span>
        <Kbd>↑</Kbd>
        <Kbd>↓</Kbd>move
      </span>
      <span>
        <Kbd>↵</Kbd>
        {props.search.activeCommand() ? "run" : "open"}
      </span>
      <Show when={props.search.activeCommand()}>
        <span>
          <Kbd>Tab</Kbd>preview first
        </span>
      </Show>
      <Show when={props.search.commands().length > 0}>
        <span class="palette-foot-note">Commands come from your plugins</span>
      </Show>
    </div>
  );
}

/**
 * The search palette (⌘K, design 2d): a centred card over a dimmed overlay
 * with the query field on top and the hits below.
 *
 * It is a modal dialog with the combobox pattern: the field has
 * `role="combobox"` and `aria-controls` the listbox, `aria-expanded` says
 * whether there are hits, and `aria-activedescendant` names the active
 * option, so focus never leaves the field. Keys in the dialog: ↑ / ↓ move the
 * active hit, Enter opens it, Escape closes the palette and returns focus to
 * where it was (the event stops here, so the global Escape does not act too),
 * Tab stays inside. A click on the overlay closes it too.
 *
 * Plugin commands that fit what is on screen (D57 in `docs/decisions.md`)
 * are listed first under a "Commands" heading, each with its plugin's name;
 * the active one shows the plugin's summary on its row (read from a live region
 * the field is described by) and any detail lines or refusal in a pane under
 * the list. Enter or a click runs it (see `createPaletteCommands`). Tab asks
 * for the preview at once and moves focus to the pane to read it; Tab again,
 * the arrows, or typing a character return focus to the field.
 *
 * Items show a plan outline glyph and todos a ring. Ghost proposals and a
 * filled glyph for an item with an actual are not built (see
 * `ROADMAP.md`).
 */
export function SearchPalette(props: SearchPaletteProps) {
  return (
    <Show when={props.search.open()}>
      <PaletteDialog search={props.search} commands={props.commands} today={props.today} />
    </Show>
  );
}

/** The open palette; mounted only while the search is open. */
function PaletteDialog(props: SearchPaletteProps) {
  const search = () => props.search;
  const listId = createUniqueId();
  const previewId = `${listId}-preview`;
  const summaryId = `${listId}-summary`;
  const optionId = (index: number) => `${listId}-option-${index}`;
  let input: HTMLInputElement | undefined;
  let dialog: HTMLDivElement | undefined;
  let details: HTMLDivElement | undefined;
  let pressedOnOverlay = false;

  const rows = createMemo(() => search().hits().map((hit) => searchRow(hit, props.today)));
  /** The rows under their "Items" and "Todos" headings. */
  const sections = createMemo(() => groupRows(rows()));
  const total = () => search().commands().length + search().hits().length;
  const activeId = () => (total() > 0 ? optionId(search().active()) : undefined);

  // A failed run's message goes when the query changes (the active command changing clears it too).
  createEffect(on(() => search().query(), () => props.commands.clearError(), { defer: true }));
  // The active command's preview is prepared while it is active; closing the palette forgets it.
  createEffect(() => props.commands.follow(search().activeCommand()));
  onCleanup(props.commands.reset);

  // Every open (also ⌘K while open) selects the text and focuses the field.
  createEffect(() => {
    search().shown();
    input?.select();
    input?.focus();
  });
  // The active option stays in view while the arrows move it.
  createEffect(() => {
    const id = activeId();
    if (id) document.getElementById(id)?.scrollIntoView?.({ block: "nearest" });
  });

  const detailsFocused = () => document.activeElement === details;

  /** Tab: back to the field from the details; with a command active, its preview at once and then its details; else the focus trap. */
  const onTab = (e: KeyboardEvent) => {
    if (!dialog) return;
    if (detailsFocused()) {
      e.preventDefault();
      input?.focus();
      return;
    }
    const command = search().activeCommand();
    if (e.shiftKey || !command) return trapTab(e, dialog);
    // "Preview first": the preview now, without the pause, and focus on its details if it has any.
    e.preventDefault();
    void props.commands.previewNow().then(() => {
      // The user may have moved to another entry while the plugin answered: the details are not for that one.
      if (search().activeCommand()?.key !== command.key) return;
      if (details && details.tabIndex === 0) details.focus();
    });
  };

  /** A character typed while the details have focus belongs to the query: back to the field, appended. */
  const typeIntoField = (e: KeyboardEvent) => {
    e.preventDefault();
    input?.focus();
    search().setQuery(search().query() + e.key);
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.isComposing) return;
    switch (e.key) {
      case "Escape":
        e.preventDefault();
        e.stopPropagation();
        search().hide();
        return;
      case "ArrowDown":
      case "ArrowUp":
        e.preventDefault();
        if (detailsFocused()) input?.focus(); // the details may go with the next entry
        search().move(e.key === "ArrowDown" ? 1 : -1);
        return;
      case "Enter":
        e.preventDefault();
        search().pick();
        return;
      case "Tab":
        return onTab(e);
      default:
        if (detailsFocused() && isTypedCharacter(e)) typeIntoField(e);
    }
  };

  return (
    <div
      class="palette-overlay"
      onMouseDown={(e) => (pressedOnOverlay = e.target === e.currentTarget)}
      onClick={(e) => {
        // A press that began in the card and ended on the overlay (a drag out of the field) is not a click on it.
        if (pressedOnOverlay && e.target === e.currentTarget) search().hide();
      }}
    >
      <div
        ref={dialog}
        class="palette"
        role="dialog"
        aria-modal="true"
        aria-label="Search"
        aria-busy={props.commands.running()}
        on:keydown={onKeyDown}
        // Clicking the card's text must not take focus from the field.
        onMouseDown={(e) => {
          if (e.target !== input) e.preventDefault();
        }}
      >
        <div class="palette-head">
          <input
            ref={input}
            class="palette-input"
            type="text"
            role="combobox"
            aria-label="Search"
            aria-autocomplete="list"
            aria-expanded={total() > 0}
            aria-controls={listId}
            aria-describedby={summaryId}
            aria-activedescendant={activeId()}
            placeholder={search().canRunCommands() ? "Search or run a command" : "Search items, notes and todos"}
            autocomplete="off"
            spellcheck={false}
            value={search().query()}
            onInput={(e) => search().setQuery(e.currentTarget.value)}
          />
          <Kbd aria-hidden="true">Esc</Kbd>
        </div>
        <div class="palette-body">
          <Show when={search().message()}>{(message) => <p class="palette-message" role="status">{message()}</p>}</Show>
          <Show when={search().error() ?? props.commands.error()}>
            {(message) => (
              <p class="palette-message palette-error" role="alert">
                {message()}
              </p>
            )}
          </Show>
          <div id={listId} class="palette-list" role="listbox" aria-label="Results" hidden={total() === 0}>
            <CommandGroup search={search()} commands={props.commands} listId={listId} optionId={optionId} />
            <For each={sections()}>
              {(section) => <ItemGroup search={search()} section={section} listId={listId} optionId={optionId} />}
            </For>
          </div>
        </div>
        {/* What a screen reader hears of the summary the active row shows (the row is hidden from it): polite, read whole. */}
        <div id={summaryId} class="visually-hidden" aria-live="polite" aria-atomic="true">
          {props.commands.summary()}
        </div>
        <CommandDetails id={previewId} commands={props.commands} ref={(el) => (details = el)} />
        <PaletteFooter search={search()} />
      </div>
    </div>
  );
}
