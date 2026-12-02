import { For, Show, createEffect, createSignal, on } from "solid-js";
import type { CollectionDef, Entry } from "../lib/api";
import { entryTitle } from "../lib/collections";
import { useCollections } from "../state/collections";
import { Button } from "./Button";
import { EntryForm } from "./EntryForm";

/** Props for {@link CollectionEditor}. */
export interface CollectionEditorProps {
  /** The collection, as the plugin's manifest declares it. */
  def: CollectionDef;
}

/** The entry form that is open: a new entry, or the entry with this key. */
type Open = { kind: "new" } | { kind: "edit"; key: string };

/**
 * The entries of one plugin collection (Settings → Plugins → the plugin),
 * listed by their title field in the user's order. "Add entry" opens a form
 * for a new one, an entry's title opens it for editing, "Delete" removes it
 * (the focus moves to the next entry, else to "Add entry"; ⌘Z brings it back;
 * references to a deleted entry are kept and show as missing, D54) and an
 * entry moves with "Move up" / "Move down" or Alt+↑ / Alt+↓ on its title. The
 * form reuses the field controls of the row editor. Each change is one undo
 * step on the backend; the list is read again after it. The count against the
 * collection's limit is shown, and "Add entry" is off at the limit.
 */
export function CollectionEditor(props: CollectionEditorProps) {
  const collections = useCollections();
  const [open, setOpen] = createSignal<Open | null>(null);
  const [status, setStatus] = createSignal<string | null>(null);
  const [failure, setFailure] = createSignal<string | null>(null);
  /** The key whose title button gets the focus once the list has been read again. */
  const [refocus, setRefocus] = createSignal<string | null>(null);
  let list: HTMLUListElement | undefined;
  let addButton: HTMLButtonElement | undefined;

  const entries = (): readonly Entry[] => collections.entries(props.def.id) ?? [];
  const full = () => entries().length >= props.def.max_entries;
  const titleOf = (entry: Entry) => entryTitle(entry, props.def);
  /** Whether the form of the entry `key` is open. */
  const editing = (key: string): boolean => {
    const current = open();
    return current?.kind === "edit" && current.key === key;
  };

  createEffect(
    // The order, not the array: a store keeps the array itself when it reorders it.
    on(() => entries().map((e) => e.key).join("\n"), () => {
      const key = refocus();
      if (key === null) return;
      queueMicrotask(() => {
        for (const button of list?.querySelectorAll<HTMLButtonElement>("[data-entry-title]") ?? []) {
          if (button.dataset.entryKey === key) button.focus();
        }
        setRefocus(null);
      });
    }),
  );

  const move = async (entry: Entry, to: number) => {
    setFailure(null);
    setRefocus(entry.key);
    const message = await collections.move(props.def.id, entry.key, to);
    if (message) setFailure(message);
    else setStatus(`Moved ${titleOf(entry)} to place ${to + 1} of ${entries().length}.`);
  };
  const remove = async (entry: Entry, index: number) => {
    setFailure(null);
    // The focus goes on to the entry that follows, else to "Add entry": the button that was pressed is gone.
    const next = entries()[index + 1];
    setRefocus(next?.key ?? null);
    const message = await collections.remove(props.def.id, entry.key);
    if (message) return setFailure(message);
    if (!next) queueMicrotask(() => addButton?.focus());
    if (editing(entry.key)) setOpen(null);
    setStatus(`Deleted ${titleOf(entry)}. ⌘Z brings it back.`);
  };
  const onKeyDown = (e: KeyboardEvent, entry: Entry, index: number) => {
    if (!e.altKey || (e.key !== "ArrowUp" && e.key !== "ArrowDown")) return;
    e.preventDefault();
    const to = e.key === "ArrowUp" ? index - 1 : index + 1;
    if (to >= 0 && to < entries().length) void move(entry, to);
  };
  const done = (entry: Entry) => {
    setOpen(null);
    setStatus(`Saved ${titleOf(entry)}.`);
  };

  return (
    <section class="st-block ce" aria-label={`${props.def.label} collection`}>
      <div class="st-block-head">
        <h3 class="st-eyebrow">{props.def.label}</h3>
        <span class="st-hint">
          {entries().length} of {props.def.max_entries}
        </span>
      </div>
      <Show when={collections.loadError(props.def.id)}>
        {(message) => (
          <p class="st-error" role="alert">
            Could not load the entries: {message()}
          </p>
        )}
      </Show>
      <Show when={entries().length === 0 && collections.entries(props.def.id) !== undefined}>
        <p class="st-note">No entries yet.</p>
      </Show>
      <ul class="ce-list" ref={list} aria-label={`${props.def.label} entries`}>
        <For each={entries()}>
          {(entry, index) => (
            <li class="ce-item">
              <div class="ce-row">
                <button
                  type="button"
                  class="ce-title"
                  data-entry-title
                  data-entry-key={entry.key}
                  aria-expanded={editing(entry.key)}
                  aria-keyshortcuts="Alt+ArrowUp Alt+ArrowDown"
                  onClick={() => setOpen(editing(entry.key) ? null : { kind: "edit", key: entry.key })}
                  onKeyDown={(e) => onKeyDown(e, entry, index())}
                >
                  {titleOf(entry)}
                </button>
                <span class="ce-actions">
                  <Button size="sm" variant="ghost" icon aria-label={`Move ${titleOf(entry)} up`} disabled={index() === 0} onClick={() => void move(entry, index() - 1)}>
                    ↑
                  </Button>
                  <Button
                    size="sm"
                    variant="ghost"
                    icon
                    aria-label={`Move ${titleOf(entry)} down`}
                    disabled={index() === entries().length - 1}
                    onClick={() => void move(entry, index() + 1)}
                  >
                    ↓
                  </Button>
                  <Button size="sm" variant="ghost" aria-label={`Delete ${titleOf(entry)}`} onClick={() => void remove(entry, index())}>
                    Delete
                  </Button>
                </span>
              </div>
              <Show when={editing(entry.key)}>
                <EntryForm def={props.def} entry={entry} onDone={done} onCancel={() => setOpen(null)} />
              </Show>
            </li>
          )}
        </For>
      </ul>
      <Show
        when={open()?.kind === "new"}
        fallback={
          <div class="ce-add">
            <Button ref={(el) => (addButton = el)} size="sm" disabled={full()} onClick={() => setOpen({ kind: "new" })}>
              Add entry
            </Button>
            <Show when={full()}>
              <span class="st-hint">The collection is full.</span>
            </Show>
          </div>
        }
      >
        <EntryForm def={props.def} entry={null} onDone={done} onCancel={() => setOpen(null)} />
      </Show>
      <Show when={failure()}>
        {(message) => (
          <p class="st-error" role="alert">
            {message()}
          </p>
        )}
      </Show>
      <p class="visually-hidden" role="status">
        {status()}
      </p>
    </section>
  );
}
