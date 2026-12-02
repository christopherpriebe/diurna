import { For, Show, createEffect, createSignal, createUniqueId, on } from "solid-js";
import type { Entry } from "../lib/api";
import { MISSING_ENTRY, entryDisambiguator, entryTitle, hasTitle, matchEntries } from "../lib/collections";
import { useCollections } from "../state/collections";
import { EntryForm } from "./EntryForm";

/** What the button says when the entries cannot be loaded. */
export const UNAVAILABLE = "Unavailable";

/** Props for {@link RefPicker}. */
export interface RefPickerProps {
  /** The id of the collection whose entries are offered. */
  collection: string;
  /** The key of the picked entry; `null` when none is picked. */
  value: string | null;
  /** Accessible name of the button, such as `Target level, plan`. */
  name: string;
  /** What the button says while nothing is picked. */
  placeholder?: string;
  /** No pick is possible now. */
  disabled?: boolean;
  /** The value is marked as refused. */
  invalid?: boolean;
  /** Id of the element that describes the picker (its error). */
  describedBy?: string;
  /** The user picked an entry (its key) or cleared the pick (`null`). */
  onChange: (key: string | null) => void;
}

/**
 * Picks the entry a `ref` field or cell points at: a button with the picked
 * entry's title opens a searchable list of the entries of the referenced
 * collection (by title, in the user's order). ↓ or ↑ on the button opens the
 * list. The search box keeps the focus (an editable combobox): typing narrows
 * the list, ↓ and ↑ move the active option (named by `aria-activedescendant`
 * and marked `aria-selected`, the listbox's "highlighted" state), Enter picks
 * it (the first match until the arrows move it), Escape closes and gives the
 * focus back. The entry picked now is marked "✓ current" in the list. "Clear"
 * empties the pick.
 *
 * Titles need not be unique (level names are not): when another entry has the
 * same title, both show the value of the collection's `unique` field beside it
 * (`Bloodbath #10565740`). When no entry has the title typed in the search box
 * the list ends with "Add “title”": it opens the collection's entry form
 * inline with the title filled in, and saving it picks the new entry (two undo
 * steps: the entry, then the pick).
 *
 * A picked key whose entry is no longer in the collection (it was deleted; the
 * reference was kept, D54) reads "Missing entry" in the danger tone, with the
 * key in its tooltip, and stays until the user picks another entry or clears
 * it. While the entries load the list says so; when they cannot be loaded the
 * button reads "Unavailable" and the list says why.
 */
