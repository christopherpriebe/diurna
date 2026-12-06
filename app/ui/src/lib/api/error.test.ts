import { describe, expect, it } from "vitest";
import { ApiError, normalizeError } from "./error";

describe("normalizeError", () => {
  it("keeps the code and message of a backend error", () => {
    const err = normalizeError({ code: "not_found", message: "item x not found" });
    expect(err).toBeInstanceOf(ApiError);
    expect(err.code).toBe("not_found");
    expect(err.message).toBe("item x not found");
  });

  it("accepts every backend code", () => {
    for (const code of ["not_found", "not_an_occurrence", "invalid", "undo_failed", "undo_superseded", "internal"]) {
      expect(normalizeError({ code, message: "m" }).code).toBe(code);
    }
  });

  it("maps an unknown code to internal", () => {
    const err = normalizeError({ code: "teapot", message: "short and stout" });
    expect(err.code).toBe("internal");
    expect(err.message).toBe("short and stout");
  });

  it("treats a plain string (Tauri argument decoding) as invalid", () => {
    const err = normalizeError("missing required key from");
    expect(err.code).toBe("invalid");
    expect(err.message).toBe("missing required key from");
  });

  it("wraps a JS Error as internal", () => {
    const err = normalizeError(new TypeError("window.__TAURI_INTERNALS__ is undefined"));
    expect(err.code).toBe("internal");
    expect(err.message).toBe("window.__TAURI_INTERNALS__ is undefined");
  });

  it("wraps anything else as internal", () => {
    expect(normalizeError(undefined).code).toBe("internal");
    expect(normalizeError({ foo: 1 }).code).toBe("internal");
    expect(normalizeError(42).message).toContain("42");
  });

  it("passes an ApiError through", () => {
    const original = new ApiError("invalid", "bad date");
    expect(normalizeError(original)).toBe(original);
  });

  it("keeps the problems of a refused plugin value with their row and column", () => {
    const err = normalizeError({
      code: "invalid",
      message: "presets, row 2, name: taken",
      problems: [
        { row: 1, column: "name", message: "taken" },
        { row: null, column: null, message: "too many" },
        { row: 2, message: "no column" },
        { row: -1, column: 7, message: "odd" },
        { message: 5 },
        "junk",
      ],
    });
    expect(err.problems).toEqual([
      { row: 1, column: "name", field: null, message: "taken" },
      { row: null, column: null, field: null, message: "too many" },
      { row: 2, column: null, field: null, message: "no column" },
      { row: null, column: null, field: null, message: "odd" },
    ]);
  });

  it("has no problems unless the backend lists some", () => {
    expect(normalizeError({ code: "invalid", message: "m" }).problems).toEqual([]);
    expect(normalizeError({ code: "invalid", message: "m", problems: "x" }).problems).toEqual([]);
    expect(normalizeError("plain").problems).toEqual([]);
  });
});
