---
name: marathon
description: Execute a long, multi-step Diurna plan over hours with a committed checkpoint per step, pausing cleanly when the 5-hour or weekly usage window nears its limit and resuming after it resets. Keeps a run ledger under .claude/runs/. Use for work the user expects to take many hours, or to resume such a run.
argument-hint: <run name> | resume <run name>
---

Marathon: $ARGUMENTS

A marathon is a plan executed step by step where every step ends in a
committed checkpoint, so the run can stop at any boundary and continue later
in this session or another. Three parts of the harness carry it:

- `.claude/usage.json`, written by the status line after every assistant
  message, holds the 5-hour and weekly usage windows.
- The usage guard (a PreToolUse hook) warns at the warn threshold and, at
  the stop threshold, allows only checkpoint actions.
- The marathon driver (a Stop hook) sends you back to the next step if you
  stop while the ledger is `active` with steps left.

Checkpoints are committed without the user reviewing each step, so they
are Claude's commits alone (see Commits in `CLAUDE.md`).

## Starting

0. Branch: a marathon runs on `run/<slug>`, cut from an up-to-date `main`
   (`git switch main`, `git pull --ff-only` when a remote exists,
   `git switch -c run/<slug>`). Never on `main` itself.
1. The plan comes from the conversation: `/plan` output or the user's own
   list. Cut it into steps that each take well under an hour and end with
   the gate green. Keep it under 20 steps; split the run otherwise.
2. Write the ledger at `.claude/runs/<slug>.md` (gitignored) in the format
   below, with `status: active`.
3. Tell the user the steps, that each step gets its own commit with Claude
   as the author, and how pausing works. Then start.

## Executing

Repeat until every step is checked:

1. Read `.claude/usage.json`. If any window whose `resets_at` is still in
   the future is at or past the warn threshold (80% unless
   `CLAUDE_USAGE_WARN_PERCENT` says otherwise), go to Pausing instead of
   starting a step.
2. Do the next unchecked step, following steps 2 to 6 of `/feature`
   (implementer, test check, refactorer, reviewer) for anything that needs
   tests. Record any decision as a `D<n>` in the same step.
3. Gate: `cargo xtask check --quick`, plus `npm --prefix app/ui test` when
   the step touched `app/ui/`. Commit as Claude alone, with no trailer:

       git -c user.name=Claude -c user.email=noreply@anthropic.com commit -m "<area>: <what the step did>"

   Mark the step `[x]` with the short commit hash and rewrite `## Next`.
4. Don't end the turn between steps.

## Pausing

When the guard warns or denies, or the user asks to stop:

1. Finish only what keeps the tree green; never start a new step.
2. Commit. In the ledger set `status: paused` and `resume_after:` to the
   window's `resets_at` as a local time.
3. If the `CronCreate` tool is available, schedule a one-shot prompt for a
   few minutes after the reset, on a minute that is not :00 or :30:
   `Resume marathon <slug>`. It fires only while this session stays open
   and idle.
4. Tell the user: paused after step N of M, which window, when it resets,
   that the session resumes itself if left open, and that otherwise
   `claude --resume` followed by "resume marathon <slug>" continues it.
5. End the turn.

## Resuming

On "resume marathon <slug>", from the scheduled prompt or the user:

1. Read the ledger, then `git status` and `git log --oneline -5`. The tree
   must be clean, the branch `run/<slug>`, and the last checkpoint commit
   present; otherwise report the mismatch and stop.
2. Read `.claude/usage.json`. If a counting window is still at or past the
   warn threshold, go to Pausing and reschedule.
3. Set `status: active` and continue Executing.

## Finishing

Run the full `cargo xtask check`. Set `status: done`. Summarize what
landed, with commit hashes, the decisions recorded, and anything skipped
or left open. The user reviews the branch and decides how it reaches
`main`; pushing and merging are theirs.

## Ledger format

    ---
    run: <slug>
    status: active
    started: 2026-12-01 13:05
    resume_after:
    ---
    # <title>

    Checkpoint rule: every step ends with the gate green and a commit.

    ## Steps
    1. [ ] <step>
    2. [ ] <step>

    ## Next
    Step 1: <the concrete first action>

    ## Log
    - 13:05 started
