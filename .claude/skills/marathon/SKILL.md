---
name: marathon
description: Execute a long, multi-step Diurna plan over hours, or keep working until a wall-clock deadline ("work for the next 12 hours"), with a committed checkpoint per step, pausing cleanly when the 5-hour or weekly usage window nears its limit and resuming after it resets. Keeps a run ledger under .claude/runs/. Use for work the user expects to take many hours, for any request with a time budget, or to resume such a run.
argument-hint: <run name> [until <time> | for <duration>] | resume <run name>
---

Marathon: $ARGUMENTS

A marathon is a plan executed step by step where every step ends in a
committed checkpoint, so the run can stop at any boundary and continue later
in this session or another. Three parts of the harness carry it:

- `.claude/usage.json`, written by the status line after every assistant
  message, holds the 5-hour and weekly usage windows.
- The usage guard (a PreToolUse hook) warns at the warn threshold and, at
  the stop threshold, allows only checkpoint actions. It applies to
  subagents too.
- The marathon driver (a Stop hook) sends you back if you stop while the
  ledger is `active`: to the next step, or, when the ledger has an `until:`
  deadline that has not passed, to plan the next batch. It stays quiet at
  the warn threshold, when the run has not changed since its last nudge,
  and in sessions other than the one running the run.

Checkpoints are committed without the user reviewing each step, so they
are Claude's commits alone (see Commits in `CLAUDE.md`).

Usage comes first. The user's allowance is limited: a time budget is
permission to work that long, never a target for how much usage to spend.

## Starting

0. Branch: a marathon runs on `run/<slug>`, cut from an up-to-date `main`
   (`git switch main`, `git pull --ff-only` when a remote exists,
   `git switch -c run/<slug>`). Never on `main` itself.
1. The plan comes from the conversation: `/plan` output or the user's own
   list. Cut it into steps that each take well under an hour and end with
   the gate green. A batch is 5 to 10 steps; never more than 20.
2. Time box. If the user gave a duration or an end time, run `date` and
   work out the deadline as a local time; never guess the current time.
   Without a time budget there is no deadline and the run ends with its
   plan.
