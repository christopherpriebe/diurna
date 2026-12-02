---
name: feature
description: Build a planned Diurna change with the project's agents. The implementer (sonnet) works test-first, the refactorer (sonnet) cleans up, the reviewer (opus) audits, and cargo xtask check runs before done. Use after /plan or for any change that needs tests.
argument-hint: <description of the change, or "the plan above">
---

Feature: $ARGUMENTS

You hold the judgment: the plan, the briefs, the review decisions.
Implementation is delegated.

1. Plan. If a plan was agreed earlier in this conversation, use it.
   Otherwise produce the sections of `/plan` inline and settle the open
   questions with the user before continuing. Note the base commit
   (`git rev-parse HEAD`).
2. Implement, delegated. Spawn `implementer` with the task, its acceptance
   criteria (the Behaviours list), the Interface section, and the sections
   of `docs/plugin-architecture.md` (and `docs/design-notes.md` for UI) it
   should read. If it returns a "Blocked" section, settle it with the user;
   a disputed test is never settled by the implementer.
3. Check the tests yourself. Read every added or changed test as a
   skeptic: one that asserts nothing, restates the implementation, or would
   pass without the change is sent back to `implementer` now. A deleted,
   ignored or loosened test is a blocker unless the plan called for it.
4. Refactor, delegated. Spawn `refactorer` with the base commit. It must
   keep behaviour identical; anything it lists as too risky goes in your
   summary.
5. Review, delegated. Spawn `reviewer` in task mode on the diff from the
   base commit, with the acceptance criteria. Fix blockers and majors
   through `implementer`; note minors. Review again after any blocker.
6. Gate. `cargo xtask check` (the full gate; `--quick` only when the change
   touches neither the UI nor feature-gated code, and say so). For a UI
   change, run `/ui-check` too: a flow for the new behaviour and a review
   of the screenshots. Record the
   `D<n>` entries and update `ROADMAP.md` and `README.md` as planned.
7. Summarize: what was built, what the tests pin down, what the reviewer
   flagged, what is left open. Offer to commit, asking whether the user
   reviewed the code: if so, their identity and the
   `Co-Authored-By: Claude <noreply@anthropic.com>` trailer; if not,
   Claude as sole author (see Commits in `CLAUDE.md`). Don't commit
   without a yes.

Never weaken a test to get green. Never add a dependency without saying so.
If a step fails twice, stop and report instead of looping.
