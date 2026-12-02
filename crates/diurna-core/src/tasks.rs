//! Task vocabulary shared by the store and the pure task logic: the
//! [`Priority`] of a todo, the bounds of its estimate and the "too long"
//! rule ([`too_long`]), the [`TaskFields`] of a todo and the [`parse_task_line`]
//! that reads them from a typed line, and the [`fill`] that proposes where
//! todos go.

mod fill;
mod line;

pub use fill::{
    fill, Assignment, Fill, NotPlaced, Skip, Target, Unit, Unplaced, FILL_HORIZON_DAYS,
};
pub use line::{parse_due, parse_task_line, TaskLine};

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::Date;

/// Key of the plan field of [`BLOCK_TYPE_ID`](crate::builtin::BLOCK_TYPE_ID) (under
/// [`CORE_PLUGIN_ID`](crate::builtin::CORE_PLUGIN_ID)) that
/// opens a block occurrence for todos: a flag, set for a whole series or for
/// one day, where a missing value is off.
pub const BLOCK_OPEN_FIELD: &str = "open";

/// The editable fields of a todo, written together by the store's `add_task`
/// and `update_task`, and read from a typed line by [`parse_task_line`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskFields {
    /// The text; trimmed, and not empty once trimmed.
    pub text: String,
    /// When it is due, if at all.
    pub due: Option<Date>,
    /// Its own priority; `None` inherits (normal at the root).
    pub priority: Option<Priority>,
    /// The estimate in minutes, from [`MIN_ESTIMATE_MIN`] to
    /// [`MAX_ESTIMATE_MIN`].
    pub estimate_min: Option<u32>,
}

impl TaskFields {
    /// Fields with just a text: no due date, priority or estimate.
    pub fn new(text: impl Into<String>) -> Self {
        TaskFields {
            text: text.into(),
            due: None,
            priority: None,
            estimate_min: None,
        }
    }
}

/// The shortest estimate a todo may have, in minutes.
pub const MIN_ESTIMATE_MIN: u32 = 1;

/// The longest estimate a todo may have, in minutes (a day).
pub const MAX_ESTIMATE_MIN: u32 = 1440;

/// The default "Split todos longer than" threshold, in minutes: one focus
/// session, and the length of a default `core/block`.
pub const DEFAULT_SPLIT_THRESHOLD_MIN: u32 = 90;

/// The smallest "Split todos longer than" threshold a user may choose, in
/// minutes.
pub const MIN_SPLIT_THRESHOLD_MIN: u32 = 15;

/// The largest "Split todos longer than" threshold a user may choose, in
/// minutes (8 hours). The setting can also be off, which is `None` in
/// [`too_long`].
pub const MAX_SPLIT_THRESHOLD_MIN: u32 = 480;

/// Whether a todo of `estimate_min` minutes is too long to be one piece of
/// work, so that it should be split into subtasks.
///
/// It is when the estimate is greater than `threshold_min` (a todo exactly
/// at the threshold is fine). A threshold of `None` is the setting being off:
/// nothing is ever too long. A todo without an estimate has nothing to
/// judge, so callers ask only when there is one. The rule says nothing about
/// parents; callers apply it to open leaves only.
///
/// # Examples
///
/// ```
/// use diurna_core::tasks::{too_long, DEFAULT_SPLIT_THRESHOLD_MIN};
///
/// assert!(too_long(120, Some(DEFAULT_SPLIT_THRESHOLD_MIN)));
/// assert!(!too_long(90, Some(DEFAULT_SPLIT_THRESHOLD_MIN)));
/// assert!(!too_long(600, None));
/// ```
pub fn too_long(estimate_min: u32, threshold_min: Option<u32>) -> bool {
    threshold_min.is_some_and(|t| estimate_min > t)
}

/// How much a todo matters. A todo without a priority of its own inherits its
/// parent's, and a root without one counts as [`Priority::Normal`]. Orders
/// from [`Priority::Low`] to [`Priority::High`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    /// Can wait.
    Low,
    /// The default.
    Normal,
    /// Do first.
    High,
}

/// The text is not `low`, `normal` or `high`.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("unknown priority {0:?} (expected low, normal or high)")]
pub struct ParsePriorityError(pub String);

impl fmt::Display for Priority {
    /// Writes `low`, `normal` or `high`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Priority::Low => "low",
            Priority::Normal => "normal",
            Priority::High => "high",
        })
    }
}

impl FromStr for Priority {
    type Err = ParsePriorityError;

    /// Reads `low`, `normal` or `high`, exactly.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "low" => Ok(Priority::Low),
            "normal" => Ok(Priority::Normal),
            "high" => Ok(Priority::High),
            other => Err(ParsePriorityError(other.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn priority_text_round_trips() {
        for p in [Priority::Low, Priority::Normal, Priority::High] {
            assert_eq!(p.to_string().parse::<Priority>(), Ok(p));
        }
        assert!("High".parse::<Priority>().is_err());
        assert!(Priority::Low < Priority::Normal && Priority::Normal < Priority::High);
    }

    #[test]
    fn tasks_too_long_threshold() {
        assert_eq!(DEFAULT_SPLIT_THRESHOLD_MIN, 90);
        assert_eq!(
            (MIN_SPLIT_THRESHOLD_MIN, MAX_SPLIT_THRESHOLD_MIN),
            (15, 480)
        );
        // Greater than, not at.
        assert!(too_long(91, Some(90)));
        assert!(!too_long(90, Some(90)));
        assert!(!too_long(1, Some(90)));
        // The ends of the range.
        assert!(too_long(16, Some(MIN_SPLIT_THRESHOLD_MIN)));
        assert!(!too_long(480, Some(MAX_SPLIT_THRESHOLD_MIN)));
        assert!(too_long(481, Some(MAX_SPLIT_THRESHOLD_MIN)));
        // Off never matches.
        assert!(!too_long(1440, None));
    }
}
