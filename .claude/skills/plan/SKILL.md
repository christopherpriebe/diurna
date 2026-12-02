---
name: plan
description: Design a Diurna feature or change before any code is written. Produces the interface, the behaviours to test, the decisions to record and open questions, agreed in the conversation before /feature builds it. Use when the user says "plan", "design", or "how should we add X".
argument-hint: <feature or change to design>
model: opus
effort: high
---

Plan: $ARGUMENTS

Design before building. The output is a plan `/feature` can execute from
this conversation without further design decisions.

1. Orient. Read the sections of `docs/plugin-architecture.md` and the
   `D<n>` entries in `docs/decisions.md` that cover the area, the matching
   item in `ROADMAP.md`, and for UI work `docs/design-notes.md` and
   `docs/prototype.html`. Use the `scout` agent for anything beyond a few
   file reads. State what exists today in two or three sentences.
2. Core or plugin. If the feature could be a plugin, plan it as one; say
   why when it has to touch the core or the WIT contract.
3. Interface first. The public Rust signatures with doc comments (units,
   invariants, `# Errors`), plus any WIT, IPC command, schema or UI
   component change. The doc comment is the contract the tests hold the
   code to. Private helpers are not part of the plan.
4. Behaviours to test, one line each: happy paths, every documented error,
   boundaries (midnight, recurrence ends, empty history, time zones), and
   any Rust/TypeScript behaviour that belongs in a shared `*_cases.json`.
5. Decisions: draft the `D<n>` entries this change needs, and the ROADMAP
   and README lines it changes.
6. Risks and questions: anything ambiguous, any choice with a real
   alternative, any new dependency. Ask now rather than guess.
7. Present the plan under the headings Context, Interface, Behaviours,
   Decisions, Open questions, Out of scope. Keep it under 150 lines. For a
   large change, propose a task list sized for `/marathon`.

Write no implementation and no tests here. Finish by asking for sign-off on
the open questions; `/feature` starts from the agreed plan.
