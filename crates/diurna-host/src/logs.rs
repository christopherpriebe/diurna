//! Where a plugin's `log` calls go: the [`LogSink`] trait and the default
//! bounded in-memory [`LogBuffer`] behind the plugins screen.
//!
//! The buffer holds two kinds of lines: what a plugin logged through its `log`
//! import (and, for WASM plugins, its stdout and stderr), and the failed calls
//! the [`Registry`](crate::Registry) records when it has a buffer
//! ([`Registry::with_failure_log`](crate::Registry::with_failure_log)), which
//! carry the hook, the time and whether the failure paused the plugin.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};

pub use diurna_sdk::log::Level;

/// Longest log message, in bytes, passed to a [`LogSink`]. Longer messages
/// are cut at the last character boundary that fits.
pub const MAX_LOG_MESSAGE_BYTES: usize = 4096;

/// Cuts `message` to at most [`MAX_LOG_MESSAGE_BYTES`] without splitting a
/// character.
pub(crate) fn truncate_message(message: &str) -> &str {
    &message[..message.floor_char_boundary(MAX_LOG_MESSAGE_BYTES)]
}

/// Receives the messages plugins log, tagged with the plugin's id. Provided
/// by the host; called on whatever thread runs the plugin, with messages of
/// at most [`MAX_LOG_MESSAGE_BYTES`].
///
/// The sink runs inside the plugin call, so a sink that panics is blamed on
/// the plugin: the call fails with [`CallError::Panicked`](crate::CallError).
/// Sinks should not panic.
///
/// A sink can also be called from a store's drop (text a plugin wrote without
/// a newline is logged when its instance is dropped, including when a runtime
/// is unregistered or shut down), so a sink must not take a lock its caller
/// may hold while dropping a runtime.
pub trait LogSink: Send + Sync {
    /// Handles one message logged by plugin `plugin_id`.
    fn log(&self, plugin_id: &str, level: Level, message: &str);
}

impl<F> LogSink for F
where
    F: Fn(&str, Level, &str) + Send + Sync,
{
    fn log(&self, plugin_id: &str, level: Level, message: &str) {
        self(plugin_id, level, message);
    }
}

/// One logged line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogLine {
    /// Position in the order messages arrived at the buffer, across all
    /// plugins, starting at 0. Gaps in a plugin's lines mean older lines were
    /// dropped or other plugins logged in between.
    pub seq: u64,
    /// How important the message is.
    pub level: Level,
    /// The message.
    pub message: String,
    /// When the line was logged, in epoch milliseconds: for a plugin's own
    /// line, from the buffer's time source if it has one
    /// ([`LogBuffer::with_time_source`]); for a failed call, the time the
    /// caller gave the registry.
    pub at_ms: Option<u64>,
    /// The hook (`timing`, `plan`, `check`, `summarize`) of a failed call
    /// recorded by the host; `None` for a line the plugin logged itself.
    pub hook: Option<String>,
    /// True on the failure that paused the plugin (the third in a row), or
    /// any failure recorded while it was paused.
    pub paused: bool,
}

/// A failed hook call, as the registry hands it to a [`LogBuffer`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct FailedCall<'a> {
    /// The hook that failed.
    pub hook: &'a str,
    /// The error, as shown to the user.
    pub message: &'a str,
    /// When the call was made, epoch milliseconds.
    pub at_ms: u64,
    /// Whether the plugin is paused now.
    pub paused: bool,
}

/// Source of the timestamps of a plugin's own lines.
type TimeSource = Arc<dyn Fn() -> u64 + Send + Sync>;

/// How many lines per plugin a [`LogBuffer::default`] keeps.
pub const DEFAULT_LOG_LINES: usize = 200;

/// A [`LogSink`] that keeps the last N lines of every plugin in memory.
///
/// Cloning gives another handle to the same buffer, so one handle goes to the
/// runtimes and another to the plugins screen.
#[derive(Clone)]
pub struct LogBuffer {
    inner: Arc<Mutex<Inner>>,
    time: Option<TimeSource>,
}

impl std::fmt::Debug for LogBuffer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LogBuffer")
            .field("inner", &self.inner)
            .field("time", &self.time.as_ref().map(|_| "fn"))
            .finish()
    }
}

#[derive(Debug)]
struct Inner {
    capacity: usize,
    next_seq: u64,
    lines: HashMap<String, VecDeque<LogLine>>,
}

impl Default for LogBuffer {
    fn default() -> Self {
        LogBuffer::new(DEFAULT_LOG_LINES)
    }
}

impl LogBuffer {
    /// A buffer that keeps the last `lines_per_plugin` lines per plugin (at
    /// least one).
    pub fn new(lines_per_plugin: usize) -> Self {
        LogBuffer {
            inner: Arc::new(Mutex::new(Inner {
                capacity: lines_per_plugin.max(1),
                next_seq: 0,
                lines: HashMap::new(),
            })),
            time: None,
        }
    }

    /// Stamps the lines plugins log themselves with `time()` (epoch
    /// milliseconds). Without a time source those lines have no `at_ms`: the
    /// host crate reads no clock of its own.
    #[must_use]
    pub fn with_time_source(mut self, time: impl Fn() -> u64 + Send + Sync + 'static) -> Self {
        self.time = Some(Arc::new(time));
        self
    }

