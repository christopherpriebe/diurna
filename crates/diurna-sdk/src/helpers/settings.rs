//! Reading a plugin's settings out of its [`Context`].
//!
//! A setting that is missing, of another kind than declared or outside its
//! declared range reads as `None`, so a plugin treats it as unset and uses its
//! default instead of failing: the host checks writes, but a stored value can
//! predate a changed declaration.

use crate::types::FieldValue;
use crate::Context;

impl Context {
    /// The value of the plugin's setting `key`: the stored value, else the
    /// declared default, else `None`.
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let today = Date::new(2026, 10, 21).unwrap();
    /// let settings = vec![Field::new("sessions", FieldValue::Number(3.0))];
    /// let ctx = Context::new(today, 0, today, vec![], settings);
    /// assert_eq!(ctx.setting("sessions"), Some(&FieldValue::Number(3.0)));
    /// assert_eq!(ctx.setting("minutes"), None);
    /// ```
    pub fn setting(&self, key: &str) -> Option<&FieldValue> {
        self.settings
            .iter()
            .find(|f| f.key == key)
            .map(|f| &f.value)
    }

    /// The number setting `key`, if it is a finite number within `min..=max`
    /// (both included). Anything else, a number out of range included, is
    /// unset.
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let today = Date::new(2026, 10, 21).unwrap();
    /// let settings = vec![
    ///     Field::new("sessions", FieldValue::Number(3.0)),
    ///     Field::new("minutes", FieldValue::Number(500.0)),
    /// ];
    /// let ctx = Context::new(today, 0, today, vec![], settings);
    /// assert_eq!(ctx.setting_number("sessions", 1.0, 7.0), Some(3.0));
    /// assert_eq!(ctx.setting_number("minutes", 15.0, 180.0), None);
    /// ```
    pub fn setting_number(&self, key: &str, min: f64, max: f64) -> Option<f64> {
        match self.setting(key) {
            Some(FieldValue::Number(n)) if n.is_finite() && (min..=max).contains(n) => Some(*n),
            _ => None,
        }
    }

    /// The number setting `key` as a whole number: [`setting_number`]
    /// within `min..=max`, rounded to the nearest integer.
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let today = Date::new(2026, 10, 21).unwrap();
    /// let settings = vec![Field::new("sessions", FieldValue::Number(2.6))];
    /// let ctx = Context::new(today, 0, today, vec![], settings);
    /// assert_eq!(ctx.setting_whole("sessions", 1.0, 7.0), Some(3));
    /// assert_eq!(ctx.setting_whole("sessions", 5.0, 7.0), None);
    /// ```
    ///
    /// [`setting_number`]: Context::setting_number
    pub fn setting_whole(&self, key: &str, min: f64, max: f64) -> Option<i32> {
        self.setting_number(key, min, max).map(|n| n.round() as i32)
    }

