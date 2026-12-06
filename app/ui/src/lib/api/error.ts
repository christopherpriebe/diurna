/**
 * Errors of the backend client: the machine-readable {@link ErrorCode}, the
 * {@link ApiError} every command rejects with and {@link normalizeError}.
 */

const ERROR_CODES = ["not_found", "not_an_occurrence", "invalid", "undo_failed", "undo_superseded", "internal"] as const;

/** Machine-readable error category sent by the backend. */
export type ErrorCode = (typeof ERROR_CODES)[number];

/**
 * One thing wrong with a written plugin value, from the plugin's validator or
 * the host's own checks of a `rows` value: where it is and what to tell the
 * user. `row` is zero-based, the index in the list that was sent.
 */
export interface Problem {
  /** The row of a `rows` value; `null` for the value as a whole. */
  row: number | null;
  /** The column key within the row; `null` for the row as a whole. */
  column: string | null;
  /** For an entry of a collection, the key of the field the problem is about; `null` otherwise. */
  field: string | null;
  message: string;
}

/** The error every {@link Api} method rejects with. */
export class ApiError extends Error {
  /** What kind of failure this is. */
  readonly code: ErrorCode;
  /**
   * For a refused plugin field or setting write: each problem with its row and
   * column, so a form can show it under the cell. Empty for any other error
   * (and the `message` then says it all); when set, `message` lists them in words.
   */
  readonly problems: readonly Problem[];

  constructor(code: ErrorCode, message: string, problems: readonly Problem[] = []) {
    super(message);
    this.name = "ApiError";
    this.code = code;
    this.problems = problems;
  }
}

/** Whether `value` is one of the codes the backend can send. */
function isErrorCode(value: unknown): value is ErrorCode {
  return typeof value === "string" && (ERROR_CODES as readonly string[]).includes(value);
}

/** The well-formed entries of the `problems` an error carries; none if it carries none. */
function readProblems(value: unknown): Problem[] {
  if (!Array.isArray(value)) return [];
  const out: Problem[] = [];
  for (const entry of value) {
    if (typeof entry !== "object" || entry === null) continue;
    const { row, column, field, message } = entry as { row?: unknown; column?: unknown; field?: unknown; message?: unknown };
    if (typeof message !== "string") continue;
    out.push({
      row: typeof row === "number" && Number.isInteger(row) && row >= 0 ? row : null,
      column: typeof column === "string" ? column : null,
      field: typeof field === "string" ? field : null,
      message,
    });
  }
  return out;
}

/**
 * Turn whatever a rejected `invoke` produced into an {@link ApiError}.
 *
 * - `{ code, message }` from the backend keeps its code (an unknown code becomes `internal`),
 *   and its `problems` if it lists any (entries that are not problems are dropped);
 * - a plain string is Tauri failing to decode the arguments, reported as `invalid`;
 * - a JS `Error` or anything else becomes `internal`.
 */
export function normalizeError(error: unknown): ApiError {
  if (error instanceof ApiError) return error;
  if (typeof error === "string") return new ApiError("invalid", error);
  if (typeof error === "object" && error !== null) {
    const { code, message, problems } = error as { code?: unknown; message?: unknown; problems?: unknown };
    if (typeof message === "string") {
      return new ApiError(isErrorCode(code) ? code : "internal", message, readProblems(problems));
    }
    if (error instanceof Error) return new ApiError("internal", error.message);
  }
  return new ApiError("internal", `unexpected error: ${String(error)}`);
}
