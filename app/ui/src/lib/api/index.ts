/**
 * Typed client for the Tauri backend commands.
 *
 * Components depend on the {@link Api} interface only; {@link createTauriApi}
 * binds it to `invoke`, tests pass a fake (see `src/test/fakeApi.ts`). The
 * module is split by concern: `types` (wire types), `error` ({@link ApiError}
 * and its normalisation) and `client` (the interface and its `invoke` binding).
 * Dates are `"YYYY-MM-DD"` strings, times are integer minutes from local
 * midnight, instants are epoch milliseconds.
 */
export * from "./client";
export * from "./error";
export * from "./events";
export * from "./types";
