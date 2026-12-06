//! The app's own log file: `logs/diurna.log` in the data folder (D86).
//!
//! It records what would otherwise go only to stderr, which a bundled app
//! does not show: a failed start, a plugin recompute that fails and is
//! retried, a daily backup that failed. One line per entry:
//!
//! ```text
//! 2026-12-02 15:18:04 WARN plugin recompute failed (3 in a row, next try in 2 s): ...
//! ```
//!
//! The time is local, the level is `INFO`, `WARN` or `ERROR`, and the message
//! is flattened to one line. Before a write, a file over [`MAX_LOG_BYTES`] is
//! renamed to `diurna.log.1` (replacing an older one) and a new file is
//! started, so the log never takes much more than twice that.
//!
//! Logging never fails its caller: a line that cannot be written goes to
//! stderr instead. [`AppLog`] is a path and a size limit, cheap to clone and
//! to make, and writes are serialised by one lock for the whole process, so
//! two copies (or two threads) never interleave a line or race a rotation.
//! Two processes on one data folder are not possible (D84) except for a
//! failed start, which only appends one line.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::plugin_host::{now_ms, PluginHost, Report};
use crate::Clock;

/// The folder of the log files, inside the data folder.
pub const LOG_DIR: &str = "logs";

/// The log file's name; the rotated one adds `.1`.
pub const LOG_FILE: &str = "diurna.log";

/// The size past which the next write starts a new file (1 MiB).
pub const MAX_LOG_BYTES: u64 = 1 << 20;

/// Serialises every write and rotation in the process; see the module docs.
static WRITE: Mutex<()> = Mutex::new(());

/// How bad an entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    /// Something worth knowing happened, such as a recovery.
    Info,
    /// Something failed and the app carries on, such as a recompute it retries.
    Warn,
    /// Something failed and the app did not carry on or lost work.
    Error,
}

impl LogLevel {
    /// The word written in the file.
    fn word(self) -> &'static str {
        match self {
            LogLevel::Info => "INFO",
            LogLevel::Warn => "WARN",
            LogLevel::Error => "ERROR",
        }
    }
}

/// Appends lines to `<data folder>/logs/diurna.log`. See the module docs.
#[derive(Debug, Clone)]
pub struct AppLog {
    /// The log file.
    path: PathBuf,
    /// The size past which a write rotates the file first.
    limit: u64,
}

impl AppLog {
    /// A log in `data_dir`, rotating at [`MAX_LOG_BYTES`]. Nothing is
    /// created until the first line is written.
    pub fn new(data_dir: &Path) -> Self {
        Self::with_limit(data_dir, MAX_LOG_BYTES)
    }

    /// Like [`AppLog::new`] with another size limit, for tests.
    pub fn with_limit(data_dir: &Path, limit: u64) -> Self {
        AppLog {
            path: data_dir.join(LOG_DIR).join(LOG_FILE),
            limit,
        }
    }

    /// The log file's path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Writes an `INFO` line.
    pub fn info(&self, message: &str) {
        self.log(LogLevel::Info, message);
    }

    /// Writes a `WARN` line.
    pub fn warn(&self, message: &str) {
        self.log(LogLevel::Warn, message);
    }

    /// Writes an `ERROR` line.
    pub fn error(&self, message: &str) {
        self.log(LogLevel::Error, message);
    }

    /// Writes the error that stopped the app from starting, with its whole
    /// chain, as an `ERROR`. `err` is formatted with `{:#}`, so an
    /// `anyhow::Error` prints every cause joined by `: ` (what the app's
    /// `setup_error` prints); a plain message such as a `&str` is written
    /// as it is.
    pub fn start_failed(&self, err: &(impl std::fmt::Display + ?Sized)) {
        self.error(&format!("the app could not start: {err:#}"));
    }