export function RefPicker(props: RefPickerProps) {
  const collections = useCollections();
  const id = createUniqueId();
  const [open, setOpen] = createSignal(false);
  const [query, setQuery] = createSignal("");
  const [active, setActive] = createSignal(0);
  const [adding, setAdding] = createSignal(false);
  let root: HTMLDivElement | undefined;
  let button: HTMLButtonElement | undefined;
  let search: HTMLInputElement | undefined;

  const entries = () => collections.entries(props.collection);
  const def = () => collections.def(props.collection);
  const titleDef = () => def() ?? { title: "" };
  const loadError = () => collections.loadError(props.collection);
  // Reading the entries starts their load, so a picker that shows nothing yet still knows whether it can open.
  const picked = () => {
    const held = entries();
    return props.value === null ? undefined : held?.find((e) => e.key === props.value);
  };
  /** The key points at nothing: the entries are loaded and it is not among them. */
  const missing = () => props.value !== null && entries() !== undefined && picked() === undefined;
  const unavailable = () => loadError() !== null && entries() === undefined;
  /** What tells `entry` from another of the same title. */
  const tag = (entry: Entry) => entryDisambiguator(entry, def() ?? { title: "", unique: [] }, entries() ?? []);
  const shown = () => {
    const entry = picked();
    if (entry) return entryTitle(entry, titleDef());
    if (missing()) return MISSING_ENTRY;
    if (unavailable()) return UNAVAILABLE;
    return props.value === null ? (props.placeholder ?? "Choose") : "…";
  };
  const matches = () => matchEntries(entries() ?? [], titleDef(), query());
  /** The title typed in the search box can be added as a new entry (even when an entry has that title: names are not unique, the entry's unique field is what guards real duplicates). */
  const canAdd = () => def() !== undefined && query().trim() !== "";
  /** "Add" words itself as another one when an entry already has the title. */
  const addLabel = () => `${hasTitle(entries() ?? [], titleDef(), query()) ? "Add another" : "Add"} “${query().trim()}”`;
  /** The options the arrows move over: the matching entries, then Add. */
  const optionCount = () => matches().length + (canAdd() ? 1 : 0);
  const activeIndex = () => Math.min(active(), optionCount() - 1);
  /** Add is the active option: the last one, once the arrows (or no match) have brought it there. */
  const addActive = () => canAdd() && activeIndex() === matches().length;
  const optionId = (key: string) => `${id}-${key}`;
  const addId = `${id}-add`;
  const activeKey = () => (addActive() ? undefined : matches()[activeIndex()]?.key);
  const activeId = () => (addActive() ? addId : activeKey() === undefined ? undefined : optionId(activeKey() as string));
  // The first match is active again whenever the search changes.
  createEffect(on(query, () => setActive(0), { defer: true }));

  const openList = () => {
    setActive(0);
    setOpen(true);
    queueMicrotask(() => search?.focus());
  };
  const close = (focusButton: boolean) => {
    setOpen(false);
    setAdding(false);
    setQuery("");
    if (focusButton) button?.focus();
  };
  const choose = (key: string | null) => {
    close(true);
    if (key !== props.value) props.onChange(key);
  };
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Escape" && open()) {
      e.preventDefault();
      e.stopPropagation();
      close(true);
    }
  };
  const startAdding = () => {
    setAdding(true);
    // The title is filled in: the first field still empty (the Level ID) takes the focus.
    queueMicrotask(() => {
      const fields = [...(root?.querySelectorAll<HTMLInputElement>(".ef input, .ef select, .ef textarea") ?? [])];
      (fields.find((f) => f.value === "") ?? fields[0])?.focus();
    });
  };
  const onSearchKeyDown = (e: KeyboardEvent) => {
    const count = optionCount();
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      if (count > 0) setActive(Math.max(0, Math.min(count - 1, activeIndex() + (e.key === "ArrowDown" ? 1 : -1))));
    } else if (e.key === "Enter") {
      e.preventDefault();
      const key = activeKey();
      if (key !== undefined) choose(key);
      else if (addActive()) startAdding();
    }
  };
  /** Cancel in the entry form: back to the list, with the focus on the search box. */
  const cancelAdding = () => {
    setAdding(false);
    search?.focus();
  };
  const onFocusOut = (e: FocusEvent) => {
    if (!open()) return;
    const next = e.relatedTarget as Node | null;
    if (next !== null) {
      if (!root?.contains(next)) close(false);
      return;
    }
    // Hiding the search row while the form opens drops the focus for a moment: not a reason to close.
    if (adding()) return;
    // The focus went nowhere. That is also what removing the focused element does (the form's Cancel button
    // leaving with the form), before the code that moves the focus on has run: judge where it ended up.
    queueMicrotask(() => {
      if (open() && !root?.contains(document.activeElement)) close(false);
    });
  };

  return (
    <div class="rp" ref={root} onKeyDown={onKeyDown} onFocusOut={onFocusOut}>
      <button
        ref={button}
        type="button"
        class="input rp-button"
        classList={{ "rp-missing": missing(), "rp-empty": props.value === null }}
        aria-label={props.name}
        aria-haspopup="listbox"
        aria-expanded={open()}
        aria-controls={open() ? id : undefined}
        aria-describedby={props.describedBy}
        aria-invalid={props.invalid || missing() ? "true" : undefined}
        title={missing() ? `This entry no longer exists (${props.value}). Pick another or clear it.` : undefined}
        disabled={props.disabled}
        onClick={() => (open() ? close(false) : openList())}
        onKeyDown={(e) => {
          if ((e.key === "ArrowDown" || e.key === "ArrowUp") && !open()) {
            e.preventDefault();
            openList();
          }
        }}
      >
        {shown()}
        <Show when={picked() && tag(picked() as Entry)}>{(text) => <span class="rp-secondary"> {text()}</span>}</Show>
      </button>
      <Show when={open()}>
        <div class="rp-panel" id={id}>
          <Show when={!adding()}>
            <input
              ref={search}
              type="search"
              class="input rp-search"
              role="combobox"
              aria-expanded="true"
              aria-controls={`${id}-list`}
              aria-activedescendant={activeId()}
              aria-label={`Search ${props.name}`}
              placeholder="Search"
              value={query()}
              onInput={(e) => setQuery(e.currentTarget.value)}
              onKeyDown={onSearchKeyDown}
            />
            <Show when={loadError()}>{(message) => <p class="rp-note" role="alert">{UNAVAILABLE}: {message()}</p>}</Show>
            <ul class="rp-list" id={`${id}-list`} role="listbox" aria-label={`${props.name}, entries`}>
              <For each={matches()}>
                {(entry) => (
                  <li role="presentation">
                    <button
                      type="button"
                      role="option"
                      id={optionId(entry.key)}
                      class="rp-option"
                      tabIndex={-1}
                      aria-selected={entry.key === activeKey()}
                      onMouseDown={(e) => e.preventDefault()}
                      onClick={() => choose(entry.key)}
                    >
                      <span class="rp-title">
                        {entryTitle(entry, titleDef())}
                        <Show when={tag(entry)}>{(text) => <span class="rp-secondary"> {text()}</span>}</Show>
                      </span>
                      <Show when={entry.key === props.value}>
                        <span class="rp-current">
                          <span aria-hidden="true">✓</span> current
                        </span>
                      </Show>
                    </button>
                  </li>
                )}
              </For>
              <Show when={canAdd()}>
                <li role="presentation">
                  <button
                    type="button"
                    role="option"
                    id={addId}
                    class="rp-option rp-add"
                    tabIndex={-1}
                    aria-selected={addActive()}
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={startAdding}
                  >
                    {addLabel()}
                  </button>
                </li>
              </Show>
            </ul>
            <Show when={entries() === undefined && !loadError()}>
              <p class="rp-note">Loading…</p>
            </Show>
            <Show when={entries() !== undefined && matches().length === 0}>
              <p class="rp-note">{(entries()?.length ?? 0) === 0 ? "No entries yet." : "No entry matches."}</p>
            </Show>
            <Show when={props.value !== null}>
              <button type="button" class="rp-clear" onMouseDown={(e) => e.preventDefault()} onClick={() => choose(null)}>
                Clear
              </button>
            </Show>
          </Show>
          <Show when={adding() ? def() : undefined}>
            {(collection) => (
              <EntryForm
                def={collection()}
                entry={null}
                initial={{ [collection().title]: { text: query().trim() } }}
                onDone={(entry) => choose(entry.key)}
                onCancel={cancelAdding}
              />
            )}
          </Show>
        </div>
      </Show>
    </div>
  );
}