3. Feasibility, before any step:
   - Run `cargo xtask check --quick` (the full `cargo xtask check` when the
     plan touches `app/ui/` or feature-gated code). A gate that is red, or
     that cannot build part of the workspace, before you start is reported, and
     fixing it is step 1 or the run does not start.
   - For every step, name the toolchains, system libraries, and services
     it needs and check each one (`command -v`, `pkg-config --exists`, a
     trial build of the affected part). A step that cannot build or be
     gated here is blocked.
   - Never suggest an install command from memory. Check that the package
     exists for this OS release (`. /etc/os-release`, then
     `apt-cache policy <pkg>` or the platform's equivalent). When the
     release is too old to have it and `docker` is available, suggest a
     container, and say what that would unblock.
   - Read `.claude/usage.json`. No file, or no `rate_limits` in it, means
     usage cannot be watched: say so, and say that the driver will then not
     plan new batches.
4. Write the ledger at `.claude/runs/<slug>.md` (gitignored) in the format
   below, with `status: active`. Blocked steps go under `## Blocked` with
   the reason, not under `## Steps`.
5. Tell the user, and wait for an answer only if something is blocked or
   usage cannot be watched:
   - the steps, that each gets its own commit, and how pausing works;
   - with a time box: the deadline, your estimate of how much of it the
     plan fills (count about 30 minutes a step), and that the rest is
     filled by batches found as described under Next batch, or the run ends
     early and says so;
   - everything blocked, why, and what would unblock it;
   - current usage in both windows, and that the run pauses at the warn
     threshold;
   - that the run lives in this session: it survives a closed terminal
     only if the session was started with `claude --bg`.

## Executing

Repeat until every step is checked:

1. Read `.claude/usage.json`. If any window whose `resets_at` is still in
   the future is at or past the warn threshold (80% unless
   `CLAUDE_USAGE_WARN_PERCENT` says otherwise), go to Pausing instead of
   starting a step. Check again before every subagent you start.
2. With a deadline, run `date`. If it has passed, or the step cannot finish
   before it, go to Finishing.
3. Do the next unchecked step, following steps 2 to 6 of `/feature`
   (implementer, test check, refactorer, reviewer) for anything that needs
   tests; delegate per the model table in `CLAUDE.md`. Record any decision
   as a `D<n>` in the same step.
4. Gate: `cargo xtask check --quick`, plus `npm --prefix app/ui test` when
   the step touched `app/ui/`. Commit as Claude alone, with no trailer:

       git -c user.name=Claude -c user.email=noreply@anthropic.com commit -m "<area>: <what the step did>"

   Mark the step `[x]` with the short commit hash and rewrite `## Next`.
5. Don't end the turn between steps. A step that fails twice moves to
   `## Blocked` with what you tried; go on with the next one.

Parallel work. One step at a time, always: steps never run in parallel,
because each ends in its own gate and commit. Inside a step you may run up
to three `implementer` subagents at once when the work splits into disjoint
sets of files, the tests are already written, and every counting usage
window is below 50%. Give each its files by name. Gate and commit once,
after all of them return. Above 50%, or when files overlap, work serially.

## Next batch

Only for a run with a deadline, when every step is checked and the deadline
has not passed.

1. Read `.claude/usage.json` and run `date`. At the warn threshold, go to
   Pausing. With less than about 30 minutes left, go to Finishing.
2. Gather candidates, in this order, stopping when you have a batch:
   - items the user asked for that are not done, and entries under
     `## Blocked` that have become possible;
   - known issues in `ROADMAP.md`, `TODO.md`, or the issue tracker, when
     the project has them;
   - a test audit or a behaviour-preserving refactor pass over a crate or
     module the run has not covered yet;
   - one audit by the `reviewer` subagent: public behaviors with no test,
     tests that cannot fail, and code that contradicts the architecture or
     design documents. Ask for findings with file and line.
3. Quality bar. A candidate becomes a step only if it names its evidence (a
   file and line, a missing test for a named behavior, a document the code
   contradicts, a roadmap entry) and the user reviewing the branch would
   want it. Not steps: renames and reformatting, comment or docstring
   churn, tests added to raise a coverage number, abstractions for needs
   nobody has yet, and any new feature or public interface the user or the
   roadmap did not ask for.
4. Fewer than two candidates pass: the work is exhausted. Do not invent
   more. Go to Finishing with `ended: exhausted`.
5. Otherwise append `## Batch <n>` with 5 to 10 steps to the ledger,
   numbered on from the last step, each with its evidence. Log it, tell the
   user in one line (batch number, time left, usage in both windows, the
   step titles), and continue Executing without waiting.

## Pausing

When the guard warns or denies, or the user asks to stop:

1. Finish only what keeps the tree green; never start a new step. Stop
   running subagents or let them return; start none.
2. Commit. In the ledger set `status: paused` and `resume_after:` to the
   window's `resets_at` as a local time. If the run has a deadline and the
   window resets after it, go to Finishing with `ended: usage` instead.
3. If the `CronCreate` tool is available, schedule a one-shot prompt for a
   few minutes after the reset, on a minute that is not :00 or :30:
   `Resume marathon <slug>`. It fires only while this session stays open
   and idle.
4. Tell the user: paused after step N of M, which window, when it resets,
   that the session resumes itself if left open, and that otherwise
   `claude --resume` followed by "resume marathon <slug>" continues it.
   With a deadline, say that it does not move: paused time counts.
5. End the turn.

## Resuming

On "resume marathon <slug>", from the scheduled prompt or the user:

1. Read the ledger, then `git status` and `git log --oneline -5`. The tree
   must be clean and the last checkpoint commit present; otherwise report
   the mismatch and stop.
2. Read `.claude/usage.json`. If a counting window is still at or past the
   warn threshold, go to Pausing and reschedule.
3. Write `.claude/runs/<slug>.session` with empty content, so the driver
   binds the run to this session. Set `status: active` and continue
   Executing; with a deadline that has passed, go to Finishing.

## Finishing

Run the full `cargo xtask check`. Set `status: done` and, in a run with a
deadline, `ended:` to `deadline`, `exhausted`, `blocked`, or `usage`.
Summarize:

- why the run ended, and with a time box, the time worked against the time
  asked for; if it ended early, say so first;
- what landed, with commit hashes, by batch;
- everything under `## Blocked` or skipped, with the reason and what would
  unblock it;
- usage in both windows at the end.

The user reviews the branch and decides how it reaches `main`; pushing
and merging are theirs.

## Ledger format

    ---
    run: <slug>
    status: active
    started: 2026-10-21 13:05
    until: 2026-10-22 01:05
    ended:
    resume_after:
    ---
    # <title>

    Checkpoint rule: every step ends with the gate green and a commit.

    ## Steps
    1. [ ] <step>
    2. [ ] <step>

    ## Batch 2
    3. [ ] <step> (evidence: <file:line or source>)

    ## Blocked
    - <step>: <what is missing, what would unblock it>

    ## Next
    Step 1: <the concrete first action>

    ## Log
    - 13:05 started, until 01:05

`until:` is a local time in exactly that form; leave it empty for a run
with no time box. Checkboxes appear only on steps.
