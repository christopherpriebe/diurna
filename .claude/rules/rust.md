---
paths:
  - "crates/**"
  - "plugins/**"
  - "app/src-tauri/**"
  - "xtask/**"
  - "wit/**"
  - "Cargo.toml"
---

# Rust conventions

`CLAUDE.md` owns the basics (fmt, clippy with `-D warnings`, no `unwrap()`
outside tests, `thiserror`/`anyhow`, doc comments on public items). This
file adds what is specific to this workspace.

- Crate boundaries follow `docs/plugin-architecture.md`. If a feature could
  be a plugin, it is one; the core stays minimal.
- Plugins are pure: they never write the calendar, and their data stays
  namespaced. A change to `wit/` is a contract change: update the
  architecture doc and record a `D<n>`.
- Private by default. Widen visibility one step at a time (`pub(crate)`
  before `pub`) for a real caller.
- Don't fix borrow-checker errors with `.clone()`, `Rc<RefCell<_>>` or
  `Arc<Mutex<_>>` unless you chose that ownership on purpose and say so in a
  comment.
- Check third-party APIs against the version in `Cargo.lock` (wasmtime 50,
  `wit-parser` 0.261, tauri 2) before using them, by reading the source
  under `~/.cargo/registry/src/`. Guessed method names are the most common
  failure in agent-written Rust. The wasmtime/WIT toolchain pins are
  explained in D19 and "Upgrading wasmtime" in `docs/design-notes.md`.
- A new `#[allow(...)]` carries a comment saying why.
- Disk space is tight (D4): no release builds except WASM plugins, and keep
  the dev profile without debug info.
- Code under `plugins/` and the SDK's guest side compile for
  `wasm32-wasip2`; only `cargo xtask check` lints them for that target.
- Run `cargo clippy --workspace --all-targets -- -D warnings` after an edit
  that compiles; it covers `cargo check`.
