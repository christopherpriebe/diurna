import { describe, expect, it } from "vitest";
import cases from "../../../../crates/diurna-core/tests/slash_cases.json";
import { expectUniqueNames } from "../test/caseKeys";
import { type PluginKeywords, type Table, type TypeInfo, buildTable, resolve, splitCommand } from "./slashTable";

/** The shared case file `diurna_core::slash::{table, resolve}` runs too (`tests/slash_cases.rs`). */
interface Group {
  name: string;
  types: TypeInfo[];
  plugins: PluginKeywords[];
  entries: { name: string; aliases: string[]; keywords: string[]; type_id: string | null; label: string; parse: boolean }[];
  dropped_keywords: { plugin: string; word: string; reason: string }[];
  lines: { line: string; expected: { kind: "plain" } | { kind: "command"; name: string; rest: string } | { kind: "unknown"; name: string; warning: string } }[];
}

const file = cases as unknown as { tables: Group[] };

describe("the demo slash table matches slash_cases.json", () => {
  it("has the cases", () => {
    expect(file.tables.length).toBeGreaterThanOrEqual(7);
    expectUniqueNames(file.tables);
  });

  describe.each(file.tables.map((g) => [g.name, g] as const))("%s", (_name, group) => {
    const table: Table = buildTable(group.types, group.plugins);

    it("names the entries", () => {
      expect(
        table.entries.map((e) => ({
          name: e.name,
          aliases: e.aliases,
          keywords: e.keywords,
          type_id: e.target.kind === "type" ? e.target.typeId : null,
          label: e.label,
          parse: e.parse,
        })),
      ).toEqual(group.entries);
    });

    it("reports the dropped parse keywords", () => {
      expect(table.droppedKeywords).toEqual(group.dropped_keywords);
    });

    it.each(group.lines.map((l) => [l.line, l] as const))("reads %j", (_line, c) => {
      const got = resolve(table, c.line);
      if (c.expected.kind === "command") {
        expect(got).toMatchObject({ kind: "command", entry: { name: c.expected.name }, rest: c.expected.rest });
      } else {
        expect(got).toEqual(c.expected);
      }
    });
  });
});

describe("splitCommand", () => {
  it("takes the first token only, lower case, without one trailing comma", () => {
    expect(splitCommand("  /Sleep, 11pm")).toEqual({ name: "sleep", rest: "11pm" });
    expect(splitCommand("gym /sleep")).toBeNull();
    expect(splitCommand("/")).toEqual({ name: "", rest: "" });
  });
});
