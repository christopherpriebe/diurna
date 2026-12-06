//! Running the `diurna` binary against a temporary data folder.
//!
//! Every run passes `--data-dir <tempdir>` (or deliberately not, for the
//! environment-variable tests, with the folder in the variable) and removes
//! `DIURNA_DATA_DIR` from the environment first, so no test can touch a real
//! data folder.

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// What one run of the binary did.
#[derive(Debug)]
pub struct Run {
    /// The exit code.
    pub code: i32,
    /// Standard output.
    pub stdout: String,
    /// Standard error.
    pub stderr: String,
}

impl Run {
    /// Panics with both streams unless the run exited with `code`.
    #[track_caller]
    pub fn expect_code(self, code: i32) -> Self {
        assert_eq!(self.code, code, "{self:#?}");
        self
    }

    /// Panics unless the run succeeded.
    #[track_caller]
    pub fn ok(self) -> Self {
        self.expect_code(0)
    }

    /// Standard output parsed as one JSON value.
    #[track_caller]
    pub fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.stdout)
            .unwrap_or_else(|e| panic!("stdout is not JSON ({e}): {self:#?}"))
    }
}

/// Runs `diurna --data-dir <dir> <args...>` with `DIURNA_DATA_DIR` unset.
pub fn diurna(dir: &Path, args: &[&str]) -> Run {
    let mut command = base();
    command.arg("--data-dir").arg(dir).args(args);
    run(command)
}

/// Runs `diurna --data-dir <dir> <args...>` with `cwd` as its current
/// directory, for the paths a command takes relative to it.
pub fn diurna_in(cwd: &Path, dir: &Path, args: &[&str]) -> Run {
    let mut command = base();
    command
        .current_dir(cwd)
        .arg("--data-dir")
        .arg(dir)
        .args(args);
    run(command)
}

/// Runs `diurna <args...>` with no `--data-dir` and `DIURNA_DATA_DIR` set to
/// `var` if given. The caller passes a temporary folder in `var` (or no
/// folder-reading command at all), never a real one.
pub fn diurna_env(var: Option<&Path>, args: &[&str]) -> Run {
    let mut command = base();
    if let Some(var) = var {
        command.env("DIURNA_DATA_DIR", var);
    }
    command.args(args);
    run(command)
}

/// Runs `diurna --data-dir <dir> <args...>` with `input` on its standard
/// input, which is then closed.
pub fn diurna_stdin(dir: &Path, args: &[&str], input: &str) -> Run {
    let mut command = base();
    command.arg("--data-dir").arg(dir).args(args);
    command.stdin(Stdio::piped());
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the diurna binary runs");
    let mut stdin = child.stdin.take().expect("a piped stdin");
    // The tool may exit before it reads (a usage error); a broken pipe is fine.
    let _ = stdin.write_all(input.as_bytes());
    drop(stdin);
    finish(child)
}

