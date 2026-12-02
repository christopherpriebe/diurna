import { For, Show, createSignal, createUniqueId } from "solid-js";
import { unwrap } from "solid-js/store";
import type { CellValue, CollectionDef, Entry, FieldValue, Problem } from "../lib/api";
import { describedByIds } from "../lib/aria";
import { draftFields, draftOf, fieldAsColumn, problemsFor, unclaimedProblems } from "../lib/collections";
import { rowsSpecOf } from "../lib/fieldKinds";
import { useCollections } from "../state/collections";
import { Button } from "./Button";
import { RowCell } from "./RowCell";

/** Props for {@link EntryForm}. */
export interface EntryFormProps {
  /** The collection the entry belongs to. */
  def: CollectionDef;
  /** The entry being edited; `null` for a new one. */
  entry: Entry | null;
  /** Values a new entry starts with (its title typed into a picker, say). */
  initial?: Readonly<Record<string, FieldValue>>;
  /** The entry was stored (the form closes). */
  onDone: (entry: Entry) => void;
  /** The user gave up (the form closes). */
  onCancel: () => void;
}

/**
 * The fields of one collection entry, each with the cell control its kind
 * needs (the same controls as a table row: select, chips, numbers, an entry
 * picker for `ref`), and Save and Cancel. Nothing is sent until Save; the
 * backend then checks the whole entry (the field definitions, `unique`, the
 * plugin's validator) and a refusal is written under the field it is about,
 * or above the buttons when it is about the entry as a whole. The title field
 * is required. A field that is a table is not edited here.
 */
export function EntryForm(props: EntryFormProps) {
  const collections = useCollections();
  const id = createUniqueId();
  const [draft, setDraft] = createSignal<Record<string, FieldValue | undefined>>({
    ...props.initial,
    ...draftOf(props.entry && unwrap(props.entry)),
  });
  const [problems, setProblems] = createSignal<readonly Problem[]>([]);
  const [message, setMessage] = createSignal<string | null>(null);
  const [refused, setRefused] = createSignal<Record<string, string>>({});
  const [saving, setSaving] = createSignal(false);

  const set = (key: string, value: CellValue | null) =>
    setDraft((held) => ({ ...held, [key]: value === null ? undefined : (value as FieldValue) }));
  /** What is wrong with the field `key`: what its control refused, then what the backend said. */
  const errorsOf = (key: string): string[] => {
    const refusal = refused()[key];
    return [...(refusal ? [refusal] : []), ...problemsFor(problems(), key).map((p) => p.message)];
  };

  const save = async () => {
    if (Object.keys(refused()).length > 0) return;
    setSaving(true);
    const result = await collections.put(props.def.id, props.entry?.key ?? null, draftFields(props.def, draft()));
    setSaving(false);
    if ("ok" in result) props.onDone(result.ok);
    else {
      setProblems(result.problems);
      setMessage(result.problems.length === 0 || unclaimedProblems(result.problems).length > 0 ? result.invalid : null);
    }
  };

  return (
    <div class="ef" role="group" aria-label={props.entry ? "Edit entry" : "New entry"}>
      <For each={props.def.fields}>
        {(field) => {
          const errorId = `${id}-${field.key}-error`;
          const errors = () => errorsOf(field.key);
          return (
            <div class="ef-field">
              <span class="ef-label" aria-hidden="true">
                {field.label}
              </span>
              <Show
                when={rowsSpecOf(field.kind) === null}
                fallback={<span class="st-hint">A table can't be edited here.</span>}
              >
                <RowCell
                  column={fieldAsColumn(field)}
                  value={draft()[field.key] as CellValue | undefined}
                  name={field.label}
                  required={field.key === props.def.title}
                  invalid={errors().length > 0}
                  describedBy={describedByIds(errors().length > 0 && errorId)}
                  disabled={saving()}
                  onChange={(value) => set(field.key, value)}
                  onRefused={(text) =>
                    setRefused((held) => {
                      const { [field.key]: _gone, ...rest } = held;
                      return text === null ? rest : { ...rest, [field.key]: text };
                    })
                  }
                />
              </Show>
              <Show when={field.help}>{(help) => <span class="st-hint">{help()}</span>}</Show>
              <Show when={errors().length > 0}>
                <span class="st-error" id={errorId} role="alert">
                  {errors().join(" ")}
                </span>
              </Show>
            </div>
          );
        }}
      </For>
      <Show when={message()}>
        {(text) => (
          <p class="st-error" role="alert">
            {text()}
          </p>
        )}
      </Show>
      <div class="ef-actions">
        <Button size="sm" variant="primary" disabled={saving()} onClick={() => void save()}>
          Save
        </Button>
        <Button size="sm" variant="ghost" disabled={saving()} onClick={props.onCancel}>
          Cancel
        </Button>
      </div>
    </div>
  );
}
