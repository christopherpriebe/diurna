//! Noticing writes by another process (D106).
//!
//! The command line (D105) adds to the database while the app is closed, and
//! may do so while it runs. The app has exactly one connection, and SQLite
//! moves `PRAGMA data_version` only when a *different* connection commits, so
//! an app that remembers the value can tell, cheaply, that the data it shows
//! is stale: [`OutsideChanges`] keeps the value and [`OutsideChanges::poll`]
//! compares it. [`Watcher`] polls on a thread of its own once a second
//! ([`WATCH_INTERVAL`]), not on the plugin driver, which sleeps for up to
//! 30 s, is busy during a recompute and backs off after a failure (D79).
//!
//! On a change the host is told what an undo tells it (the plugins' remembered
//! `timing` results are forgotten, everything is marked dirty and the
//! quick-add preset names are read again), and the app pushes the
//! [`DATA_EVENT`] event so the UI reloads what it shows.

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

use diurna_store::Store;

use crate::clock::Clock;
use crate::dto::DataChangedDto;
use crate::error::ApiError;
use crate::plugin_host::{now_ms, PluginHost};
use crate::tools::refresh_preset_names;

/// The Tauri event pushed when another process changed the database. Its
/// payload is a [`DataChangedDto`]; it is separate from `plugins:update`,
/// which exists only after a successful recompute, while a change from
/// outside must reach the UI even when recomputes fail.
pub const DATA_EVENT: &str = "data:changed";

/// How often the [`Watcher`] looks for a commit by another process.
pub const WATCH_INTERVAL: Duration = Duration::from_secs(1);

/// What the app last saw of the database, to tell a commit by another
/// process.
#[derive(Debug)]
pub struct OutsideChanges {
    seen: i64,
}

impl OutsideChanges {
    /// Remembers the database's current `data_version` as the baseline.
    ///
    /// # Errors
    ///
    /// `internal` if SQLite cannot report the data version.
    pub fn start(store: &Store) -> Result<Self, ApiError> {
        Ok(OutsideChanges {
            seen: store.data_version()?,
        })
    }

    /// Looks for a commit by another process since the last call. If there
    /// is one, does what an undo does for the host (`forget_all_timing`,
    /// `mark_all`, [`refresh_preset_names`]), remembers the new version and
    /// returns the payload of the [`DATA_EVENT`]. Nothing new gives `None`.
    /// Call it with the store lock held.
    ///
    /// Nothing else needs invalidating: the slash table is keyed on the
    /// plugin epoch, the switched-off plugins are not undo-logged and the
    /// command line never writes them, and the proposals are replaced by the
    /// recompute that `mark_all` brings. A recompute that is backing off
    /// (D79) is not brought forward.
    ///
    /// # Errors
    ///
    /// `internal` if the version or the newest undo step cannot be read; the
    /// baseline is kept, so the next call tries again.
    pub fn poll(
        &mut self,
        store: &Store,
        host: &PluginHost,
        clock: &dyn Clock,
    ) -> Result<Option<DataChangedDto>, ApiError> {
        let version = store.data_version()?;
        if version == self.seen {
            return Ok(None);
        }
        host.forget_all_timing();
        host.mark_all(now_ms(clock));
        refresh_preset_names(store, host);
        let newest_step = store.next_undo()?.map(|step| step.id);
        self.seen = version;
        Ok(Some(DataChangedDto { newest_step }))
    }
}

/// The thread that polls for changes by another process. Dropping it stops
/// the thread and waits for it, as dropping a
/// [`Driver`](crate::plugin_host::Driver) does.
pub struct Watcher {
    /// Dropping the sender wakes the thread out of its wait and ends it.
    stop: Option<Sender<()>>,
    handle: Option<JoinHandle<()>>,
}

