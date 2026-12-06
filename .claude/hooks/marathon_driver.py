"""Keep an active marathon run moving until its plan or its time box ends.

Claude Code runs this as a ``Stop`` hook. It looks for run ledgers under
``.claude/runs/`` whose frontmatter says ``status: active`` and decides
whether the turn may end:

- Unchecked steps remain: block the stop and name the next step.
- Every step is checked and the ledger has an ``until:`` deadline still in
  the future: block the stop and ask for the next batch of steps.
- The deadline has passed, or too little time is left for another batch:
  block the stop once and ask for the finishing summary.

Three guards keep this from running away. The hook stays quiet while the
usage record is at or past the warn threshold, and it never asks for a new
batch when there is no usage record to watch. It nudges only when the run
has changed since the previous nudge, so a stuck run ends the turn instead
of looping. And a run belongs to the first session the hook sees it in, so
other sessions in the same project are left alone. When a guard lets the
turn end, the user is told why. The script always exits 0; decisions travel
as JSON.

Thresholds come from ``CLAUDE_USAGE_WARN_PERCENT`` when set.
``CLAUDE_MARATHON_UNMONITORED=1`` allows new batches without a usage record.
"""

import json
import os
import re
import subprocess
import sys
import time
from pathlib import Path

USAGE_FILE = Path(".claude", "usage.json")
LEDGER_DIR = Path(".claude", "runs")
WINDOWS = ("five_hour", "seven_day")
UNTIL_FORMAT = "%Y-%m-%d %H:%M"
MIN_BATCH_SECONDS = 20 * 60
STATUS = re.compile(r"""^status:\s*["']?(\w+)["']?\s*$""", re.MULTILINE)
UNTIL = re.compile(r"""^until:[ \t]*["']?([^"'\r\n]*?)["']?[ \t]*$""", re.MULTILINE)
FRONTMATTER = re.compile(r"\A---\r?\n(.*?)\r?\n---\r?\n", re.DOTALL)
STEP = re.compile(r"^\s*(?:[-*]|\d+[.)])\s+\[([ xX])\]\s*(.+?)\s*$", re.MULTILINE)


def _threshold(name: str, default: float) -> float:
    """Read a percentage threshold from the environment.

    Args:
        name: The environment variable.
        default: The value when the variable is unset or not a number.

    Returns:
        The threshold as a percentage.
    """
    try:
        return float(os.environ.get(name, default))
    except ValueError:
        return default


def _payload() -> dict[str, object]:
    """Read the hook payload from stdin.

    Returns:
        The decoded JSON object, or an empty dict if stdin is not a JSON
        object.
    """
    try:
        payload: object = json.load(sys.stdin)
    except json.JSONDecodeError:
        return {}
    if not isinstance(payload, dict):
        return {}
    return {str(key): value for key, value in payload.items()}


def _project_dir(payload: dict[str, object]) -> Path:
    """Return the project root.

    Args:
        payload: The hook payload.

    Returns:
        ``CLAUDE_PROJECT_DIR`` when set, else the git top level of the
        payload's ``cwd``, else the nearest ancestor holding ``.claude/``,
        else that ``cwd``.
    """
    env_dir = os.environ.get("CLAUDE_PROJECT_DIR", "")
    if env_dir:
        return Path(env_dir)
    cwd = Path(str(payload.get("cwd", ".")))
    result = subprocess.run(
        ["git", "rev-parse", "--show-toplevel"],
        cwd=cwd,
        capture_output=True,
        text=True,
        check=False,
    )
    if result.returncode == 0 and result.stdout.strip():
        return Path(result.stdout.strip())
    for candidate in (cwd, *cwd.resolve().parents):
        if (candidate / ".claude").is_dir():
            return candidate
    return cwd


def _usage_percent(project_dir: Path) -> float | None:
    """Return the highest percentage among the usage windows still counting.

    Args:
        project_dir: The project root holding ``.claude/usage.json``.

    Returns:
        The percentage, ``0.0`` when every recorded window has reset, or
        ``None`` when there is no usage record with rate-limit data.
    """
    try:
        record: object = json.loads(
            (project_dir / USAGE_FILE).read_text(encoding="utf-8")
        )
    except (OSError, json.JSONDecodeError):
        return None
    if not isinstance(record, dict):
        return None
    now = time.time()
    rate_limits = record.get("rate_limits")
    if not isinstance(rate_limits, dict):
        return None
    worst = 0.0
    for name in WINDOWS:
        window = rate_limits.get(name)
        if not isinstance(window, dict):
            continue
        used = window.get("used_percentage")
        resets_at = window.get("resets_at")
        if (
            isinstance(used, int | float)
            and isinstance(resets_at, int | float)
            and resets_at > now
        ):
            worst = max(worst, float(used))
    return worst


