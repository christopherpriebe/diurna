import { For, type JSX, Show, createEffect, createMemo, createUniqueId, on, onCleanup } from "solid-js";
import { classNames } from "../lib/classNames";
import type { CopyOffer } from "../lib/copyDays";
import { type DateString, formatDayTitle } from "../lib/dates";
import { trapTab } from "../lib/focus";
import type { Segment } from "../lib/highlight";
import { type PaletteCommand, commandSegments } from "../lib/paletteCommands";
import { type Place, placeCaps } from "../lib/places";
import { type SearchRow, groupRows, proposalRow, rowLabel, searchRow } from "../lib/searchRows";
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
  /** Whether the single-character shortcuts work: the "Go to" rows show their key caps only then (D109, D115). Defaults to on. */
  singleKeys?: boolean;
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
          props.row.kind === "proposal" && "palette-glyph-proposal",
          props.row.done && "palette-glyph-done",
          props.row.actual && "palette-glyph-actual",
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

/** The "Go to <date>" row for a typed date: its accessible name is the text on it. */
function JumpOption(props: { id: string; date: DateString; active: boolean; onHover: () => void; onPick: () => void }): JSX.Element {
  return (
    <div
      id={props.id}
      class={classNames("palette-option", "palette-option-jump", props.active && "palette-option-active")}
      role="option"
      aria-selected={props.active}
      aria-label={`Go to ${formatDayTitle(props.date)}`}
      onMouseMove={props.onHover}
      onClick={props.onPick}
    >
      <span class="palette-title" aria-hidden="true">
        Go to <mark>{formatDayTitle(props.date)}</mark>
      </span>
      <span class="palette-run" aria-hidden="true">
        {props.active ? "↵" : ""}
      </span>
    </div>
  );
}

/** The "Go to" group of the list: one row, first in the option order, when the query is a date. */
function JumpGroup(props: { search: Search; listId: string; optionId: (index: number) => string }): JSX.Element {
  const labelId = `${props.listId}-jump`;
  return (
    <Show when={props.search.jump()}>
      {(date) => (
        <div class="palette-group" role="group" aria-labelledby={labelId}>
          <div id={labelId} class="palette-label">
            Date
          </div>
          <JumpOption
            id={props.optionId(0)}
            date={date()}
            active={props.search.jumpActive()}
            onHover={() => props.search.setActive(0)}
            onPick={() => props.search.pick(0)}
          />
        </div>
      )}
    </Show>
  );
}

/** The "Copy" row for a typed "copy to <date>": its accessible name is the text on it. */
function CopyOption(props: { id: string; offer: CopyOffer; active: boolean; onHover: () => void; onPick: () => void }): JSX.Element {
  return (
    <div
      id={props.id}
      class={classNames("palette-option", "palette-option-jump", props.active && "palette-option-active")}
      role="option"
      aria-selected={props.active}
      aria-label={props.offer.label}
      onMouseMove={props.onHover}
      onClick={props.onPick}
    >
      <span class="palette-title" aria-hidden="true">
        {props.offer.label}
      </span>
      <span class="palette-run" aria-hidden="true">
        {props.active ? "↵" : ""}
      </span>
    </div>
  );
}

/** The "Copy" group of the list: one row, first in the option order, when the query asks for a copy (D96). */
function CopyGroup(props: { search: Search; listId: string; optionId: (index: number) => string }): JSX.Element {
  const labelId = `${props.listId}-copy`;
  return (
    <Show when={props.search.copy()}>
      {(offer) => (
        <div class="palette-group" role="group" aria-labelledby={labelId}>
          <div id={labelId} class="palette-label">
            Copy
          </div>
          <CopyOption
            id={props.optionId(0)}
            offer={offer()}
            active={props.search.copyActive()}
            onHover={() => props.search.setActive(0)}
            onPick={() => props.search.pick(0)}
          />
        </div>
      )}
    </Show>
  );
}

/** How many entries the "Go to" or "Copy" row puts before the commands: `1` for a date or a copy, else `0`. */
const jumpOffset = (search: Search) => (search.jump() || search.copy() ? 1 : 0);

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
  const first = () => jumpOffset(props.search);
  return (
    <Show when={props.search.commands().length > 0}>
      <div class="palette-group" role="group" aria-labelledby={labelId}>
        <div id={labelId} class="palette-label">
          Commands
        </div>
        <For each={props.search.commands()}>
          {(command, index) => (
            <CommandOption
              id={props.optionId(first() + index())}
              command={command}
              query={props.search.query()}
              active={first() + index() === props.search.active()}
              summary={props.commands.summary()}
              onHover={() => props.search.setActive(first() + index())}
              onPick={() => props.search.pick(first() + index())}
            />
          )}
        </For>
      </div>
    </Show>
  );
}

/** What a screen reader hears when `more` hits were left out (D128); empty when none were. The line on screen says the same in fewer words. */
function moreAnnouncement(more: number): string {
  return more > 0 ? `${more} more results. Keep typing to narrow them.` : "";
}

/** The heading of each kind of row group. */
const GROUP_LABELS: Record<SearchRow["kind"], string> = { item: "Items", todo: "Todos", proposal: "Proposals" };

/**
 * A group of result rows under its heading ("Items", "Todos" or "Proposals"); `first` is the index of its first option. With `more` above `0`
 * (the last group of the hits, when the backend left hits out, D128) the line "N more — keep typing" follows its last row: muted text, not an
 * option (it has no index and is never active). It is hidden from assistive tech: a listbox's groups may own only options, and a live region
 * inside it is announced unreliably, so the palette announces the same fact from a live region outside the listbox ({@link moreAnnouncement}).
 */
