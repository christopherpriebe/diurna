//! The host's logging service, as plugins see it: the WIT `host` interface
//! (`log: func(level, message)`).
//!
//! A plugin calls [`log`] or one of the macros ([`debug!`], [`info!`],
//! [`warn!`], [`error!`]):
//!
//! ```
//! use diurna_sdk::log;
//!
//! log::info!("planned {} runs", 3);
//! log::log(log::Level::Warn, "no run days configured");
//! ```
//!
//! Where the messages go is up to whoever runs the plugin. Natively that is a
//! sink installed on the current thread with [`with_sink`]; with no sink
//! installed, messages are dropped. The WASM guest glue (`export!`)
//! installs a sink that calls the host's `log` import.

use std::cell::RefCell;
use std::rc::Rc;

use serde::{Deserialize, Serialize};

/// How important a log message is. WIT: `host.level`. Ordered from least
/// ([`Level::Debug`]) to most ([`Level::Error`]) important.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    /// Detail for debugging the plugin.
    Debug,
    /// Normal progress.
    Info,
    /// Something unexpected that the plugin coped with.
    Warn,
    /// Something went wrong.
    Error,
}

type Sink = Rc<dyn Fn(Level, &str)>;

thread_local! {
    static SINK: RefCell<Option<Sink>> = const { RefCell::new(None) };
}

/// Sends a message to the sink installed on this thread, if any; without one
/// the message is dropped. The macros ([`info!`] and friends) format their
/// arguments and call this.
pub fn log(level: Level, message: &str) {
    // Clone the sink out first so a sink may itself log without a double borrow.
    let sink = SINK.with(|s| s.borrow().clone());
    if let Some(sink) = sink {
        sink(level, message);
    }
}

/// Runs `f` with `sink` receiving every message logged on this thread, then
/// restores the previous sink (also if `f` panics). Calls nest: the innermost
/// sink wins.
///
/// ```
/// use std::{cell::RefCell, rc::Rc};
/// use diurna_sdk::log::{self, Level};
///
/// let seen = Rc::new(RefCell::new(Vec::new()));
/// let sink = Rc::clone(&seen);
/// log::with_sink(move |level, msg| sink.borrow_mut().push((level, msg.to_owned())), || {
///     log::info!("hello {}", "host");
/// });
/// assert_eq!(*seen.borrow(), [(Level::Info, "hello host".to_owned())]);
/// ```
pub fn with_sink<R>(sink: impl Fn(Level, &str) + 'static, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<Sink>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let previous = self.0.take();
            SINK.with(|s| *s.borrow_mut() = previous);
        }
    }
    let previous = SINK.with(|s| s.borrow_mut().replace(Rc::new(sink)));
    let _restore = Restore(previous);
    f()
}

/// Logs a formatted message at [`Level::Debug`], with the syntax of
/// [`format!`].
///
/// ```
/// use diurna_sdk::log;
///
/// log::debug!("{} items in the window", 12);
/// ```
#[doc(hidden)]
#[macro_export]
macro_rules! __log_debug {
    ($($arg:tt)+) => { $crate::log::log($crate::log::Level::Debug, &::std::format!($($arg)+)) };
}

/// Logs a formatted message at [`Level::Info`], with the syntax of
/// [`format!`].
///
/// ```
/// use diurna_sdk::log;
///
/// log::info!("{} items in the window", 12);
/// ```
#[doc(hidden)]
#[macro_export]
macro_rules! __log_info {
    ($($arg:tt)+) => { $crate::log::log($crate::log::Level::Info, &::std::format!($($arg)+)) };
}

/// Logs a formatted message at [`Level::Warn`], with the syntax of
/// [`format!`].
///
/// ```
/// use diurna_sdk::log;
///
/// log::warn!("{} items in the window", 12);
/// ```
#[doc(hidden)]
#[macro_export]
macro_rules! __log_warn {
    ($($arg:tt)+) => { $crate::log::log($crate::log::Level::Warn, &::std::format!($($arg)+)) };
}

/// Logs a formatted message at [`Level::Error`], with the syntax of
/// [`format!`].
///
/// ```
/// use diurna_sdk::log;
///
/// log::error!("{} items in the window", 12);
/// ```
#[doc(hidden)]
#[macro_export]
macro_rules! __log_error {
    ($($arg:tt)+) => { $crate::log::log($crate::log::Level::Error, &::std::format!($($arg)+)) };
}

// The macros are `macro_export`ed under hidden names so they can be reached as
// `log::debug!` and friends without crowding the crate root.
#[doc(inline)]
pub use crate::{
    __log_debug as debug, __log_error as error, __log_info as info, __log_warn as warn,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sdk_log_without_a_sink_is_a_no_op() {
        log(Level::Error, "nobody listens");
        info!("still fine {}", 1);
    }

    #[test]
    fn sdk_log_sinks_nest_and_restore() {
        let outer = Rc::new(RefCell::new(Vec::new()));
        let inner = Rc::new(RefCell::new(Vec::new()));
        let (o, i) = (Rc::clone(&outer), Rc::clone(&inner));
        with_sink(
            move |l, m| o.borrow_mut().push((l, m.to_owned())),
            || {
                warn!("one");
                with_sink(
                    move |l, m| i.borrow_mut().push((l, m.to_owned())),
                    || error!("two"),
                );
                debug!("three");
            },
        );
        info!("after");
        assert_eq!(
            *outer.borrow(),
            [
                (Level::Warn, "one".to_owned()),
                (Level::Debug, "three".to_owned())
            ]
        );
        assert_eq!(*inner.borrow(), [(Level::Error, "two".to_owned())]);
    }

    #[test]
    fn sdk_log_sink_is_restored_after_a_panic() {
        let seen = Rc::new(RefCell::new(0));
        let s = Rc::clone(&seen);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            with_sink(move |_, _| *s.borrow_mut() += 1, || panic!("boom"));
        }));
        assert!(result.is_err());
        info!("dropped");
        assert_eq!(*seen.borrow(), 0);
    }
}