    /// Appends one line, rotating first if the file is over the limit. A
    /// failure is reported on stderr and otherwise ignored.
    pub fn log(&self, level: LogLevel, message: &str) {
        let line = format!(
            "{} {} {}\n",
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
            level.word(),
            one_line(message)
        );
        let _guard = WRITE.lock().unwrap_or_else(PoisonError::into_inner);
        if let Err(err) = self.append(&line) {
            eprintln!(
                "diurna: cannot write to {}: {err}; the entry was: {}",
                self.path.display(),
                line.trim_end()
            );
        }
    }

    /// Rotates if needed, then appends `line`.
    fn append(&self, line: &str) -> std::io::Result<()> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        self.rotate_if_full();
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        file.write_all(line.as_bytes())
    }

    /// Moves a file over the limit to `diurna.log.1`, replacing an older one.
    /// If that fails the file keeps growing: a log that cannot rotate is
    /// better than one that stops.
    fn rotate_if_full(&self) {
        let full = fs::metadata(&self.path).is_ok_and(|m| m.len() > self.limit);
        if full {
            let mut name = self.path.as_os_str().to_os_string();
            name.push(".1");
            if let Err(err) = fs::rename(&self.path, PathBuf::from(name)) {
                eprintln!("diurna: cannot rotate {}: {err}", self.path.display());
            }
        }
    }
}

