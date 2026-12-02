import { describe, expect, it } from "vitest";
import { column } from "../test/rowFixtures";
import type { RowValue, RowsSpec } from "./api";
import { MAX_ROWS, cellWidth, columnField, committable, isReadyAsIs, moveRow, newRow, rowsProblems, setCell } from "./rows";

const spec = (extra: Partial<RowsSpec> = {}): RowsSpec => ({
  columns: [
    column("name", { text: { multiline: false } }, { required: true }),
    column("grade", { number: { unit: null, min: 1, max: 9, step: 1 } }),
    column("status", { choice: ["sent", "project"] }, { default: { choice: "sent" } }),
  ],
  max_rows: null,
  unique: [],
  ...extra,
});

describe("rowsProblems", () => {
  it("finds nothing wrong with a valid table, an empty one, or cells of columns no longer declared", () => {
    expect(rowsProblems(spec(), [])).toEqual([]);
    expect(rowsProblems(spec(), [{ name: { text: "A" }, grade: { number: 3 }, old: { text: "kept" } }])).toEqual([]);
  });

  it("names the cell of a missing required value", () => {
    expect(rowsProblems(spec(), [{ name: { text: "A" } }, { grade: { number: 2 } }])).toEqual([
      { row: 1, column: "name", field: null, message: "Required." },
    ]);
  });

  it("says what is wrong with a cell, in the words of a field", () => {
    expect(rowsProblems(spec(), [{ name: { text: "A" }, grade: { number: 12 } }])).toEqual([
      { row: 0, column: "grade", field: null, message: "Grade must be at most 9." },
    ]);
    expect(rowsProblems(spec(), [{ name: { text: "A" }, grade: { number: 2.5 } }])[0]?.message).toBe("Grade must be a multiple of 1 counted from 1.");
    expect(rowsProblems(spec(), [{ name: { text: "A" }, status: { choice: "done" } }])[0]?.message).toBe("Status must be one of sent, project.");
    expect(rowsProblems(spec(), [{ name: { number: 4 } }])[0]).toEqual({ row: 0, column: "name", field: null, message: "Name has the wrong kind of value." });
  });

  it("flags the second row of a unique column, ignoring rows without a value", () => {
    const unique = spec({ unique: ["name"] });
    const problems = rowsProblems(unique, [{ name: { text: "A" } }, { name: { text: "B" } }, { name: { text: "A" } }]);
    expect(problems).toEqual([{ row: 2, column: "name", field: null, message: "Already used in another row." }]);
    expect(rowsProblems(unique, [{ grade: { number: 1 } }, { grade: { number: 1 } }])).toEqual([
      { row: 0, column: "name", field: null, message: "Required." },
      { row: 1, column: "name", field: null, message: "Required." },
    ]);
  });

  it("limits the rows to the field's maximum and the SDK's", () => {
    expect(rowsProblems(spec({ max_rows: 1 }), [{ name: { text: "A" } }, { name: { text: "B" } }])).toEqual([
      { row: null, column: null, field: null, message: "At most 1 row." },
    ]);
    const many = Array.from({ length: MAX_ROWS + 1 }, (_, i) => ({ name: { text: String(i) } }));
    expect(rowsProblems(spec(), many)).toEqual([{ row: null, column: null, field: null, message: `At most ${MAX_ROWS} rows.` }]);
  });

  it("refuses text over 4096 bytes and a value over 64 KiB", () => {
    expect(rowsProblems(spec(), [{ name: { text: "é".repeat(2049) } }])[0]).toMatchObject({ row: 0, column: "name" });
    const wide = spec({ columns: [column("t", { text: { multiline: true } })] });
    const rows = Array.from({ length: 20 }, () => ({ t: { text: "x".repeat(4000) } }));
    expect(rowsProblems(wide, rows)).toEqual([{ row: null, column: null, field: null, message: "The table is too large to store (at most 64 KiB)." }]);
  });

  it("checks a step list cell with the step limits", () => {
    const withSteps = spec({ columns: [column("before", "segments")] });
    expect(rowsProblems(withSteps, [{ before: { segments: [{ label: "Shower", minutes: 5000 }] } }])[0]).toMatchObject({
      row: 0,
      column: "before",
    });
  });
});