    /// The kept lines of plugin `plugin_id`, oldest first.
    pub fn lines(&self, plugin_id: &str) -> Vec<LogLine> {
        let inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        inner
            .lines
            .get(plugin_id)
            .map(|lines| lines.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Appends one line to the log of `plugin_id`, dropping the oldest if the
    /// buffer is full.
    fn push(&self, plugin_id: &str, line: impl FnOnce(u64) -> LogLine) {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        let seq = inner.next_seq;
        inner.next_seq += 1;
        let capacity = inner.capacity;
        let lines = inner.lines.entry(plugin_id.to_owned()).or_default();
        if lines.len() >= capacity {
            lines.pop_front();
        }
        lines.push_back(line(seq));
    }

    /// Records a failed hook call of plugin `plugin_id`: a `Warn` line, or an
    /// `Error` line once the plugin is paused.
    pub(crate) fn record_failure(&self, plugin_id: &str, call: FailedCall<'_>) {
        self.push(plugin_id, |seq| LogLine {
            seq,
            level: if call.paused {
                Level::Error
            } else {
                Level::Warn
            },
            message: truncate_message(call.message).to_owned(),
            at_ms: Some(call.at_ms),
            hook: Some(call.hook.to_owned()),
            paused: call.paused,
        });
    }

    /// Forgets the lines of plugin `plugin_id`.
    pub fn clear(&self, plugin_id: &str) {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        inner.lines.remove(plugin_id);
    }
}

impl LogSink for LogBuffer {
    fn log(&self, plugin_id: &str, level: Level, message: &str) {
        let at_ms = self.time.as_ref().map(|time| time());
        self.push(plugin_id, |seq| LogLine {
            seq,
            level,
            message: message.to_owned(),
            at_ms,
            hook: None,
            paused: false,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_log_buffer_keeps_the_last_lines_per_plugin() {
        let buffer = LogBuffer::new(2);
        buffer.log("a", Level::Info, "one");
        buffer.log("b", Level::Warn, "other");
        buffer.log("a", Level::Info, "two");
        buffer.log("a", Level::Error, "three");
        let lines = buffer.lines("a");
        let messages: Vec<_> = lines.iter().map(|l| l.message.as_str()).collect();
        assert_eq!(messages, ["two", "three"]);
        assert_eq!(buffer.lines("b").len(), 1);
        buffer.clear("a");
        assert!(buffer.lines("a").is_empty());
    }

    #[test]
    fn runtime_log_buffer_stamps_plugin_lines_only_with_a_time_source() {
        let plain = LogBuffer::new(4);
        plain.log("a", Level::Info, "one");
        assert_eq!(plain.lines("a")[0].at_ms, None);

        let stamped = LogBuffer::new(4).with_time_source(|| 42);
        stamped.log("a", Level::Info, "one");
        let line = &stamped.lines("a")[0];
        assert_eq!(
            (line.at_ms, line.hook.as_deref(), line.paused),
            (Some(42), None, false)
        );
    }

    #[test]
    fn runtime_log_buffer_records_failed_calls_with_hook_time_and_pause() {
        let buffer = LogBuffer::new(2);
        let call = |paused| FailedCall {
            hook: "plan",
            message: "boom",
            at_ms: 7,
            paused,
        };
        buffer.record_failure("a", call(false));
        buffer.record_failure("a", call(true));
        let lines = buffer.lines("a");
        assert_eq!(lines[0].level, Level::Warn);
        assert_eq!(lines[1].level, Level::Error);
        assert_eq!(
            (lines[1].at_ms, lines[1].hook.as_deref(), lines[1].paused),
            (Some(7), Some("plan"), true)
        );
    }

    #[test]
    fn runtime_log_buffer_numbers_lines_across_plugins_from_zero() {
        let buffer = LogBuffer::new(4);
        buffer.log("a", Level::Info, "one");
        buffer.log("b", Level::Info, "two");
        buffer.record_failure(
            "a",
            FailedCall {
                hook: "plan",
                message: "three",
                at_ms: 1,
                paused: false,
            },
        );
        let seqs = |id| -> Vec<u64> { buffer.lines(id).iter().map(|l| l.seq).collect() };
        // One counter for the whole buffer: a's lines skip b's.
        assert_eq!(seqs("a"), [0, 2]);
        assert_eq!(seqs("b"), [1]);
    }

    #[test]
    fn runtime_log_buffer_cuts_a_long_failure_message_at_the_cap() {
        let buffer = LogBuffer::new(4);
        let record = |message: &str| {
            buffer.record_failure(
                "a",
                FailedCall {
                    hook: "plan",
                    message,
                    at_ms: 1,
                    paused: false,
                },
            );
        };
        record(&"x".repeat(5000));
        // Two-byte characters after one byte: the cap falls inside one, so
        // the cut backs up to the boundary before it.
        record(&format!("a{}", "é".repeat(3000)));
        let lines = buffer.lines("a");
        assert_eq!(lines[0].message.len(), MAX_LOG_MESSAGE_BYTES);
        assert!(lines[0].message.bytes().all(|b| b == b'x'));
        // 'a' and 2047 whole characters: 4095 bytes, no replacement character.
        let cut = &lines[1].message;
        assert_eq!(cut.len(), MAX_LOG_MESSAGE_BYTES - 1);
        assert_eq!(cut.chars().count(), 1 + (MAX_LOG_MESSAGE_BYTES - 2) / 2);
        assert!(cut.starts_with('a') && cut[1..].chars().all(|c| c == 'é'));
    }
}
