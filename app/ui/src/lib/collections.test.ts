import { describe, expect, it } from "vitest";
import type { CollectionDef, Entry } from "./api";
import { draftFields, draftOf, entryTitle, fieldAsColumn, matchEntries, problemsFor, refCollectionOf, refKeyOf, unclaimedProblems } from "./collections";

const def: CollectionDef = {
  id: "gd/levels",
  label: "Levels",
  title: "name",
  unique: ["level_id"],
  max_entries: 100,
  fields: [
    { key: "name", label: "Name", kind: { text: { multiline: false } }, phase: "both" },
    { key: "level_id", label: "Level ID", kind: { number: { unit: null, min: 1, max: null, step: 1 } }, phase: "both" },
  ],
};
const entry = (key: string, name: string | null): Entry => ({ key, fields: name === null ? [] : [{ key: "name", value: { text: name } }] });

describe("entry titles", () => {
  it("names an entry by its title field, else its key", () => {
    expect(entryTitle(entry("k1", "Bloodbath"), def)).toBe("Bloodbath");
    expect(entryTitle(entry("k1", null), def)).toBe("k1");
    expect(entryTitle(entry("k1", "  "), def)).toBe("k1");
  });

  it("finds entries by a case-insensitive part of the title and keeps their order", () => {
    const all = [entry("a", "Bloodbath"), entry("b", "Sonic Wave"), entry("c", "Blood Lust")];
    expect(matchEntries(all, def, "BLOOD").map((e) => e.key)).toEqual(["a", "c"]);
    expect(matchEntries(all, def, "  ").map((e) => e.key)).toEqual(["a", "b", "c"]);
    expect(matchEntries(all, def, "zzz")).toEqual([]);
  });
});

describe("refs", () => {
  it("reads the collection of a ref kind and the key of a ref value", () => {
    expect(refCollectionOf({ ref: "gd/levels" })).toBe("gd/levels");
    expect(refCollectionOf("flag")).toBeNull();
    expect(refKeyOf({ ref: "k" })).toBe("k");
    expect(refKeyOf({ text: "k" })).toBeNull();
    expect(refKeyOf(null)).toBeNull();
  });
});

describe("entry forms", () => {
  it("round trips an entry through a draft in the declared order", () => {
    const e: Entry = { key: "k", fields: [{ key: "level_id", value: { number: 3 } }, { key: "name", value: { text: "A" } }] };
    expect(draftFields(def, draftOf(e)).map((f) => f.key)).toEqual(["name", "level_id"]);
    expect(draftFields(def, { name: { text: "A" }, level_id: undefined })).toEqual([{ key: "name", value: { text: "A" } }]);
    expect(draftOf(null)).toEqual({});
  });

  it("turns a field into a column of the same kind", () => {
    const column = fieldAsColumn(def.fields[1] as never);
    expect(column).toMatchObject({ key: "level_id", label: "Level ID", required: false });
    expect(column.kind).toEqual(def.fields[1]?.kind);
  });

  it("sorts the problems of a refusal by field", () => {
    const problems = [
      { row: null, column: null, field: "name", message: "Required." },
      { row: null, column: null, field: null, message: "Too many." },
    ];
    expect(problemsFor(problems, "name")).toHaveLength(1);
    expect(unclaimedProblems(problems).map((p) => p.message)).toEqual(["Too many."]);
  });
});
