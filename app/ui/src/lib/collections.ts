/**
 * Collections in the interface: how an entry is named, found and edited. Pure;
 * `state/collections` loads and writes the entries and the components draw
 * them.
 *
 * An entry is named by its collection's `title` field. A `ref` field or cell
 * holds the key of an entry; the entry may have been deleted since, in which
 * case the reference is kept and shown as missing (D54).
 *
 * @module
 */
import type { CollectionDef, ColumnDef, Entry, Field, FieldDef, FieldKind, FieldValue, Problem } from "./api";

/** The text shown for a reference whose entry is gone. */
export const MISSING_ENTRY = "Missing entry";

/** The id of the collection a `ref` kind points into, or `null` for any other kind. */
export function refCollectionOf(kind: FieldKind): string | null {
  return typeof kind === "object" && "ref" in kind ? kind.ref : null;
}

/** The key a `ref` value holds, or `null` for no value (or a value of another kind). */
export function refKeyOf(value: { ref: string } | { [k: string]: unknown } | null | undefined): string | null {
  return value && "ref" in value && typeof value.ref === "string" ? value.ref : null;
}

/** The value of the field `key` of an entry, or `null`. */
export function entryValue(entry: Entry, key: string): FieldValue | null {
  return entry.fields.find((f) => f.key === key)?.value ?? null;
}

/** The words that name an entry: its title field as text (a number or choice too), else its key. */
export function entryTitle(entry: Entry, def: Pick<CollectionDef, "title">): string {
  const value = entryValue(entry, def.title);
  if (value) {
    if ("text" in value && value.text.trim() !== "") return value.text;
    if ("choice" in value) return value.choice;
    if ("number" in value) return String(value.number);
  }
  return entry.key;
}

/** The entries whose title contains `query` (case-insensitive, ignoring spaces around it), in their order; all of them for an empty query. */
export function matchEntries(entries: readonly Entry[], def: Pick<CollectionDef, "title">, query: string): Entry[] {
  const needle = query.trim().toLowerCase();
  if (needle === "") return [...entries];
  return entries.filter((e) => entryTitle(e, def).toLowerCase().includes(needle));
}

/** The title of `entry` as titles are compared: ignoring case and blanks around it. */
function titleKey(entry: Entry, def: Pick<CollectionDef, "title">): string {
  return entryTitle(entry, def).trim().toLowerCase();
}

/**
 * What tells `entry` from another entry of the same title, such as `#10565740`
 * (the value of its first `unique` field that it has), or `null` when no other
 * entry in `among` has its title (or it has no such value). Names are not
 * unique (level names are not), so a picker and a cell show this beside a
 * title that is not alone.
 */
export function entryDisambiguator(entry: Entry, def: Pick<CollectionDef, "title" | "unique">, among: readonly Entry[]): string | null {
  if (!among.some((other) => other.key !== entry.key && titleKey(entry, def) === titleKey(other, def))) return null;
  for (const key of def.unique) {
    const value = entryValue(entry, key);
    if (value && "number" in value) return `#${value.number}`;
    if (value && "text" in value && value.text.trim() !== "") return `#${value.text.trim()}`;
  }
  return null;
}

/** Whether some entry's title is `query` (ignoring case and blanks around it). */
export function hasTitle(entries: readonly Entry[], def: Pick<CollectionDef, "title">, query: string): boolean {
  const needle = query.trim().toLowerCase();
  return entries.some((e) => titleKey(e, def) === needle);
}

/** A collection field as a table column, so an entry form can reuse the cell controls of the row editor. */
export function fieldAsColumn(def: FieldDef): ColumnDef {
  return { key: def.key, label: def.label, kind: def.kind as ColumnDef["kind"], required: false, help: def.help ?? null, placeholder: def.placeholder ?? null };
}

/** The fields of a form draft that hold a value, in the collection's declared order. */
export function draftFields(def: CollectionDef, draft: Readonly<Record<string, FieldValue | undefined>>): Field[] {
  return def.fields.flatMap((f): Field[] => {
    const value = draft[f.key];
    return value === undefined ? [] : [{ key: f.key, value }];
  });
}

/** A form draft from the fields of an entry. */
export function draftOf(entry: Entry | null): Record<string, FieldValue | undefined> {
  return Object.fromEntries((entry?.fields ?? []).map((f) => [f.key, f.value]));
}

/** The problems a refused put names for the field `key`, in the order given. */
export function problemsFor(problems: readonly Problem[], key: string): Problem[] {
  return problems.filter((p) => p.field === key);
}

/** The problems no field claims (a refusal as a whole). */
export function unclaimedProblems(problems: readonly Problem[]): Problem[] {
  return problems.filter((p) => !p.field);
}