function ItemGroup(props: {
  search: Search;
  kind: SearchRow["kind"];
  rows: SearchRow[];
  first: number;
  more?: number;
  listId: string;
  optionId: (index: number) => string;
}): JSX.Element {
  const labelId = `${props.listId}-group-${props.kind}-${props.first}`;
  return (
    <div class="palette-group" role="group" aria-labelledby={labelId}>
      <div id={labelId} class="palette-label">
        {GROUP_LABELS[props.kind]}
      </div>
      <For each={props.rows}>
        {(row, offset) => {
          const index = () => props.first + offset();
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
      <Show when={(props.more ?? 0) > 0}>
        <p class="palette-more" aria-hidden="true">
          {props.more} more — keep typing
        </p>
      </Show>
    </div>
  );
}

/**
 * One "Go to" row (design 2d): the highlighted label and the key caps of its
 * shortcut at the right. Its accessible name is the label; the caps are
 * decoration (the shortcut is also listed in Settings → Keyboard).
 */
function PlaceOption(props: {
  id: string;
  place: Place;
  query: string;
  singleKeys: boolean;
  active: boolean;
  onHover: () => void;
  onPick: () => void;
}): JSX.Element {
  return (
    <div
      id={props.id}
      class={classNames("palette-option", "palette-option-jump", props.active && "palette-option-active")}
      role="option"
      aria-selected={props.active}
      aria-label={props.place.label}
      onMouseMove={props.onHover}
      onClick={props.onPick}
    >
      <span class="palette-title" aria-hidden="true">
        <Highlighted segments={commandSegments(props.place.label, props.query)} />
      </span>
      <span class="palette-keys" aria-hidden="true">
        <For each={placeCaps(props.place, props.singleKeys)}>{(cap) => <Kbd>{cap}</Kbd>}</For>
      </span>
    </div>
  );
}

/** The "Go to" group of the list (D115): the places the query finds, after the proposals. */
function PlaceGroup(props: { search: Search; singleKeys: boolean; listId: string; optionId: (index: number) => string }): JSX.Element {
  const labelId = `${props.listId}-places`;
  return (
    <Show when={props.search.places().length > 0}>
      <div class="palette-group" role="group" aria-labelledby={labelId}>
        <div id={labelId} class="palette-label">
          Go to
        </div>
        <For each={props.search.places()}>
          {(place, offset) => {
            const index = () => props.search.placesAt() + offset();
            return (
              <PlaceOption
                id={props.optionId(index())}
                place={place}
                query={props.search.query()}
                singleKeys={props.singleKeys}
                active={index() === props.search.active()}
                onHover={() => props.search.setActive(index())}
                onPick={() => props.search.pick(index())}
              />
            );
          }}
        </For>
      </div>
    </Show>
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
        {props.search.activeCommand()
          ? "run"
          : props.search.jumpActive() || props.search.activePlace()
            ? "go"
            : props.search.copyActive()
              ? "copy"
              : "open"}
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
 * A query that is wholly a date ("dec 3", see `lib/jumpDate`) puts a "Go to
 * Thu, Dec 3, 2026" row before everything else (D88), active at first, so
 * Enter selects that date and closes the palette; the hits stay below it.
 * A query like "copy to fri" (`lib/copyDays`, D96) puts a "Copy Wed, Oct 14 to
 * Fri, Oct 16" row in the same place; Enter makes the copy.
 *
 * The backend gives at most 200 hits (D128). When it left some out, the last
 * group of the hits ends with the muted line "N more — keep typing": text for
 * the eye (hidden from assistive tech, announced from a live region outside the
 * listbox), not an option, so the arrows and Enter never reach it.
 *
 * Items show a plan outline glyph, filled solid when the hit's occurrence has
 * an actual (outline = plan, solid ink = what happened), and todos a ring.
 * Ghost proposals whose title matches follow under "Proposals" with the dashed
 * glyph of the grid and `Proposal · Sat 9am` on the row (D114, design 2d);
 * Enter shows the proposal's week and opens its card. Under them a "Go to"
 * group (D115) offers the Settings sections, Today and the views that the
 * query names, each with the key caps of its shortcut.
 */
export function SearchPalette(props: SearchPaletteProps) {
  return (
    <Show when={props.search.open()}>
      <PaletteDialog search={props.search} commands={props.commands} today={props.today} singleKeys={props.singleKeys} />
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
  /** The rows of the proposals the query finds, which follow the hits. */
  const proposalRows = createMemo(() => search().proposals().map((match) => proposalRow(match, props.today)));
  const total = () => search().placesAt() + search().places().length;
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
            <JumpGroup search={search()} listId={listId} optionId={optionId} />
            <CopyGroup search={search()} listId={listId} optionId={optionId} />
            <CommandGroup search={search()} commands={props.commands} listId={listId} optionId={optionId} />
            <For each={sections()}>
              {(section, i) => (
                <ItemGroup
                  search={search()}
                  kind={section.kind}
                  rows={section.rows}
                  more={i() === sections().length - 1 ? search().more() : 0}
                  first={jumpOffset(search()) + search().commands().length + section.start}
                  listId={listId}
                  optionId={optionId}
                />
              )}
            </For>
            <Show when={proposalRows().length > 0}>
              <ItemGroup search={search()} kind="proposal" rows={proposalRows()} first={search().proposalsAt()} listId={listId} optionId={optionId} />
            </Show>
            <PlaceGroup search={search()} singleKeys={props.singleKeys ?? true} listId={listId} optionId={optionId} />
          </div>
        </div>
        {/* What a screen reader hears of the "N more" line (hidden from it, as it cannot sit in the listbox): polite, read whole, a region that stays so a change of its text is announced. */}
        <div class="visually-hidden" aria-live="polite" aria-atomic="true">
          {moreAnnouncement(search().more())}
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
