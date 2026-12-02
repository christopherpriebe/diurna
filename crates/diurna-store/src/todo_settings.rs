//! The "Split todos longer than" threshold, kept as an app setting.
//!
//! The rules for storing it live here so every front end agrees:
//!
//! - The setting `todo_split_threshold` holds minutes as text, or `off`.
//! - Nothing stored means [`DEFAULT_SPLIT_THRESHOLD_MIN`] (90 minutes).
//! - A stored value that is neither `off` nor a whole number from
//!   [`MIN_SPLIT_THRESHOLD_MIN`] to [`MAX_SPLIT_THRESHOLD_MIN`] (15 to 480)
//!   counts as nothing stored, so a hand-edited or corrupt value falls back
//!   to the default instead of failing.
//! - Writing a number outside the range is refused with
//!   [`StoreError::InvalidSplitThreshold`] and changes nothing.
//!
//! A preference is not a calendar edit: neither method records an undo step.

use diurna_core::tasks::{
    DEFAULT_SPLIT_THRESHOLD_MIN, MAX_SPLIT_THRESHOLD_MIN, MIN_SPLIT_THRESHOLD_MIN,
};

use crate::{Store, StoreError};

/// The app setting that holds the threshold.
const KEY: &str = "todo_split_threshold";

/// The stored text of a threshold that is switched off.
const OFF: &str = "off";

/// Whether `minutes` is a threshold the user may choose.
fn in_range(minutes: u32) -> bool {
    (MIN_SPLIT_THRESHOLD_MIN..=MAX_SPLIT_THRESHOLD_MIN).contains(&minutes)
}

impl Store {
    /// The "Split todos longer than" threshold in minutes, or `None` when it
    /// is off. It is 90 minutes until one is chosen, and again if the stored
    /// value is not `off` or a number in range.
    ///
    /// # Errors
    ///
    /// [`StoreError::Sqlite`] on database failure.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_store::Store;
    ///
    /// let mut store = Store::open_in_memory()?;
    /// assert_eq!(store.todo_split_threshold()?, Some(90));
    /// store.set_todo_split_threshold(None)?;
    /// assert_eq!(store.todo_split_threshold()?, None);
    /// # Ok::<(), diurna_store::StoreError>(())
    /// ```
    pub fn todo_split_threshold(&self) -> Result<Option<u32>, StoreError> {
        Ok(match self.app_setting(KEY)?.as_deref() {
            None => Some(DEFAULT_SPLIT_THRESHOLD_MIN),
            Some(OFF) => None,
            Some(text) => Some(
                text.parse::<u32>()
                    .ok()
                    .filter(|&m| in_range(m))
                    .unwrap_or(DEFAULT_SPLIT_THRESHOLD_MIN),
            ),
        })
    }

    /// Saves the "Split todos longer than" threshold in minutes (15 to 480),
    /// or `None` for off. Not an undo step.
    ///
    /// # Errors
    ///
    /// [`StoreError::InvalidSplitThreshold`] if `minutes` is outside the
    /// range (nothing is changed); [`StoreError::Sqlite`] on database failure.
    pub fn set_todo_split_threshold(&mut self, minutes: Option<u32>) -> Result<(), StoreError> {
        let text = match minutes {
            None => OFF.to_owned(),
            Some(m) if in_range(m) => m.to_string(),
            Some(m) => return Err(StoreError::InvalidSplitThreshold(m)),
        };
        self.set_app_setting(KEY, &text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unset_is_the_default_and_off_is_its_own_value() {
        let mut s = Store::open_in_memory().unwrap();
        assert_eq!(s.todo_split_threshold().unwrap(), Some(90));
        s.set_todo_split_threshold(None).unwrap();
        assert_eq!(s.todo_split_threshold().unwrap(), None);
        assert_eq!(s.app_setting(KEY).unwrap().as_deref(), Some("off"));
        s.set_todo_split_threshold(Some(120)).unwrap();
        assert_eq!(s.todo_split_threshold().unwrap(), Some(120));
    }

    #[test]
    fn the_ends_of_the_range_are_accepted_and_outside_is_refused() {
        let mut s = Store::open_in_memory().unwrap();
        for ok in [15, 480] {
            s.set_todo_split_threshold(Some(ok)).unwrap();
            assert_eq!(s.todo_split_threshold().unwrap(), Some(ok));
        }
        s.set_todo_split_threshold(Some(60)).unwrap();
        for bad in [0, 14, 481, 10_000] {
            assert!(matches!(
                s.set_todo_split_threshold(Some(bad)),
                Err(StoreError::InvalidSplitThreshold(m)) if m == bad
            ));
        }
        // A refused write keeps what was there.
        assert_eq!(s.todo_split_threshold().unwrap(), Some(60));
    }

    #[test]
    fn an_unreadable_or_out_of_range_stored_value_is_the_default() {
        let mut s = Store::open_in_memory().unwrap();
        for stored in ["soon", "9999", "14", "-5", "", "OFF", "60.5"] {
            s.set_app_setting(KEY, stored).unwrap();
            assert_eq!(s.todo_split_threshold().unwrap(), Some(90), "{stored:?}");
        }
        s.set_app_setting(KEY, "45").unwrap();
        assert_eq!(s.todo_split_threshold().unwrap(), Some(45));
    }

    #[test]
    fn the_threshold_is_not_an_undo_step() {
        let mut s = Store::open_in_memory().unwrap();
        s.set_todo_split_threshold(Some(30)).unwrap();
        assert!(s.undo().unwrap().is_none());
    }
}
