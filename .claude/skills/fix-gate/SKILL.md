---
name: fix-gate
description: Run the fast Rust checks (cargo fmt, clippy, rustdoc) and fix exactly what they report, mechanically, without changing behaviour. Use when the Stop gate or cargo xtask check fails on formatting, lints or docs, or after a large edit.
model: sonnet
effort: low
context: fork
---

Run in order and fix what each reports before moving on:

    cargo fmt
    cargo clippy --workspace --all-targets -- -D warnings
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps

If the UI was touched and `app/ui/node_modules` exists, also run
`npm --prefix app/ui run build` (it type-checks with `tsc`).

- Fix the code, not the lint. A new `#[allow(...)]` is allowed only with a
  comment saying why, and every one goes in your report.
- Don't change behaviour. If a finding can only be resolved by changing
  what the code does, stop and report it.
- Don't touch tests to silence an error in the code they cover.
- Test failures are out of scope: report them, don't fix them.

Report the final state of each command and every `#[allow]` added.
