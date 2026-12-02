/**
 * The collection commands of the demo api, over the entries kept in the demo
 * state (so undo covers them), checked the way the backend checks them: the
 * declared fields and their kinds, a title, `unique` fields, the limit and the
 * `ref`s a value holds ({@link missingRef}).
 *
 * @module
 */
import { type Api, ApiError, type CollectionDef, type Entry, type Field, type FieldDef, type FieldValue, type Problem } from "../lib/api";
import { refCollectionOf } from "../lib/collections";
import { kindHolds, multiChoicesOf } from "../lib/fieldKinds";
import { valueProblem } from "../lib/fieldInput";
import type { DemoContext } from "./context";
import { demoPlugins } from "./pluginManifests";
import type { DemoState } from "./store";

type CollectionApi = Pick<Api, "listCollectionEntries" | "putCollectionEntry" | "deleteCollectionEntry" | "moveCollectionEntry">;

/** The first `ref` in `value` (of a field of `kind`) that names an entry the collection does not have, with where it is; `null` when all exist. */
export function missingRef(state: DemoState, def: Pick<FieldDef, "kind">, value: FieldValue, previous?: FieldValue | null): Problem | null {
  const exists = (collection: string, key: string) => (state.collections[collection] ?? []).some((e) => e.key === key);
  const gone = (row: number | null, column: string | null): Problem => ({ row, column, field: null, message: "This entry no longer exists." });
  const collection = refCollectionOf(def.kind);
  // A reference the value being replaced already holds is left alone, even if its entry is gone since (D54).
  if (collection !== null && "ref" in value) {
    return exists(collection, value.ref) || (previous && "ref" in previous && previous.ref === value.ref) ? null : gone(null, null);
  }
  if (typeof def.kind === "object" && "rows" in def.kind && "rows" in value) {
    const held = (column: string, key: string) =>
      previous !== null && previous !== undefined && "rows" in previous && previous.rows.some((r) => {
        const cell = r[column];
        return cell !== undefined && "ref" in cell && cell.ref === key;
      });
    for (const [i, row] of value.rows.entries()) {
      for (const column of def.kind.rows.columns) {
        const target = refCollectionOf(column.kind);
        const cell = row[column.key];
        if (target !== null && cell && "ref" in cell && !exists(target, cell.ref) && !held(column.key, cell.ref)) return gone(i, column.key);
      }
    }
  }
  return null;
}

/** The `not_found` error for a `key` the collection `id` has no entry for. */
function noEntry(id: string, key: string): ApiError {
  return new ApiError("not_found", `\`${id}\` has no entry \`${key}\``);
}

/** The collection `id` of an installed demo plugin, or a `not_found` error. */
function collectionOf(state: DemoState, id: string): CollectionDef {
  const def = demoPlugins(state).flatMap((p) => p.provides.collections).find((c) => c.id === id);
  if (!def) throw new ApiError("not_found", `no installed plugin has a collection \`${id}\``);
  return def;
}

/** Why `fields` cannot be an entry of `def` (the problems name the field), as the backend words them. */
function entryProblems(state: DemoState, def: CollectionDef, key: string | null, fields: readonly Field[]): Problem[] {
  const problem = (field: string, message: string): Problem => ({ row: null, column: null, field, message });
  const before = key === null ? undefined : (state.collections[def.id] ?? []).find((e) => e.key === key);
  const found: Problem[] = [];
  for (const [i, field] of fields.entries()) {
    const declared = def.fields.find((f) => f.key === field.key);
    if (!declared) found.push(problem(field.key, `\`${def.id}\` has no field \`${field.key}\`.`));
    else if (fields.findIndex((f) => f.key === field.key) !== i) found.push(problem(field.key, "Given twice."));
    else if (!kindHolds(declared.kind, field.value)) found.push(problem(field.key, `Expected a ${Object.keys(declared.kind)[0] ?? declared.kind} value.`));
    else {
      const bad = valueProblem(declared, field.value);
      const gone = missingRef(state, declared, field.value, before?.fields.find((f) => f.key === field.key)?.value);
      if (bad) found.push(problem(field.key, bad));
      else if (gone) found.push({ ...gone, field: field.key });
    }
  }
  const title = fields.find((f) => f.key === def.title)?.value;
  if (!title || ("text" in title && title.text.trim() === "")) found.push(problem(def.title, "Required."));
  for (const field of def.unique) {
    const mine = fields.find((f) => f.key === field)?.value;
    const taken = mine && (state.collections[def.id] ?? []).some((e) => e.key !== key && e.fields.some((f) => f.key === field && JSON.stringify(f.value) === JSON.stringify(mine)));
    if (taken) {
      const label = def.fields.find((f) => f.key === field)?.label ?? field;
      found.push(problem(field, `Another entry already has this ${label}.`));
    }
  }
  return found;
}

/** The collection commands over the demo state. */
export function collectionCommands(ctx: DemoContext): CollectionApi {
  const { state } = ctx;
  const entriesOf = (id: string): Entry[] => (state.collections[id] ??= []);
  return {
    listCollectionEntries: async (id) => {
      collectionOf(state, id);
      return structuredClone(entriesOf(id));
    },
    putCollectionEntry: async (id, key, fields) => {
      const def = collectionOf(state, id);
      const normalised = fields.map((f) => {
        const options = multiChoicesOf(def.fields.find((d) => d.key === f.key)?.kind ?? "flag");
        return "choices" in f.value && options.length > 0 ? { key: f.key, value: { choices: options.filter((o) => (f.value as { choices: string[] }).choices.includes(o)) } } : f;
      });
      const problems = entryProblems(state, def, key, normalised);
      if (problems.length > 0) {
        throw new ApiError("invalid", problems.map((p) => `${p.field ?? ""}: ${p.message}`).join("; "), problems);
      }
      const held = entriesOf(id);
      const at = key === null ? -1 : held.findIndex((e) => e.key === key);
      if (key !== null && at < 0) throw noEntry(id, key);
      // Saving an entry unchanged changes nothing and leaves no undo step, like the store.
      const same = at >= 0 && JSON.stringify(held[at]?.fields) === JSON.stringify(normalised);
      if (same) return structuredClone(held[at] as Entry);
      if (at < 0 && held.length >= def.max_entries) throw new ApiError("invalid", `${id} is full (at most ${def.max_entries} entries)`);
      ctx.record(at < 0 ? "Add entry" : "Edit entry");
      const entry: Entry = { key: at < 0 ? (key ?? ctx.newId("entry")) : (key as string), fields: structuredClone(normalised) };
      if (at < 0) entriesOf(id).push(entry);
      else entriesOf(id)[at] = entry;
      return structuredClone(entry);
    },
    deleteCollectionEntry: async (id, key) => {
      collectionOf(state, id);
      if (!entriesOf(id).some((e) => e.key === key)) throw noEntry(id, key);
      ctx.record("Delete entry");
      state.collections[id] = entriesOf(id).filter((e) => e.key !== key);
    },
    moveCollectionEntry: async (id, key, to) => {
      collectionOf(state, id);
      const held = entriesOf(id);
      const from = held.findIndex((e) => e.key === key);
      if (from < 0) throw noEntry(id, key);
      const target = Math.min(to, held.length - 1);
      if (target === from) return;
      ctx.record("Move entry");
      const [moved] = entriesOf(id).splice(from, 1);
      if (moved) entriesOf(id).splice(target, 0, moved);
    },
  };
}