describe("building and changing rows", () => {
  it("starts a new row with the columns' defaults", () => {
    expect(newRow(spec())).toEqual({ status: { choice: "sent" } });
    expect(newRow(spec({ columns: [column("a", "flag")] }))).toEqual({});
  });

  it("sets and clears a cell, keeping the cells in column order and the undeclared ones last", () => {
    const row: RowValue = { status: { choice: "sent" }, extra: { text: "kept" } };
    expect(Object.keys(setCell(spec(), row, "name", { text: "A" }))).toEqual(["name", "status", "extra"]);
    expect(setCell(spec(), row, "status", null)).toEqual({ extra: { text: "kept" } });
    expect(row).toEqual({ status: { choice: "sent" }, extra: { text: "kept" } });
  });

  it("moves a row, and refuses to move past the ends", () => {
    expect(moveRow(["a", "b", "c"], 2, 1)).toEqual(["a", "c", "b"]);
    expect(moveRow(["a", "b", "c"], 0, 1)).toEqual(["b", "a", "c"]);
    expect(moveRow(["a", "b", "c"], 0, -1)).toBeNull();
    expect(moveRow(["a", "b", "c"], 2, 3)).toBeNull();
  });

  it("describes a column as a field to parse and check typed text with", () => {
    const field = columnField(column("grade", { number: { unit: null, min: 1, max: 9 } }, { help: "French scale" }));
    expect(field).toMatchObject({ key: "grade", label: "Grade", phase: "both", help: "French scale" });
  });
});

describe("isReadyAsIs", () => {
  const unique = spec({ unique: ["status"] });

  it("is ready when the defaults make a valid row, and not without cells or with a required cell missing", () => {
    expect(isReadyAsIs(spec(), newRow(spec()))).toBe(false); // the name is required
    expect(isReadyAsIs(spec({ columns: [column("a", "flag")] }), {})).toBe(false); // nothing to save
    expect(isReadyAsIs(spec({ columns: [column("a", "flag", { default: { flag: true } })] }), { a: { flag: true } })).toBe(true);
  });

  it("is not ready when its defaults repeat a value of a unique column in the other rows", () => {
    const row = { name: { text: "New" }, status: { choice: "sent" } };
    expect(isReadyAsIs(unique, row, [])).toBe(true);
    expect(isReadyAsIs(unique, row, [{ name: { text: "Old" }, status: { choice: "sent" } }])).toBe(false);
    // Another row's own problem does not make this one wait.
    expect(isReadyAsIs(unique, row, [{ status: { choice: "project" } }])).toBe(true);
  });
});

describe("committable", () => {
  const draft = (id: number, row: RowValue, touched: boolean) => ({ id, row, touched });

  it("leaves out rows the user never touched and says where the others were", () => {
    const rows = [draft(1, { name: { text: "A" } }, true), draft(2, { status: { choice: "sent" } }, false), draft(3, { name: { text: "C" } }, true)];
    expect(committable(rows)).toEqual({ rows: [{ name: { text: "A" } }, { name: { text: "C" } }], at: [0, 2] });
  });

  it("commits an empty table when nothing is touched", () => {
    expect(committable([draft(1, {}, false)])).toEqual({ rows: [], at: [] });
  });
});

describe("cellWidth", () => {
  it("gives a bounded number and a time of day the narrow cell, an unbounded number the wide one", () => {
    expect(cellWidth({ number: { unit: null, min: 1, max: 9, step: 1 } })).toBe("narrow");
    expect(cellWidth({ number: { unit: "m", min: 0, max: null, step: null } })).toBe("wide");
    expect(cellWidth({ number: { unit: null, min: -5000, max: 9, step: null } })).toBe("wide");
    expect(cellWidth("time")).toBe("narrow");
  });

  it("gives a duration the middle width, text the text width and any other kind the wide cell", () => {
    expect(cellWidth({ duration: { unit: null, min: null, max: null, precision: "seconds" } })).toBe("mid");
    expect(cellWidth({ text: { multiline: false } })).toBe("text");
    expect(cellWidth("flag")).toBe("wide");
    expect(cellWidth({ choice: ["a", "b"] })).toBe("wide");
  });
});