/// `message` with every line break replaced by a space, so that an entry is
/// one line.
fn one_line(message: &str) -> String {
    message
        .split(['\n', '\r'])
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Writes what the driver reports about recomputes to an [`AppLog`]: each
/// failure as a `WARN`, and the first success after failures as one `INFO`.
///
/// It remembers how many failures it has seen, because the scheduler's count
/// is already zero when the success is reported.
#[derive(Debug)]
pub struct RecomputeLog {
    /// Where the lines go.
    log: AppLog,
    /// Failures reported since the last success.
    failures: u32,
}

impl RecomputeLog {
    /// A recompute log that writes to `log`.
    pub fn new(log: AppLog) -> Self {
        RecomputeLog { log, failures: 0 }
    }

    /// Records one report from the driver. `host` and `clock` give the
    /// scheduler's failure count and when it will try next.
    pub fn record(&mut self, host: &PluginHost, clock: &dyn Clock, report: &Report) {
        match report {
            Err(err) => {
                // The scheduler counts the failures it requeued. One that
                // failed before that (the clock) is not in its count, so
                // never report fewer than this log has seen.
                let count = host.consecutive_failures().max(self.failures + 1);
                self.failures = count;
                let next = host
                    .next_due_ms()
                    .map(|due| due.saturating_sub(now_ms(clock)))
                    .map(|wait| format!(", next try in {}", wait_text(wait)))
                    .unwrap_or_default();
                self.log.warn(&format!(
                    "plugin recompute failed ({count} in a row{next}): {}",
                    err.message
                ));
            }
            Ok(_) if self.failures > 0 => {
                self.log.info(&format!(
                    "plugin recompute works again after {} failures",
                    self.failures
                ));
                self.failures = 0;
            }
            Ok(_) => {}
        }
    }
}

/// How long to wait, as `500 ms`, `2 s` or `1.5 s`.
fn wait_text(ms: u64) -> String {
    if ms < 1000 {
        format!("{ms} ms")
    } else if ms.is_multiple_of(1000) {
        format!("{} s", ms / 1000)
    } else {
        format!("{:.1} s", ms as f64 / 1000.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(path: &Path) -> String {
        fs::read_to_string(path).unwrap()
    }

    #[test]
    fn a_line_has_a_local_time_a_level_and_the_message() {
        let dir = tempfile::tempdir().unwrap();
        let log = AppLog::new(dir.path());
        log.info("first");
        log.warn("second");
        log.error("third");
        let text = read(&dir.path().join("logs").join("diurna.log"));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3, "{text}");
        for (line, (level, message)) in
            lines
                .iter()
                .zip([("INFO", "first"), ("WARN", "second"), ("ERROR", "third")])
        {
            let (time, rest) = line.split_at(19);
            assert!(
                chrono::NaiveDateTime::parse_from_str(time, "%Y-%m-%d %H:%M:%S").is_ok(),
                "{line}"
            );
            assert_eq!(rest, format!(" {level} {message}"));
        }
    }

    #[test]
    fn line_breaks_in_a_message_become_spaces() {
        let dir = tempfile::tempdir().unwrap();
        let log = AppLog::new(dir.path());
        log.error("one\ntwo\r\nthree\rfour\n");
        let text = read(log.path());
        assert_eq!(text.lines().count(), 1, "{text:?}");
        assert!(text.ends_with(" ERROR one two three four\n"), "{text:?}");
    }

    #[test]
    fn an_existing_log_is_appended_to() {
        let dir = tempfile::tempdir().unwrap();
        AppLog::new(dir.path()).info("before");
        AppLog::new(dir.path()).info("after");
        assert_eq!(read(AppLog::new(dir.path()).path()).lines().count(), 2);
    }

    #[test]
    fn a_full_file_is_rotated_once_and_the_new_file_starts_small() {
        let dir = tempfile::tempdir().unwrap();
        let log = AppLog::with_limit(dir.path(), 200);
        for n in 0..30 {
            log.info(&format!("entry number {n:02}"));
        }
        let folder = dir.path().join("logs");
        let mut names: Vec<String> = fs::read_dir(&folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names, ["diurna.log", "diurna.log.1"]);
        let current = fs::metadata(log.path()).unwrap().len();
        let old = fs::metadata(folder.join("diurna.log.1")).unwrap().len();
        // A file is rotated by the first write after it passed the limit, so
        // neither is more than one entry over it, and the newest entry is in
        // the new file.
        assert!(current <= 200 + 60 && old <= 200 + 60, "{current} {old}");
        assert!(old > 200, "{old}: rotated only when over the limit");
        assert!(read(log.path()).contains("entry number 29"));
        assert!(!read(&folder.join("diurna.log.1")).contains("entry number 29"));
    }

    #[test]
    fn rotation_replaces_an_older_rotated_file() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("logs");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("diurna.log.1"), "ancient\n").unwrap();
        fs::write(folder.join("diurna.log"), "x".repeat(300)).unwrap();
        AppLog::with_limit(dir.path(), 200).info("fresh");
        let rotated = read(&folder.join("diurna.log.1"));
        assert!(rotated.starts_with("xxx") && !rotated.contains("ancient"));
        assert!(read(&folder.join("diurna.log")).ends_with(" INFO fresh\n"));
    }

    #[test]
    fn a_file_at_the_limit_is_not_rotated() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("logs");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("diurna.log"), "x".repeat(200)).unwrap();
        AppLog::with_limit(dir.path(), 200).info("more");
        assert!(!folder.join("diurna.log.1").exists());
    }

    #[test]
    fn a_log_that_cannot_be_written_does_not_panic() {
        let dir = tempfile::tempdir().unwrap();
        // A file where the data folder should be: `logs/` cannot be made.
        let blocked = dir.path().join("not-a-folder");
        fs::write(&blocked, b"in the way").unwrap();
        let log = AppLog::new(&blocked);
        log.error("goes to stderr");
        // A directory where the file should be: it cannot be opened.
        let dir2 = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir2.path().join("logs").join("diurna.log")).unwrap();
        AppLog::new(dir2.path()).warn("goes to stderr too");
        AppLog::new(dir2.path()).start_failed("boom");
    }

    #[test]
    fn a_failed_start_is_written_with_its_whole_chain() {
        let dir = tempfile::tempdir().unwrap();
        AppLog::new(dir.path()).start_failed("cannot open the database: delete it to start fresh");
        let text = read(&dir.path().join("logs").join("diurna.log"));
        assert!(
            text.trim_end().ends_with(
                " ERROR the app could not start: cannot open the database: delete it to start fresh"
            ),
            "{text}"
        );
    }

    #[test]
    fn waits_read_naturally() {
        assert_eq!(wait_text(500), "500 ms");
        assert_eq!(wait_text(2000), "2 s");
        assert_eq!(wait_text(1500), "1.5 s");
        assert_eq!(wait_text(60_000), "60 s");
    }
}