impl Watcher {
    /// Starts the thread: every `interval` it calls `poll` (which takes the
    /// store lock and calls [`OutsideChanges::poll`]) and hands a change to
    /// `report`. A failed poll is printed on stderr and the loop goes on; a
    /// panic in `poll` or `report` is caught for the same reason.
    ///
    /// # Errors
    ///
    /// `internal` if the thread cannot be started.
    pub fn spawn<P, R>(interval: Duration, mut poll: P, mut report: R) -> Result<Watcher, ApiError>
    where
        P: FnMut() -> Result<Option<DataChangedDto>, ApiError> + Send + 'static,
        R: FnMut(DataChangedDto) + Send + 'static,
    {
        let (stop, ticks) = mpsc::channel::<()>();
        let handle = std::thread::Builder::new()
            .name("diurna-watcher".to_owned())
            .spawn(move || {
                // A timeout is a tick; anything else is the sender dropped.
                while let Err(RecvTimeoutError::Timeout) = ticks.recv_timeout(interval) {
                    let outcome =
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match poll() {
                            Ok(Some(change)) => report(change),
                            Ok(None) => {}
                            Err(err) => eprintln!("diurna: cannot look for outside changes: {err}"),
                        }));
                    if outcome.is_err() {
                        eprintln!("diurna: looking for outside changes panicked");
                    }
                }
            })
            .map_err(|e| ApiError::internal(format!("cannot start the change watcher: {e}")))?;
        Ok(Watcher {
            stop: Some(stop),
            handle: Some(handle),
        })
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(handle) = self.handle.take() {
            // A panicked watcher has nothing left to clean up.
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    use diurna_builtin::overhead;
    use diurna_sdk::{FieldValue, Segment};

    use super::*;
    use crate::clock::FixedClock;
    use crate::{builtin_host, set_plugin_setting};

    const NOW: i64 = 1_791_706_830_000;

    /// A database file with two connections to it, a host over the first and
    /// a baseline taken, nothing dirty.
    struct Two {
        _dir: tempfile::TempDir,
        mine: Store,
        other: Store,
        host: PluginHost,
        clock: Arc<FixedClock>,
        changes: OutsideChanges,
    }

    fn two() -> Two {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("diurna.sqlite");
        let mine = Store::open(&path).unwrap();
        let other = Store::open(&path).unwrap();
        let clock = Arc::new(FixedClock::new(NOW, 0));
        let host = builtin_host(&mine, clock.clone(), None).unwrap();
        // Run what start-up marked dirty, so only what the test does shows.
        while host
            .run_pending(&mine, clock.as_ref(), true)
            .unwrap()
            .is_some()
        {}
        assert_eq!(host.next_due_ms(), None, "nothing dirty to begin with");
        let changes = OutsideChanges::start(&mine).unwrap();
        Two {
            _dir: dir,
            mine,
            other,
            host,
            clock,
            changes,
        }
    }

    impl Two {
        fn poll(&mut self) -> Option<DataChangedDto> {
            self.changes
                .poll(&self.mine, &self.host, self.clock.as_ref())
                .unwrap()
        }
    }

    #[test]
    fn the_first_poll_after_start_and_an_own_write_find_nothing() {
        let mut t = two();
        assert_eq!(t.poll(), None);
        t.mine.add_todo("Mine").unwrap();
        assert_eq!(t.poll(), None, "the app's own commit is not outside");
        assert_eq!(t.host.next_due_ms(), None, "and marks nothing dirty");
    }

    #[test]
    fn another_connections_write_is_reported_once_with_its_step() {
        let mut t = two();
        t.other.add_todo("From the command line").unwrap();
        let step = t.other.next_undo().unwrap().unwrap().id;

        assert_eq!(
            t.poll(),
            Some(DataChangedDto {
                newest_step: Some(step)
            })
        );
        assert_eq!(t.poll(), None, "reported once");

        t.other.add_todo("And another").unwrap();
        let next = t.other.next_undo().unwrap().unwrap().id;
        assert!(next > step);
        assert_eq!(t.poll().unwrap().newest_step, Some(next));
    }

    #[test]
    fn a_change_from_outside_marks_the_plugins_dirty() {
        let mut t = two();
        assert_eq!(t.host.next_due_ms(), None);
        t.other.add_todo("From the command line").unwrap();
        assert!(t.poll().is_some());
        assert!(
            t.host.next_due_ms().is_some(),
            "the scheduler has work: everything is dirty"
        );
    }

    #[test]
    fn a_change_from_outside_refreshes_the_preset_names() {
        let mut t = two();
        crate::refresh_preset_names(&t.mine, &t.host);
        assert_eq!(t.host.preset_names().as_deref(), Some(&[][..]));

        // The other connection saves a preset through its own host.
        let other_host = builtin_host(&t.other, t.clock.clone(), None).unwrap();
        let preset = overhead::Preset::new(
            "gym",
            vec![Segment::new("Pack bag", 10)],
            vec![Segment::new("Shower", 15)],
        );
        set_plugin_setting(
            &mut t.other,
            &other_host,
            t.clock.as_ref(),
            "core-overhead",
            "presets",
            FieldValue::Rows(overhead::presets_to_rows(&[preset])),
        )
        .unwrap();
        assert_eq!(
            t.host.preset_names().as_deref(),
            Some(&[][..]),
            "stale until the poll"
        );

        assert!(t.poll().is_some());
        assert_eq!(
            t.host.preset_names().as_deref(),
            Some(&["gym".to_owned()][..])
        );
    }

    #[test]
    fn the_watcher_reports_a_change_and_stops_promptly_on_drop() {
        let t = two();
        let Two {
            mine,
            mut other,
            host,
            clock,
            changes,
            _dir,
        } = t;
        let state = Arc::new(Mutex::new((mine, changes)));
        let (tx, rx) = mpsc::channel();
        let poller = Arc::clone(&state);
        let watcher = Watcher::spawn(
            Duration::from_millis(20),
            move || {
                let mut guard = poller.lock().unwrap();
                let (store, changes) = &mut *guard;
                changes.poll(store, &host, clock.as_ref())
            },
            move |change| {
                let _ = tx.send(change);
            },
        )
        .unwrap();

        assert!(
            rx.recv_timeout(Duration::from_millis(200)).is_err(),
            "no change, no report"
        );
        other.add_todo("From outside").unwrap();
        let step = other.next_undo().unwrap().unwrap().id;
        let change = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(change.newest_step, Some(step));

        let started = Instant::now();
        drop(watcher);
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn dropping_a_watcher_does_not_wait_for_its_interval() {
        let watcher = Watcher::spawn(Duration::from_secs(3600), || Ok(None), |_| {}).unwrap();
        let started = Instant::now();
        drop(watcher);
        assert!(started.elapsed() < Duration::from_secs(1));
    }
}
