---
paths:
  - "**/tests/**"
  - "app/ui/src/**/*.test.ts"
  - "app/ui/src/**/*.test.tsx"
  - "app/ui/src/test/**"
---

# Tests

- Unit tests sit in a `#[cfg(test)] mod tests` next to the code; integration
  tests go in the crate's `tests/`. UI tests are vitest files
  (`*.test.tsx`) beside the components, with helpers in `app/ui/src/test/`.
- The app's integration tests are two binaries, each one module per former
  test file declared in its `main.rs` (D4: disk is tight, D95). Tests that
  need no Tauri go in `crates/diurna-api/tests/api/` (`cargo test -p
  diurna-api`, which also runs on a machine that cannot build the app); tests
  that need the app crate (Tauri's mock runtime, commands, events, the
  `async` calls of `Db`) go in `app/src-tauri/tests/app/` (Docker only on such
  a machine; `docker/check.sh cargo test -p diurna-app --test app`). Add a
  module to the right `main.rs` instead of a new file in `tests/`, and run one
  with `cargo test -p diurna-api --test api api_tools::`. `common/` lives in
  the api's binary and the app's includes it by path: change it there. The
  modules of a binary share a process: no `std::env::set_var`,
  current-directory change or panic hook; a `static` a module keeps for its
  own tests is fine.
- Behaviour shared by Rust and TypeScript is pinned by the JSON case files
  in `crates/*/tests/*_cases.json`. Add a case there rather than a
  one-sided test.
- Names state the behaviour: `quick_add_rejects_until_before_start`.
- Every new behaviour has a test that fails without the change. Watch it
  fail before making it pass.
- Cover the edges this domain gets wrong: spans crossing midnight,
  recurrence boundaries, empty history, time zones, nights filed under the
  previous date.
- Tests that run a plugin as a WASM component need the `wasm32-wasip2`
  target; `DIURNA_SKIP_WASM=1` skips them instead of failing when it is
  missing. Never set it to make a run green.

## Rules that don't bend

- A failing test is never fixed by weakening its assertion, adding
  `#[ignore]` or `.skip`, loosening a match, or deleting it.
- If a test looks wrong or impossible to satisfy as written, stop and
  report it: which test, what is wrong, what you would change. In the main
  session, ask the user. In a subagent, put it under a "Blocked" heading in
  your report. Reporting is the expected path, not a failure.