def _owned(ledger: Path, session_id: str) -> bool:
    """Bind an active run to one session and report whether it is this one.

    The owner is kept in ``<slug>.session`` next to the ledger. An empty or
    missing file means the run is unclaimed, and this session claims it.

    Args:
        ledger: The run ledger.
        session_id: The session that is stopping, or ``""`` when unknown.

    Returns:
        ``True`` when this session owns the run or no session is known.
    """
    if not session_id:
        return True
    marker = ledger.with_suffix(".session")
    try:
        owner = marker.read_text(encoding="utf-8").strip()
    except OSError:
        owner = ""
    if owner:
        return owner == session_id
    try:
        marker.write_text(session_id, encoding="utf-8")
    except OSError:
        return True
    return True


def _active_ledger(project_dir: Path, session_id: str) -> tuple[Path, str] | None:
    """Find the ledger of an active run that this session owns.

    A ledger that is not active loses its owner, so whichever session
    resumes the run claims it.

    Args:
        project_dir: The project root.
        session_id: The session that is stopping, or ``""`` when unknown.

    Returns:
        The first owned ledger whose frontmatter says ``status: active``
        with its text, or ``None``.
    """
    ledger_dir = project_dir / LEDGER_DIR
    if not ledger_dir.is_dir():
        return None
    for ledger in sorted(ledger_dir.glob("*.md")):
        try:
            text = ledger.read_text(encoding="utf-8")
        except OSError:
            continue
        frontmatter = FRONTMATTER.match(text)
        if frontmatter is None:
            continue
        status = STATUS.search(frontmatter.group(1))
        if status is None or status.group(1).lower() != "active":
            ledger.with_suffix(".session").unlink(missing_ok=True)
            continue
        if _owned(ledger, session_id):
            return ledger, text
    return None


def _deadline(text: str) -> float | str | None:
    """Read the run's deadline from the ledger frontmatter.

    Args:
        text: The ledger text.

    Returns:
        The deadline as a Unix timestamp, the raw value when it is not a
        local ``YYYY-MM-DD HH:MM`` time, or ``None`` when the ledger has no
        ``until:`` value.
    """
    frontmatter = FRONTMATTER.match(text)
    if frontmatter is None:
        return None
    match = UNTIL.search(frontmatter.group(1))
    if match is None or not match.group(1).strip():
        return None
    value = str(match.group(1)).strip().replace("T", " ")
    try:
        return time.mktime(time.strptime(value, UNTIL_FORMAT))
    except (ValueError, OverflowError):
        return value


def _changed(ledger: Path, state: str) -> str:
    """Record a nudge and report whether the run changed since the last one.

    Args:
        ledger: The run ledger.
        state: The checked and total step counts and the kind of nudge.

    Returns:
        ``"new"`` when the previous nudge was for a different state,
        ``"stuck"`` the first time the state repeats, and ``"told"`` after
        that.
    """
    marker = ledger.with_suffix(".nudge")
    try:
        previous = marker.read_text(encoding="utf-8").splitlines()
    except OSError:
        previous = []
    if previous[:1] != [state]:
        verdict = "new"
    elif len(previous) == 1:
        verdict = "stuck"
    else:
        verdict = "told"
    try:
        marker.write_text(
            state if verdict == "new" else f"{state}\nstuck", encoding="utf-8"
        )
    except OSError:
        return "told"
    return verdict


