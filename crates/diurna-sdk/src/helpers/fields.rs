//! Reading one field of the values a plugin stores on an item.

use crate::types::{FieldValue, Item};
use crate::Phase;

impl Item {
    /// The first value of the field `key` that `plugin` stores on this item
    /// in `phase`, or `None` when it stores none.
    ///
    /// [`Phase::Plan`] and [`Phase::Actual`] read that half of the plugin's
    /// values; [`Phase::Both`] reads the plan first and the actual values
    /// where the plan has no such field. Another plugin's values of the same
    /// key are never read.
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let day = Date::new(2026, 10, 21).unwrap();
    /// let mut run = Item::new("a", "running/run", "Run", day, Span::new(420, 480));
    /// run.data.push(PluginData {
    ///     plugin: "running".into(),
    ///     plan: vec![Field::new("distance", FieldValue::Number(8.0))],
    ///     actual: vec![Field::new("distance", FieldValue::Number(7.5))],
    /// });
    ///
    /// assert_eq!(
    ///     run.field("running", "distance", Phase::Plan),
    ///     Some(&FieldValue::Number(8.0))
    /// );
    /// assert_eq!(
    ///     run.field("running", "distance", Phase::Actual),
    ///     Some(&FieldValue::Number(7.5))
    /// );
    /// assert_eq!(run.field("gym", "distance", Phase::Plan), None);
    /// ```
    pub fn field(&self, plugin: &str, key: &str, phase: Phase) -> Option<&FieldValue> {
        let find = |plan: bool| {
            self.data
                .iter()
                .filter(|data| data.plugin == plugin)
                .flat_map(|data| if plan { &data.plan } else { &data.actual })
                .find(|field| field.key == key)
                .map(|field| &field.value)
        };
        match phase {
            Phase::Plan => find(true),
            Phase::Actual => find(false),
            Phase::Both => find(true).or_else(|| find(false)),
        }
    }

    /// Like [`field`](Item::field) for a text field: the text, trimmed.
    /// A blank text, and a field of any other kind, count as absent.
    ///
    /// For [`Phase::Both`] a blank plan text also counts as absent, so the
    /// actual's text is used when it is not blank. A plan value that is not
    /// text still wins, and the result is `None`: only a blank text falls
    /// through to the actual.
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let day = Date::new(2026, 10, 21).unwrap();
    /// let mut run = Item::new("a", "running/run", "Run", day, Span::new(420, 480));
    /// run.data.push(PluginData {
    ///     plugin: "running".into(),
    ///     plan: vec![
    ///         Field::new("route", FieldValue::Text("  river loop ".into())),
    ///         Field::new("note", FieldValue::Text("   ".into())),
    ///     ],
    ///     actual: vec![Field::new("note", FieldValue::Text(" felt good ".into()))],
    /// });
    ///
    /// assert_eq!(run.field_text("running", "route", Phase::Plan), Some("river loop"));
    /// assert_eq!(run.field_text("running", "note", Phase::Plan), None);
    /// // A blank plan text does not hide the actual's.
    /// assert_eq!(run.field_text("running", "note", Phase::Both), Some("felt good"));
    /// ```
    pub fn field_text(&self, plugin: &str, key: &str, phase: Phase) -> Option<&str> {
        /// The trimmed, non-blank text of `value`.
        fn text_of(value: Option<&FieldValue>) -> Option<&str> {
            match value? {
                FieldValue::Text(text) => Some(text.trim()).filter(|text| !text.is_empty()),
                _ => None,
            }
        }
        if phase != Phase::Both {
            return text_of(self.field(plugin, key, phase));
        }
        // A set plan, or a plan value of another kind, is the answer; no plan
        // or a blank plan text leaves it to the actual.
        match self.field(plugin, key, Phase::Plan) {
            None => text_of(self.field(plugin, key, Phase::Actual)),
            Some(FieldValue::Text(text)) if text.trim().is_empty() => {
                text_of(self.field(plugin, key, Phase::Actual))
            }
            plan => text_of(plan),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::*;

    #[test]
    fn helpers_field_text_trims_and_drops_blanks() {
        let text = |value: &str| {
            with_data(
                item("x/y", "2026-10-19", 420, 480),
                "x",
                vec![crate::Field::new("t", FieldValue::Text(value.into()))],
                vec![],
            )
        };
        assert_eq!(text("  hi ").field_text("x", "t", Phase::Plan), Some("hi"));
        assert_eq!(text(" ").field_text("x", "t", Phase::Plan), None);
        assert_eq!(text("hi").field_text("x", "t", Phase::Actual), None);
        let number = with_data(
            item("x/y", "2026-10-19", 420, 480),
            "x",
            vec![num("t", 1.0)],
            vec![],
        );
        assert_eq!(number.field_text("x", "t", Phase::Plan), None);
    }

    #[test]
    fn helpers_field_text_both_falls_through_a_blank_plan_to_the_actual() {
        let both = |plan: &str, actual: Option<&str>| {
            let text = |v: &str| crate::Field::new("t", FieldValue::Text(v.into()));
            with_data(
                item("x/y", "2026-10-19", 420, 480),
                "x",
                vec![text(plan)],
                actual.map(text).into_iter().collect(),
            )
        };
        // A blank plan counts as absent, so the actual shows.
        assert_eq!(
            both("  ", Some(" done ")).field_text("x", "t", Phase::Both),
            Some("done")
        );
        // A set plan wins over the actual.
        assert_eq!(
            both("planned", Some("done")).field_text("x", "t", Phase::Both),
            Some("planned")
        );
        // Nothing but blanks, or a blank plan and no actual: absent.
        assert_eq!(both("", Some("  ")).field_text("x", "t", Phase::Both), None);
        assert_eq!(both("  ", None).field_text("x", "t", Phase::Both), None);
        // Plan and Actual read only their own half.
        assert_eq!(
            both("", Some("done")).field_text("x", "t", Phase::Plan),
            None
        );
        assert_eq!(
            both("planned", Some("done")).field_text("x", "t", Phase::Actual),
            Some("done")
        );
    }

    #[test]
    fn helpers_field_text_both_keeps_a_non_text_plan_value_in_front() {
        let item = with_data(
            item("x/y", "2026-10-19", 420, 480),
            "x",
            vec![num("t", 1.0)],
            vec![crate::Field::new("t", FieldValue::Text("done".into()))],
        );
        assert_eq!(item.field_text("x", "t", Phase::Both), None);
    }
}
