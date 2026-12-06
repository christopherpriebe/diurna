# Diurna

A personal desktop calendar built with Tauri, Rust and SQLite, with a WASM plugin system.

## Where to look

- `docs/plugin-architecture.md`: the source of truth for the plugin API, crate layout and milestones.
- `docs/decisions.md`: why things are the way they are. Code comments cite its entries as `D<n>`.
- `docs/prototype.html`: the intended behaviour of the current features.
- `docs/design/`: the Claude Design export, which defines how the UI looks. `docs/design-notes.md` summarises it.
- `docs/designs/`: the longer design write-ups behind some decisions (task management, slash commands, WIT 0.2, the Geometry Dash level collection, the command line, outside changes).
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

## Definition of done

- `cargo xtask check` passes. Use `--quick` only when the change touches neither the UI nor feature-gated code; for docs-only changes no check is needed. Say which ran.
- New behaviour has a test that fails without it.
- A UI change passes `/ui-check`: its flows pass and its screenshots were reviewed in both themes and at narrow widths.
- The `D<n>` entries, `ROADMAP.md` and the README's Dependencies table match the change.
- No new dependency without saying why.

## Commits

Never commit or push unless asked; pushing is always the user's. Authorship depends on whether the user reviewed the code itself, not just saw a summary:

- Reviewed (the user read the code before the commit): the user's own git identity, never `--author`, ending with the trailer `Co-Authored-By: Claude <noreply@anthropic.com>`.
- Unreviewed (the user says they won't review it, `/marathon` checkpoints, headless or scheduled runs): Claude is the sole author and committer, with no trailer: `git -c user.name=Claude -c user.email=noreply@anthropic.com commit …`.

When unsure which applies, ask.

## Tests are the contract

Never weaken, ignore, skip or delete a test to get green. If a test looks wrong or impossible to satisfy as written, stop and report it: which test, what is wrong, what you would change. In this session, ask the user. In a subagent, put it under a "Blocked" heading. Reporting is the expected path.

## Models and agents

Subagents always name a model. Never use `fable` unless the user asks for it by name.

| Tier | Use for | Not for |
| --- | --- | --- |
| `opus` | planning, interface and test design, review, anything ambiguous, talking to the user | mechanical edits |
| `sonnet` | implementation against a plan, behaviour-preserving refactors, lint fixes | design decisions |
| `haiku` | read-only search, summarizing files, running a command and reporting | anything that edits |

Agents in `.claude/agents/`: `implementer` and `refactorer` (sonnet), `reviewer` (opus, read-only), `scout` (haiku, read-only). Brief them with the task, the files and the doc sections that apply; require a report of what changed, what didn't, and every decision the brief didn't cover.

## Rules, skills and hooks

`.claude/rules/` loads per path: `rust.md`, `tests.md`, `dependencies.md`. Skills: `/plan` (design, agreed in conversation), `/feature` (implementer, refactorer, reviewer, full gate), `/fix-gate` (fmt, clippy, rustdoc), `/ui-check` (browser flow tests and screenshot review of the UI, instead of testing it by hand), `/marathon` (a multi-hour plan with a ledger under `.claude/runs/`, a Claude-authored checkpoint commit per step, and pause-and-resume around the usage windows). A request with a time budget ("work for the next 12 hours") is a `/marathon` with an `until:` deadline: when a batch is done and time is left, the driver sends you back to plan the next batch from evidence, and the run ends early, saying so, when nothing worth doing is left. Before the first step, check that the gate and every planned step can run on this machine and report what is blocked. A time budget is never a usage target: the usage thresholds always win.

Hooks: every edited `.rs` file is run through rustfmt. Ending a turn with uncommitted Rust changes runs `cargo fmt --check`, workspace clippy and the tests of the touched packages (UI changes run the UI tests when `node_modules` exists); failures come back instead of ending the turn, unless they are the same twice in a row. On a machine without Tauri's system libraries it leaves out `diurna-app` and says so. The reviewer's shell is limited to inspection. The status line records the usage windows to `.claude/usage.json`; the usage guard warns at 80% and allows only checkpoint actions at 92%, and the marathon driver resumes an active run's next step, or asks for the next batch while a time-boxed run has time left. Personal overrides go in `CLAUDE.local.md` and `.claude/settings.local.json` (both gitignored).
