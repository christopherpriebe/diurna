//! [`Driver`]: the thread that runs recomputes when they fall due.

use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use super::{PluginHost, Recomputed};
use crate::api::{ApiError, Clock};

/// What the driver tells the app after each recompute it ran: the result, or
/// the error (the batch was requeued and will be retried).
pub type Report = Result<Recomputed, ApiError>;

/// The thread that runs recomputes when the scheduler says they are due.
/// Dropping it stops the thread.
pub struct Driver {
    host: Arc<PluginHost>,
    handle: Option<JoinHandle<()>>,
}

impl Driver {
    /// Starts the thread. `run` is how one pending recompute is executed: it
    /// takes the store lock, then calls [`PluginHost::run_pending`] (see
    /// [`Db::recompute_pending`](crate::commands::Db::recompute_pending)).
    pub fn spawn<R, F>(
        host: Arc<PluginHost>,
        clock: Arc<dyn Clock>,
        run: F,
        mut report: R,
    ) -> Driver
    where
        R: FnMut(Report) + Send + 'static,
        F: Fn() -> Result<Option<Recomputed>, ApiError> + Send + 'static,
    {
        let shared = host.clone();
        let handle = std::thread::spawn(move || {
            while shared.wait_until_due(clock.as_ref()) {
                // A panic in a recompute must not end the loop for good.
                let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(&run))
                    .unwrap_or_else(|_| Err(ApiError::internal("the recompute panicked")));
                match outcome {
                    Ok(Some(done)) => report(Ok(done)),
                    Ok(None) => {}
                    Err(err) => {
                        report(Err(err));
                        // The batch is due again after its quiet period; do
                        // not spin if the clock or the store keeps failing.
                        std::thread::sleep(Duration::from_millis(250));
                    }
                }
            }
        });
        Driver {
            host,
            handle: Some(handle),
        }
    }
}

impl Drop for Driver {
    fn drop(&mut self) {
        self.host.stop();
        if let Some(handle) = self.handle.take() {
            // A panicked driver has nothing left to clean up.
            let _ = handle.join();
        }
    }
}
