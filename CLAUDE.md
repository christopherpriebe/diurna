# Diurna

A personal desktop calendar built with Tauri, Rust and SQLite, with a WASM plugin system.

## Where to look

- `docs/plugin-architecture.md`: the source of truth for the plugin API, crate layout and milestones.
- `docs/decisions.md`: why things are the way they are. Code comments cite its entries as `D<n>`.
- `docs/prototype.html`: the intended behaviour of the current features.
- `docs/design/`: the Claude Design export, which defines how the UI looks. `docs/design-notes.md` summarises it.
- `docs/designs/`: the longer design write-ups behind some decisions (task management, slash commands, WIT 0.2).
- `ROADMAP.md`: what is built, known issues, and ideas for what comes next.

Keep the core minimal: if a feature could be a plugin, it is one.

## Conventions

- Rust 2021, `cargo fmt`, `cargo clippy --workspace -- -D warnings` clean.
- Tests next to the code they cover; integration tests in each crate's `tests/`.
- No `unwrap()` or `expect()` outside tests. Errors use `thiserror` in libraries and `anyhow` only in the app binary.
- Public items have doc comments.
- `cargo xtask check` is the full local gate (`--quick` skips the all-features build and the UI).
- Record a decision that changes behaviour or the contract as the next `D<n>` in `docs/decisions.md`.
- Commit messages are short and imperative, optionally prefixed with an area (`store: …`, `ui: …`).
- Subagents in `.claude/agents/`: `implementer` and `refactorer` run on Sonnet, `reviewer` on Opus.
