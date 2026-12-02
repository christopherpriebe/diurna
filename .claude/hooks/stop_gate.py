"""Refuse to end a turn while the fast checks fail.

Claude Code runs this as a ``Stop`` hook. It looks at the uncommitted
changes and runs only what they can break:

- Rust (``.rs``, ``.wit``, ``Cargo.toml``, ``Cargo.lock``, ``.cargo/``):
  ``cargo fmt --check``, then ``cargo clippy --workspace --all-targets``
  with warnings denied, then ``cargo test`` for the packages that own the
  changed ``.rs`` files. A failed clippy skips the tests.
- UI (``app/ui/``): ``npm --prefix app/ui test`` (``tsc`` and vitest), when
  npm is on the PATH and ``app/ui/node_modules`` exists.

Docs-only or tooling-only changes run nothing. When clippy fails only
because the machine lacks a system library (a ``-sys`` build script that
cannot find it through pkg-config, such as the WebKitGTK and D-Bus
libraries Tauri links), the checks run again without the desktop app crate
and a note says so; nothing in the code can fix a missing system package.
If any check fails, it
answers with a block decision whose reason carries the output, so Claude
keeps working instead of ending the turn. A failure identical to the one
reported at the previous stop lets the turn end, so a stuck turn cannot
loop. The full gate stays ``cargo xtask check``. The script always exits 0;
decisions travel as JSON.
"""

import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tomllib
from pathlib import Path