def _span(seconds: float) -> str:
    """Format a duration.

    Args:
        seconds: The duration in seconds.

    Returns:
        ``"4h10m"``.
    """
    hours, minutes = divmod(max(0, int(seconds)) // 60, 60)
    return f"{hours}h{minutes:02d}m"


def _emit(output: dict[str, str]) -> None:
    """Send a hook response to Claude Code.

    Args:
        output: The response fields.
    """
    sys.stdout.write(json.dumps(output))


def _decide(
    ledger: Path, text: str, usage: float | None
) -> tuple[str, str, bool] | None:
    """Choose the nudge for an active run.

    Args:
        ledger: The run ledger.
        text: The ledger text.
        usage: The highest counting usage percentage, or ``None`` when no
            usage record exists.

    Returns:
        The kind of nudge (``step``, ``batch``, ``finish``, or ``until``),
        the message for Claude, and whether usage at the warn threshold
        withholds it; or ``None`` when the turn may simply end.
    """
    name = ledger.stem
    steps = STEP.findall(text)
    completed = sum(1 for mark, _ in steps if mark != " ")
    pending = [
        (number, step)
        for number, (mark, step) in enumerate(steps, start=1)
        if mark == " "
    ]
    progress = f"{completed} of {len(steps)} steps done"
    deadline = _deadline(text)
    if isinstance(deadline, str):
        return (
            "until",
            (
                f"Marathon '{name}': `until: {deadline}` in the ledger is not a local time in the "
                "form `YYYY-MM-DD HH:MM`, so the time box is not being honoured. Rewrite it "
                "(run `date` for the current time) and continue."
            ),
            False,
        )
    remaining = None if deadline is None else deadline - time.time()
    if remaining is not None and (
        remaining <= 0 or (not pending and remaining < MIN_BATCH_SECONDS)
    ):
        reason = (
            "the deadline has passed"
            if remaining <= 0
            else f"only {_span(remaining)} is left, too little for another batch"
        )
        return (
            "finish",
            (
                f"Marathon '{name}': {progress} and {reason}. Start no new step. If a step is "
                "half done, finish it only if that is quick; otherwise return to the last "
                "checkpoint and leave the step unchecked. Then follow Finishing in `/marathon`: "
                "set `status: done` and `ended: deadline` in the ledger and give the summary."
            ),
            False,
        )
    left = "" if remaining is None else f" {_span(remaining)} left until the deadline."
    if pending:
        number, step = pending[0]
        return (
            "step",
            (
                f"Marathon '{name}': {progress} and the run is active.{left} Continue with step "
                f"{number}: {step}\n"
                "Read `.claude/usage.json` first. Finish the step, run the gate, commit, check "
                "it off in the ledger, and keep going. If you must stop (usage warning, blocked, "
                "or the user asked), set `status: paused` in the ledger first so this hook "
                "stays quiet."
            ),
            True,
        )
    if remaining is None:
        return None
    if usage is None and os.environ.get("CLAUDE_MARATHON_UNMONITORED", "") != "1":
        _emit(
            {
                "systemMessage": (
                    f"Marathon '{name}': every step is done with{left} No new batch is "
                    "planned because there is no usage record in .claude/usage.json to "
                    "watch. Set CLAUDE_MARATHON_UNMONITORED=1 to allow it."
                )
            }
        )
        return None
    return (
        "batch",
        (
            f"Marathon '{name}': all {len(steps)} steps are done and the run is time-boxed.{left} "
            "Follow Next batch in `/marathon` (re-read the skill and the ledger): read "
            "`.claude/usage.json`, gather candidates, keep only those that pass the quality "
            "bar, append them to the ledger as the next batch, tell the user in one line, and "
            "continue. If fewer than two pass, do not invent work: set `status: done` and "
            "`ended: exhausted` and follow Finishing."
        ),
        True,
    )


def main() -> int:
    """Block the stop while an active run has work left and is progressing.

    Returns:
        Always ``0``; a block decision travels as JSON on stdout.
    """
    warn_percent = _threshold("CLAUDE_USAGE_WARN_PERCENT", 80.0)
    payload = _payload()
    project_dir = _project_dir(payload)
    session_id = payload.get("session_id")
    found = _active_ledger(
        project_dir, session_id if isinstance(session_id, str) else ""
    )
    if found is None:
        return 0
    ledger, text = found
    usage = _usage_percent(project_dir)
    decision = _decide(ledger, text, usage)
    if decision is None:
        return 0
    kind, message, usage_bound = decision
    if usage_bound and usage is not None and usage >= warn_percent:
        _emit(
            {
                "systemMessage": (
                    f"Marathon '{ledger.stem}': not continuing while usage is at "
                    f"{usage:.0f}% (warn threshold {warn_percent:.0f}%). The run should be "
                    "paused in the ledger and resumes after the window resets."
                )
            }
        )
        return 0
    steps = STEP.findall(text)
    completed = sum(1 for mark, _ in steps if mark != " ")
    verdict = _changed(ledger, f"{kind} {completed}/{len(steps)}")
    if verdict == "stuck":
        _emit(
            {
                "systemMessage": (
                    f"Marathon '{ledger.stem}': no progress since the last nudge, so the "
                    "turn ends here. The ledger is still active; say "
                    f"'resume marathon {ledger.stem}' to continue."
                )
            }
        )
    if verdict != "new":
        return 0
    _emit({"decision": "block", "reason": message})
    return 0


if __name__ == "__main__":
    sys.exit(main())