/// Runs `diurna --data-dir <dir> <args...>` with a standard input that stays
/// open and empty, as a terminal's does, and fails the test if the tool is
/// still waiting for it after a minute (a slow machine is not a tool waiting, a read of standard input is).
#[track_caller]
pub fn diurna_open_stdin(dir: &Path, args: &[&str]) -> Run {
    let mut command = base();
    command.arg("--data-dir").arg(dir).args(args);
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the diurna binary runs");
    // Held until the tool has exited.
    let _stdin = child.stdin.take();
    let started = Instant::now();
    while child.try_wait().expect("waits").is_none() {
        if started.elapsed() > Duration::from_secs(60) {
            let _ = child.kill();
            panic!("diurna {args:?} waits for standard input");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    finish(child)
}

/// Runs `diurna --data-dir <dir> <args...>` with `input` written to its
/// standard input, which then stays open as a pipe from a program that has
/// more to say (`tail -f`). Fails the test if the tool is still waiting after
/// a minute.
#[track_caller]
pub fn diurna_stdin_held_open(dir: &Path, args: &[&str], input: &str) -> Run {
    let mut command = base();
    command.arg("--data-dir").arg(dir).args(args);
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the diurna binary runs");
    let mut stdin = child.stdin.take().expect("a piped stdin");
    // The tool may exit before it has read it all; a broken pipe is fine.
    let _ = stdin.write_all(input.as_bytes());
    let _ = stdin.flush();
    let started = Instant::now();
    while child.try_wait().expect("waits").is_none() {
        if started.elapsed() > Duration::from_secs(60) {
            let _ = child.kill();
            panic!("diurna {args:?} waits for the end of standard input");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    drop(stdin);
    finish(child)
}

fn finish(child: std::process::Child) -> Run {
    let output = child.wait_with_output().expect("the tool finishes");
    Run {
        code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

fn base() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_diurna"));
    command.env_remove("DIURNA_DATA_DIR");
    command
}

fn run(mut command: Command) -> Run {
    let output = command.output().expect("the diurna binary runs");
    Run {
        // A signal has no code; -1 fails every `expect_code`.
        code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

/// Drops a lock taken with `lock_data_dir` and waits until the folder can be
/// locked again, so the run after it does not find the lock still held.
///
/// Another test thread that spawns a process at the moment of the drop holds
/// a duplicate of the lock file's descriptor between its fork and its exec,
/// and the `flock` lasts until that duplicate closes too. Real use has no
/// such window (the app and the tool are separate processes), so the test
/// waits for the lock instead of the tool retrying it.
pub fn release(held: diurna_api::data_dir::DataDirLock, dir: &Path) {
    drop(held);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match diurna_api::data_dir::lock_data_dir(dir) {
            Ok(probe) => {
                drop(probe);
                return;
            }
            Err(e) if Instant::now() >= deadline => {
                panic!("the folder is still locked 10 s after the drop: {e}")
            }
            Err(_) => std::thread::sleep(Duration::from_millis(20)),
        }
    }
}

/// A temporary data folder.
pub fn folder() -> tempfile::TempDir {
    tempfile::tempdir().expect("a temporary folder")
}

/// The name, length and modification time of every file under `dir`
/// (recursively), sorted: what a run that must not write cannot change.
///
/// SQLite's WAL index files are left out of the list: even a read-only
/// connection to a WAL database creates an empty `-wal` and a `-shm` beside
/// it and leaves them there. A `-wal` that is not empty fails the call, since
/// that would be a write.
pub fn fingerprint(dir: &Path) -> Vec<(String, u64, std::time::SystemTime)> {
    fn walk(dir: &Path, out: &mut Vec<(String, u64, std::time::SystemTime)>) {
        for entry in std::fs::read_dir(dir).expect("readable folder") {
            let entry = entry.expect("entry");
            let meta = entry.metadata().expect("metadata");
            if meta.is_dir() {
                walk(&entry.path(), out);
            } else if entry.file_name().to_string_lossy().ends_with("-shm") {
                continue;
            } else if entry.file_name().to_string_lossy().ends_with("-wal") {
                assert_eq!(meta.len(), 0, "{} has content", entry.path().display());
            } else {
                out.push((
                    entry.path().display().to_string(),
                    meta.len(),
                    meta.modified().expect("mtime"),
                ));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, &mut out);
    out.sort();
    out
}

/// The `undo_step` of an `add`/`task add` `--json` result.
#[track_caller]
pub fn undo_step_of(json: &serde_json::Value) -> i64 {
    json.get("undo_step")
        .or_else(|| json.pointer("/added/undo_step"))
        .and_then(serde_json::Value::as_i64)
        .unwrap_or_else(|| panic!("no undo_step in {json}"))
}

/// The full id of the todo with this text, from `task list --all --json`.
#[track_caller]
pub fn todo_id(dir: &Path, text: &str) -> String {
    let listed = diurna(dir, &["task", "list", "--all", "--json"])
        .ok()
        .json();
    listed["todos"]
        .as_array()
        .and_then(|todos| todos.iter().find(|t| t["text"] == text))
        .and_then(|t| t["id"].as_str())
        .unwrap_or_else(|| panic!("no todo {text:?} in {listed}"))
        .to_owned()
}

/// The full id of the item titled `title` on `date`, from `day --json`.
#[track_caller]
pub fn item_id(dir: &Path, date: &str, title: &str) -> String {
    let day = diurna(dir, &["day", date, "--json"]).ok().json();
    day["occurrences"]
        .as_array()
        .and_then(|found| found.iter().find(|o| o["title"] == title))
        .and_then(|o| o["item_id"].as_str())
        .unwrap_or_else(|| panic!("no item {title:?} on {date} in {day}"))
        .to_owned()
}

/// The first eight characters of `id` without its dashes: the short id the
/// listings print.
pub fn short(id: &str) -> String {
    id.replace('-', "").chars().take(8).collect()
}

/// The error object a `--json` run printed on stderr.
#[track_caller]
pub fn error_of(run: &Run) -> serde_json::Value {
    serde_json::from_str::<serde_json::Value>(&run.stderr)
        .unwrap_or_else(|e| panic!("stderr is not JSON ({e}): {run:#?}"))["error"]
        .clone()
}

/// Gives the todo `id` and the item `id` the ids `new`, through SQL: the
/// listings and the API make random ones, and a test of an ambiguous prefix
/// needs two that start alike.
pub fn rename_id(dir: &Path, table: &str, id: &str, new: &str) {
    let db = rusqlite::Connection::open(dir.join("diurna.sqlite")).expect("the database");
    let changed = db
        .execute(
            &format!("UPDATE {table} SET id = ?1 WHERE id = ?2"),
            [new, id],
        )
        .expect("renamed");
    assert_eq!(changed, 1, "{table} {id}");
}
