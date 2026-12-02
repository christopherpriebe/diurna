//! The per-plugin health state machine: the public [`Health`] value and the
//! crate-private [`HealthTracker`] the registry updates after every call.
//!
//! Health is derived, not stored: the tracker keeps one failure streak per
//! [`Hook`], and [`HealthTracker::health`] reports the worst of them.

use diurna_sdk::Hook;

/// After this many failures in a row a plugin is [`Health::Paused`].
pub const MAX_CONSECUTIVE_FAILURES: u32 = 3;

/// How a plugin is doing, as shown in the plugin list.
///
/// ```text
/// Healthy --failure--> Degraded --failure x3 in a row--> Paused
///    ^                    |                                 |
///    +-----success--------+            re_enable <----------+
/// ```
///
/// The registry keeps one failure streak per hook (`timing`, `plan`,
/// `check`, `summarize`, ...); only a success of that hook ends its streak. The
/// plugin's health is the worst of them: paused if any streak reached
/// [`MAX_CONSECUTIVE_FAILURES`], otherwise degraded if any streak is
/// running, with the error and counts of the longest streak (the first hook
/// of that length, in [`Hook::ALL`] order). A paused plugin is not called at
/// all, whatever the hook.
///
/// Times are milliseconds on the caller's clock (the host never reads one
/// itself); only differences and ordering are meaningful.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Health {
    /// The last call succeeded, or none has failed yet.
    #[default]
    Healthy,
    /// Recent calls failed. The plugin is still called on the next relevant
    /// change; until one succeeds its outputs are served stale.
    Degraded {
        /// The latest error.
        error: String,
        /// Failures in a row, 1 or 2.
        consecutive_failures: u32,
        /// When the first failure of this streak happened.
        since: u64,
    },
    /// Too many failures in a row: the plugin is not called any more until
    /// the user re-enables it.
    Paused {
        /// The latest error.
        error: String,
        /// Failures in a row, at least [`MAX_CONSECUTIVE_FAILURES`].
        consecutive_failures: u32,
        /// When the plugin was paused.
        since: u64,
    },
}

impl Health {
    /// True if calls to the plugin are skipped.
    pub fn is_paused(&self) -> bool {
        matches!(self, Health::Paused { .. })
    }

    /// The latest error, if the plugin is degraded or paused.
    pub fn error(&self) -> Option<&str> {
        match self {
            Health::Healthy => None,
            Health::Degraded { error, .. } | Health::Paused { error, .. } => Some(error),
        }
    }

    /// Failures in a row (0 when healthy).
    pub fn consecutive_failures(&self) -> u32 {
        match self {
            Health::Healthy => 0,
            Health::Degraded {
                consecutive_failures,
                ..
            }
            | Health::Paused {
                consecutive_failures,
                ..
            } => *consecutive_failures,
        }
    }
}

/// Consecutive failures of one hook; empty (zero failures) after a success.
#[derive(Debug, Clone, Default)]
struct Streak {
    /// Failures in a row; 0 means no streak.
    failures: u32,
    /// The error of the latest failure.
    error: String,
    /// When the first failure of the streak happened.
    since: u64,
    /// When the streak reached the limit; meaningful once it has.
    paused_at: u64,
}

/// Failure streaks of one plugin, one per [`Hook`], indexed by `hook as usize`.
/// The registry keeps one per plugin inside its state lock.
#[derive(Debug, Default)]
pub(crate) struct HealthTracker {
    streaks: [Streak; Hook::ALL.len()],
}

impl HealthTracker {
    /// The hook's call succeeded: its streak ends.
    pub(crate) fn record_success(&mut self, hook: Hook) {
        self.streaks[hook as usize] = Streak::default();
    }

    /// The hook's call failed at `now_ms`.
    pub(crate) fn record_failure(&mut self, hook: Hook, error: String, now_ms: u64) {
        let streak = &mut self.streaks[hook as usize];
        if streak.failures == 0 {
            streak.since = now_ms;
        }
        streak.failures = streak.failures.saturating_add(1);
        streak.error = error;
        if streak.failures == MAX_CONSECUTIVE_FAILURES {
            streak.paused_at = now_ms;
        }
    }

    /// Forgets every streak.
    pub(crate) fn reset(&mut self) {
        self.streaks = Default::default();
    }

    /// True if any hook reached the failure limit.
    pub(crate) fn is_paused(&self) -> bool {
        self.streaks
            .iter()
            .any(|s| s.failures >= MAX_CONSECUTIVE_FAILURES)
    }

    /// The streak with the most failures; the first one on a tie.
    fn worst(&self) -> Option<&Streak> {
        self.streaks
            .iter()
            .filter(|s| s.failures > 0)
            .fold(None, |best: Option<&Streak>, s| match best {
                Some(b) if b.failures >= s.failures => Some(b),
                _ => Some(s),
            })
    }

    /// The plugin's health: the worst of its hooks.
    pub(crate) fn health(&self) -> Health {
        match self.worst() {
            None => Health::Healthy,
            Some(s) if s.failures >= MAX_CONSECUTIVE_FAILURES => Health::Paused {
                error: s.error.clone(),
                consecutive_failures: s.failures,
                since: s.paused_at,
            },
            Some(s) => Health::Degraded {
                error: s.error.clone(),
                consecutive_failures: s.failures,
                since: s.since,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_health_is_the_worst_hook() {
        let mut t = HealthTracker::default();
        assert_eq!(t.health(), Health::Healthy);
        t.record_failure(Hook::Check, "c".into(), 5);
        t.record_failure(Hook::Plan, "p".into(), 6);
        // Tie: the first hook in order wins.
        assert_eq!(
            t.health(),
            Health::Degraded {
                error: "p".into(),
                consecutive_failures: 1,
                since: 6
            }
        );
        t.record_failure(Hook::Check, "c2".into(), 7);
        assert_eq!(t.health().error(), Some("c2"));
        t.record_success(Hook::Check);
        assert_eq!(t.health().error(), Some("p"));
        t.record_success(Hook::Plan);
        assert_eq!(t.health(), Health::Healthy);
    }

    #[test]
    fn runtime_health_pauses_at_the_limit_and_resets() {
        let mut t = HealthTracker::default();
        for now in 1..=3 {
            t.record_failure(Hook::Summarize, "s".into(), now);
        }
        t.record_success(Hook::Plan);
        assert!(t.is_paused());
        assert_eq!(
            t.health(),
            Health::Paused {
                error: "s".into(),
                consecutive_failures: 3,
                since: 3
            }
        );
        t.reset();
        assert_eq!(t.health(), Health::Healthy);
    }

    #[test]
    fn runtime_health_keeps_the_pause_time_while_failures_pile_up() {
        let mut t = HealthTracker::default();
        for now in 1..=3 {
            t.record_failure(Hook::Plan, "p".into(), now);
        }
        // Further failures count and carry the latest error, but the plugin
        // was paused at the third, and `since` says so.
        t.record_failure(Hook::Plan, "p4".into(), 4);
        assert_eq!(
            t.health(),
            Health::Paused {
                error: "p4".into(),
                consecutive_failures: 4,
                since: 3
            }
        );
        t.record_failure(Hook::Plan, "p5".into(), 5);
        assert_eq!(
            t.health(),
            Health::Paused {
                error: "p5".into(),
                consecutive_failures: 5,
                since: 3
            }
        );
    }
}