LAST_FAILURE_FILE = Path(".claude", ".stop-gate-last")
UI_DIR = Path("app", "ui")
RUST_SUFFIXES = frozenset({".rs", ".wit"})
RUST_NAMES = frozenset({"Cargo.toml", "Cargo.lock"})
VOLATILE = re.compile(r"\b\d+(?:\.\d+)?m?s\b|0x[0-9a-f]+")
MAX_REPORT_CHARS = 12_000
# The one crate that links the platform libraries Tauri needs; a machine
# without them can still check everything else.
DESKTOP_APP_PACKAGE = "diurna-app"
MISSING_SYSTEM_LIBRARY = re.compile(
    r"failed to run custom build command for `[\w-]+-sys .*?"
    r"(?:The system library `([\w.+-]+)` required by crate|No package '([\w.+-]+)' found)",
    re.DOTALL,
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


def _project_dir(payload: dict[str, object]) -> Path:
    """Return the project root.

    Args:
        payload: The hook payload.

    Returns:
        ``CLAUDE_PROJECT_DIR`` when set, else the git top level of the
        payload's ``cwd``, else that ``cwd``.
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
    return cwd


def _git_lines(argv: list[str], project_dir: Path) -> list[str]:
    """Run a git command and return its non-empty output lines.

    Args:
        argv: The git arguments, without ``git``.
        project_dir: The repository root.

    Returns:
        The output lines, empty when git fails.
    """
    result = subprocess.run(
        ["git", *argv], cwd=project_dir, capture_output=True, text=True, check=False
    )
    if result.returncode != 0:
        return []
    return [line for line in result.stdout.splitlines() if line.strip()]


def _changed_files(project_dir: Path) -> list[Path]:
    """List the files changed against ``HEAD``, staged or not, plus untracked ones.

    Args:
        project_dir: The repository root.

    Returns:
        Paths relative to the root; deleted files included.
    """
    names = _git_lines(["diff", "--name-only", "HEAD"], project_dir)
    names += _git_lines(["ls-files", "--others", "--exclude-standard"], project_dir)
    return [Path(name) for name in dict.fromkeys(names)]


def _is_rust(path: Path) -> bool:
    """Report whether a change can affect the Rust build.

    Args:
        path: A changed path, relative to the root.

    Returns:
        ``True`` for Rust sources, WIT files, manifests, lock file, and
        ``.cargo/`` configuration.
    """
    return (
        path.suffix in RUST_SUFFIXES
        or path.name in RUST_NAMES
        or (bool(path.parts) and path.parts[0] == ".cargo")
    )


def _is_ui(path: Path) -> bool:
    """Report whether a change is in the UI package.

    Args:
        path: A changed path, relative to the root.

    Returns:
        ``True`` when the path is under ``app/ui/``.
    """
    return path.parts[: len(UI_DIR.parts)] == UI_DIR.parts


def _package_name(manifest: Path) -> str | None:
    """Read the package name from a crate manifest.

    Args:
        manifest: A ``Cargo.toml``.

    Returns:
        ``package.name``, or ``None`` for a virtual manifest or an
        unreadable file.
    """
    try:
        with manifest.open("rb") as handle:
            data = tomllib.load(handle)
    except (OSError, tomllib.TOMLDecodeError):
        return None
    package = data.get("package")
    name = package.get("name") if isinstance(package, dict) else None
    return name if isinstance(name, str) else None


def _owning_packages(project_dir: Path, files: list[Path]) -> list[str]:
    """Find the packages that own the changed Rust sources.

    Args:
        project_dir: The workspace root.
        files: Changed paths, relative to the root.

    Returns:
        Package names in first-seen order, from the nearest ancestor
        ``Cargo.toml`` with a ``[package]`` table of each ``.rs`` file.
    """
    root = project_dir.resolve()
    packages: dict[str, None] = {}
    for file in files:
        if file.suffix != ".rs":
            continue
        for directory in (project_dir / file).resolve().parents:
            if not directory.is_relative_to(root):
                break
            manifest = directory / "Cargo.toml"
            if manifest.is_file():
                name = _package_name(manifest)
                if name is not None:
                    packages[name] = None
                    break
    return list(packages)


def _run(argv: list[str], project_dir: Path) -> str | None:
    """Run one check in the project.

    Args:
        argv: The command line.
        project_dir: The directory to run in.

    Returns:
        The command and the tail of its output when it failed, or ``None``
        when it passed.
    """
    try:
        result = subprocess.run(
            argv, cwd=project_dir, capture_output=True, text=True, check=False
        )
    except OSError as error:
        return f"$ {' '.join(argv)}\ncould not be run: {error}"
    if result.returncode == 0:
        return None
    output = f"{result.stdout}{result.stderr}".rstrip()
    if len(output) > MAX_REPORT_CHARS:
        output = "[...]\n" + output[-MAX_REPORT_CHARS:]
    return f"$ {' '.join(argv)}\n{output}"


def _missing_system_library(report: str) -> str | None:
    """Name the system library whose absence broke a build, if that is the cause.

    Args:
        report: A failed command's report from :func:`_run`.

    Returns:
        The library name (``dbus-1``), or ``None`` when the failure is
        something else.
    """
    match = MISSING_SYSTEM_LIBRARY.search(report)
    if match is None:
        return None
    return match.group(1) or match.group(2)


def _clippy(project_dir: Path, exclude: list[str]) -> str | None:
    """Lint the workspace, warnings denied.

    Args:
        project_dir: The workspace root.
        exclude: Packages to leave out.

    Returns:
        The failure report, or ``None`` when clippy passed.
    """
    argv = ["cargo", "clippy", "--workspace", "--all-targets", "--quiet"]
    for package in exclude:
        argv += ["--exclude", package]
    return _run([*argv, "--", "-D", "warnings"], project_dir)


def _rust_checks(project_dir: Path, files: list[Path]) -> tuple[list[str], list[str]]:
    """Format-check, lint, and test what the Rust changes touch.

    Args:
        project_dir: The workspace root.
        files: Changed paths, relative to the root.

    Returns:
        The failure reports (empty when everything passed) and notes about
        checks left out on this machine.
    """
    reports: list[str] = []
    notes: list[str] = []
    fmt = _run(["cargo", "fmt", "--check"], project_dir)
    if fmt is not None:
        reports.append(fmt)
    excluded: list[str] = []
    clippy = _clippy(project_dir, excluded)
    library = None if clippy is None else _missing_system_library(clippy)
    if library is not None:
        excluded = [DESKTOP_APP_PACKAGE]
        notes.append(
            f"Stop gate: this machine lacks the system library `{library}`, so "
            f"{DESKTOP_APP_PACKAGE} was not linted or tested; the rest of the workspace was. "
            "Install the Tauri prerequisites to check it here."
        )
        clippy = _clippy(project_dir, excluded)
    if clippy is not None:
        reports.append(clippy)
        reports.append("cargo test skipped: clippy failed.")
        return reports, notes
    packages = [p for p in _owning_packages(project_dir, files) if p not in excluded]
    if packages:
        argv = ["cargo", "test", "--quiet"]
        for package in packages:
            argv += ["-p", package]
        tests = _run(argv, project_dir)
        if tests is not None:
            reports.append(tests)
    return reports, notes


def _ui_checks(project_dir: Path) -> list[str]:
    """Type-check and test the UI when its dependencies are installed.

    Args:
        project_dir: The project root.

    Returns:
        The failure report, empty when the checks passed or could not run
        (no npm on the PATH, or no ``node_modules``).
    """
    npm = shutil.which("npm")
    if npm is None or not (project_dir / UI_DIR / "node_modules").is_dir():
        return []
    report = _run([npm, "--prefix", str(UI_DIR), "test", "--silent"], project_dir)
    return [] if report is None else [report]


def _is_repeat(project_dir: Path, reports: list[str]) -> bool:
    """Record the failure and report whether it matches the previous one.

    Args:
        project_dir: The project root holding the marker.
        reports: The failure reports; empty clears the marker.

    Returns:
        ``True`` when the same failures, ignoring timings, were already
        reported at the last stop.
    """
    marker = project_dir / LAST_FAILURE_FILE
    if not reports:
        marker.unlink(missing_ok=True)
        return False
    normalized = VOLATILE.sub("", "\n".join(reports))
    digest = hashlib.sha256(normalized.encode("utf-8")).hexdigest()
    try:
        previous = marker.read_text(encoding="utf-8").strip()
    except OSError:
        previous = ""
    marker.parent.mkdir(parents=True, exist_ok=True)
    marker.write_text(digest, encoding="utf-8")
    return digest == previous


def main() -> int:
    """Run the checks the changes call for and block the stop while they fail.

    Returns:
        Always ``0``; the decision travels as JSON on stdout.
    """
    payload = _payload()
    project_dir = _project_dir(payload)
    files = _changed_files(project_dir)
    reports: list[str] = []
    notes: list[str] = []
    if (project_dir / "Cargo.toml").is_file() and any(map(_is_rust, files)):
        rust_reports, notes = _rust_checks(project_dir, files)
        reports += rust_reports
    if any(map(_is_ui, files)):
        reports += _ui_checks(project_dir)
    if not reports:
        _is_repeat(project_dir, reports)
        if notes:
            sys.stdout.write(json.dumps({"systemMessage": "\n".join(notes)}))
        return 0
    if _is_repeat(project_dir, reports):
        sys.stdout.write(
            json.dumps(
                {
                    "systemMessage": "Stop gate: the same failures as at the previous stop remain; "
                    "letting the turn end."
                }
            )
        )
        return 0
    sys.stdout.write(
        json.dumps(
            {
                "decision": "block",
                "reason": "Stop gate failed. Fix these before finishing:\n\n"
                + "\n\n".join(notes + reports),
            }
        )
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
