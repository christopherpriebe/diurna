"""Keep the reviewer subagent read-only.

Claude Code runs this as a ``PreToolUse`` hook for ``Bash``. Inside a
subagent the payload carries ``agent_type``. The ``reviewer`` agent has no
edit tools, but a shell can still write; this hook allows it only commands
that inspect: git inspection, the project's checkers, and common file
viewers, with no redirection, substitution, or backgrounding. Other agents
and the main session pass through. It always exits 0; decisions travel as
JSON.
"""

import json
import re
import sys

SEGMENT_SEPARATOR = re.compile(r"\|\||&&|\||;|\n")
FORBIDDEN = re.compile(r"[&$`<>]")
REVIEWER_COMMAND = re.compile(
    r"^\s*("
    r"git\s+(status|diff|log|show|blame)"
    r"|cargo\s+(check|test|clippy|doc|tree|metadata)"
    r"|cargo\s+fmt\s+(--all\s+)?--check"
    r"|cargo\s+xtask\s+(check|validate)"
    r"|npm\s+--prefix\s+app/ui\s+(run\s+)?(test|build)"
    r"|ls|cat|head|tail|wc|grep|rg|find|pwd|diff|tree|sort|uniq|cut|file|stat|du"
    r")\b"
)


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


def _is_read_only_command(payload: dict[str, object]) -> bool:
    """Report whether a Bash command only inspects.

    Args:
        payload: The hook payload.

    Returns:
        ``True`` when every pipeline segment starts with an allowed program
        and no redirection, substitution, or backgrounding appears.
    """
    tool_input = payload.get("tool_input")
    if not isinstance(tool_input, dict):
        return False
    command = tool_input.get("command")
    if not isinstance(command, str):
        return False
    segments = [part for part in SEGMENT_SEPARATOR.split(command) if part.strip()]
    return bool(segments) and all(
        REVIEWER_COMMAND.match(part) and not FORBIDDEN.search(part) for part in segments
    )


def main() -> int:
    """Deny the reviewer any shell command that is not inspection.

    Returns:
        Always ``0``; decisions travel as JSON on stdout.
    """
    payload = _payload()
    if (
        payload.get("agent_type") == "reviewer"
        and payload.get("tool_name") == "Bash"
        and not _is_read_only_command(payload)
    ):
        sys.stdout.write(
            json.dumps(
                {
                    "hookSpecificOutput": {
                        "hookEventName": "PreToolUse",
                        "permissionDecision": "deny",
                        "permissionDecisionReason": (
                            "The reviewer is read-only. Allowed: git status/diff/log/show/blame, "
                            "cargo check/test/clippy/doc/tree/metadata, cargo fmt --check, "
                            "cargo xtask check/validate, npm --prefix app/ui test/build, and file "
                            "viewers such as cat, grep, rg, find, head, tail, without redirection "
                            "or substitution."
                        ),
                    }
                }
            )
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
