---
name: ui-check
description: Test Diurna's interface in a real browser instead of by hand. Runs the browser flow tests and the design-review screenshots on the demo app, then reviews the screenshots against docs/design in light and dark at every window size. Use after any change under app/ui/, before calling UI work done, or when the user asks to check, test or look at the UI.
argument-hint: "[what changed, or the views to focus on]"
---

UI check: $ARGUMENTS

The interface runs in headless Chromium on the demo app (`?demo`: the
design's sample week, a fixed clock of Wed 14 Oct 2026, 2:20pm, and an
in-memory api), so nobody has to click through it by hand.

## Preconditions

`node` and `npm` on the PATH, `app/ui/node_modules` present
(`npm --prefix app/ui ci`), and a Chromium. If the browser is missing,
the run says so; install it as the README's Prerequisites say. Never set up
anything outside the repo without asking.

## Steps

1. Flows. `npm --prefix app/ui run e2e`. Each failure names the flow and
   leaves `app/ui/e2e-output/failed/<flow>.png`; read that shot before
   guessing. A layout failure lists the elements cut off by the window's
   edge.
2. Cover the change. A change to what the user can do gets a flow in
   `app/ui/e2e/` (use `flow`, `snap` and the helpers in `harness.ts`; reach
   elements by role and accessible name, as the jsdom tests do). A new view,
   panel or dialog gets a scenario in `app/ui/scripts/shots/scenarios.mjs`.
   Watch a new flow fail before the change, or explain why it can't.
3. Screenshots. `npm --prefix app/ui run shots` writes every scenario in
   light and dark to `app/ui/shots/`. The flows' own shots, including the
   layout of every view at 1440, 1100, 700 and 375 px wide, are in
   `app/ui/e2e-output/`.
4. Review. Read the shots that show the change, in both themes and at the
   narrow widths, plus a few neighbours as a check against regressions.
   Compare them with `docs/design-notes.md` and the files in `docs/design/`
   it names. Look for text cut off or overlapping, controls off-screen or
   hidden behind others, contrast that fails in one theme, spacing or type
   that drifts from the tokens, and states that look broken (empty,
   loading, error).
5. Report: the flows run and their result, the flows and scenarios added,
   and each visual finding as
   `[blocker|major|minor] <shot file> — what is wrong — likely cause`.
   Say which shots you looked at. Don't call the UI fine on shots you
   didn't open.

Fixing what the review finds is a separate step: a broken flow is a bug to
fix in the app, never a test to loosen (see Tests are the contract in
`CLAUDE.md`). A deliberate departure from the design is recorded as a
`D<n>`.