    /// The days of the week named by the choices setting `key`, whose
    /// `options` are the seven weekday names, Monday first.
    ///
    /// `None` when the setting is not a choices value or names no weekday;
    /// the plugin then applies its own default.
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// const OPTIONS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
    /// let today = Date::new(2026, 10, 21).unwrap();
    /// let ctx = |settings| Context::new(today, 0, today, vec![], settings);
    ///
    /// let chosen = ctx(vec![Field::new(
    ///     "run_days",
    ///     FieldValue::Choices(vec!["tue".into(), "sun".into()]),
    /// )]);
    /// assert_eq!(
    ///     chosen.weekdays_setting("run_days", &OPTIONS),
    ///     Some([false, true, false, false, false, false, true])
    /// );
    /// assert_eq!(ctx(vec![]).weekdays_setting("run_days", &OPTIONS), None);
    /// ```
    pub fn weekdays_setting(&self, key: &str, options: &[&str; 7]) -> Option<[bool; 7]> {
        let Some(FieldValue::Choices(names)) = self.setting(key) else {
            return None;
        };
        let days = options.map(|option| names.iter().any(|name| name == option));
        days.contains(&true).then_some(days)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::helpers::test_support::ctx;
    use crate::types::Field;

    const OPTIONS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

    fn with_settings(settings: Vec<Field>) -> Context {
        Context {
            settings,
            ..ctx(vec![])
        }
    }

    fn choices(names: &[&str]) -> Field {
        Field::new(
            "days",
            FieldValue::Choices(names.iter().map(|n| (*n).to_owned()).collect()),
        )
    }

    #[test]
    fn helpers_setting_finds_by_key() {
        let c = with_settings(vec![Field::new("a", FieldValue::Flag(true))]);
        assert_eq!(c.setting("a"), Some(&FieldValue::Flag(true)));
        assert_eq!(c.setting("b"), None);
    }

    #[test]
    fn helpers_setting_number_needs_a_finite_number_in_range() {
        let number = |value| with_settings(vec![Field::new("n", value)]);
        let read = |c: Context| c.setting_number("n", 1.0, 7.0);
        assert_eq!(read(number(FieldValue::Number(1.0))), Some(1.0));
        assert_eq!(read(number(FieldValue::Number(7.0))), Some(7.0));
        assert_eq!(read(number(FieldValue::Number(2.5))), Some(2.5));
        assert_eq!(read(number(FieldValue::Number(0.9))), None);
        assert_eq!(read(number(FieldValue::Number(7.1))), None);
        assert_eq!(read(number(FieldValue::Number(f64::NAN))), None);
        assert_eq!(read(number(FieldValue::Number(f64::INFINITY))), None);
        assert_eq!(read(number(FieldValue::Text("3".into()))), None);
        assert_eq!(read(with_settings(vec![])), None);
    }

    #[test]
    fn helpers_weekdays_setting_reads_the_choices() {
        let c = with_settings(vec![choices(&["Sun", "Tue", "Nope"])]);
        assert_eq!(
            c.weekdays_setting("days", &OPTIONS),
            Some([false, true, false, false, false, false, true])
        );
    }

    #[test]
    fn helpers_weekdays_setting_is_none_when_nothing_names_a_day() {
        // An empty choice, one naming no weekday and a text are unset.
        for unset in [
            choices(&[]),
            choices(&["Nope"]),
            Field::new("days", FieldValue::Text("Mon".into())),
        ] {
            assert_eq!(
                with_settings(vec![unset]).weekdays_setting("days", &OPTIONS),
                None
            );
        }
    }

    #[test]
    fn helpers_setting_whole_rounds_within_the_range() {
        let c = with_settings(vec![Field::new("n", FieldValue::Number(2.5))]);
        assert_eq!(c.setting_whole("n", 1.0, 7.0), Some(3));
        assert_eq!(c.setting_whole("n", 3.0, 7.0), None);
        assert_eq!(c.setting_whole("missing", 1.0, 7.0), None);
    }

    #[test]
    fn helpers_setting_whole_rounds_to_the_nearest_not_up() {
        let whole = |n: f64| with_settings(vec![Field::new("n", FieldValue::Number(n))]);
        assert_eq!(whole(2.4).setting_whole("n", 1.0, 7.0), Some(2));
        assert_eq!(whole(2.6).setting_whole("n", 1.0, 7.0), Some(3));
        assert_eq!(whole(2.0).setting_whole("n", 1.0, 7.0), Some(2));
    }

    #[test]
    fn helpers_setting_number_refuses_a_non_finite_number_in_an_unbounded_range() {
        for n in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN] {
            let c = with_settings(vec![Field::new("n", FieldValue::Number(n))]);
            assert_eq!(
                c.setting_number("n", f64::NEG_INFINITY, f64::INFINITY),
                None
            );
        }
        let c = with_settings(vec![Field::new("n", FieldValue::Number(1e300))]);
        assert_eq!(
            c.setting_number("n", f64::NEG_INFINITY, f64::INFINITY),
            Some(1e300)
        );
    }
}
