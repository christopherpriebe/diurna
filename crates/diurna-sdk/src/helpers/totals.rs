//! Sums and means of a field over the items of one type in one week.

use crate::types::{FieldValue, Item};
use crate::{Context, Phase, Week};

/// Sums of one field over the items of one type in one week, see
/// [`Context::totals`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Totals {
    /// Sum of the plan-phase values.
    pub plan: f64,
    /// Sum of the actual-phase values.
    pub actual: f64,
    /// Number of items of the type dated in the week, whether or not they
    /// carry the field.
    pub items: usize,
    /// Number of those items that have an actual-phase value for the field,
    /// i.e. how many were logged.
    pub items_with_actual: usize,
}

/// The plugin that owns `type_id`: the part before the `/`, or `""` for an id
/// without a namespace (which matches no plugin).
fn owner(type_id: &str) -> &str {
    type_id.split_once('/').map_or("", |(plugin, _)| plugin)
}

/// The number stored in `value`, if it is a number or a duration (in
/// seconds). Non-finite numbers and every other kind count as absent.
fn numeric(value: &FieldValue) -> Option<f64> {
    match *value {
        FieldValue::Number(n) if n.is_finite() => Some(n),
        FieldValue::Duration(seconds) => Some(f64::from(seconds)),
        _ => None,
    }
}

impl Context {
    /// Sums `field_key` over the items of `type_id` dated in `week`, reading
    /// the values stored by the plugin that owns the type (the part of
    /// `type_id` before the `/`; `"running"` for `"running/run"`).
    ///
    /// `plan` adds up the plan-phase values and `actual` the actual-phase
    /// values. Number fields count as they are, duration fields as seconds;
    /// items without the field, and fields of any other kind, add nothing but
    /// still count in [`Totals::items`]. Use
    /// [`totals_from`](Context::totals_from) for a field another plugin
    /// stores on the type.
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// fn run(id: &str, day: u8, planned: f64, ran: Option<f64>) -> Item {
    ///     let date = Date::new(2026, 10, day).unwrap();
    ///     let mut item = Item::new(id, "running/run", "Run", date, Span::new(420, 480));
    ///     item.data.push(PluginData {
    ///         plugin: "running".into(),
    ///         plan: vec![Field::new("distance", FieldValue::Number(planned))],
    ///         actual: ran
    ///             .map(|km| Field::new("distance", FieldValue::Number(km)))
    ///             .into_iter()
    ///             .collect(),
    ///     });
    ///     item
    /// }
    ///
    /// let today = Date::new(2026, 10, 21).unwrap();
    /// let ctx = Context {
    ///     today,
    ///     now: 0,
    ///     horizon_end: Date::new(2026, 11, 4).unwrap(),
    ///     // Last week (2026-W42): two runs, one of them skipped.
    ///     items: vec![run("a", 13, 8.0, Some(7.5)), run("b", 15, 10.0, None)],
    ///     settings: vec![],
    ///     dismissed: vec![],
    ///     collections: vec![],
    /// };
    ///
    /// let last = ctx.totals("running/run", "distance", Week::containing(&today).prev());
    /// assert_eq!((last.plan, last.actual), (18.0, 7.5));
    /// assert_eq!((last.items, last.items_with_actual), (2, 1));
    /// ```
    pub fn totals(&self, type_id: &str, field_key: &str, week: Week) -> Totals {
        self.totals_from(owner(type_id), type_id, field_key, week)
    }

    /// Like [`totals`](Context::totals), but reads the values stored by
    /// `plugin` instead of the plugin that owns the type. Use it for a field
    /// an extension of another plugin adds to the type.
    pub fn totals_from(&self, plugin: &str, type_id: &str, field_key: &str, week: Week) -> Totals {
        let mut totals = Totals::default();
        for item in self.items_of(type_id, week) {
            totals.items += 1;
            if let Some(plan) = item.field(plugin, field_key, Phase::Plan).and_then(numeric) {
                totals.plan += plan;
            }
            if let Some(actual) = item
                .field(plugin, field_key, Phase::Actual)
                .and_then(numeric)
            {
                totals.actual += actual;
                totals.items_with_actual += 1;
            }
        }
        totals
    }

    /// Mean of the actual-phase values of `field_key` over the items of
    /// `type_id` dated in `week`, or `None` if none has one. Reads the type's
    /// own plugin namespace like [`totals`](Context::totals); numbers count
    /// as they are, durations as seconds.
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let day = Date::new(2026, 10, 13).unwrap();
    /// let mut run = Item::new("a", "running/run", "Run", day, Span::new(420, 480));
    /// run.data.push(PluginData {
    ///     plugin: "running".into(),
    ///     plan: vec![],
    ///     actual: vec![Field::new("effort", FieldValue::Number(6.0))],
    /// });
    /// let ctx = Context {
    ///     today: day,
    ///     now: 0,
    ///     horizon_end: day,
    ///     items: vec![run],
    ///     settings: vec![],
    ///     dismissed: vec![],
    ///     collections: vec![],
    /// };
    ///
    /// let week = Week::containing(&day);
    /// assert_eq!(ctx.average("running/run", "effort", week), Some(6.0));
    /// assert_eq!(ctx.average("running/run", "effort", week.next()), None);
    /// ```
    pub fn average(&self, type_id: &str, field_key: &str, week: Week) -> Option<f64> {
        self.average_from(owner(type_id), type_id, field_key, week)
    }

    /// Like [`average`](Context::average), but reads the values stored by
    /// `plugin`.
    pub fn average_from(
        &self,
        plugin: &str,
        type_id: &str,
        field_key: &str,
        week: Week,
    ) -> Option<f64> {
        let totals = self.totals_from(plugin, type_id, field_key, week);
        (totals.items_with_actual > 0).then(|| totals.actual / totals.items_with_actual as f64)
    }

    /// The items of `type_id` dated in `week`.
    fn items_of<'a>(&'a self, type_id: &'a str, week: Week) -> impl Iterator<Item = &'a Item> {
        self.items
            .iter()
            .filter(move |item| item.type_id == type_id && week.contains(&item.date))
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::*;
    use crate::Field;

    /// A 07:00 run on `date` with `distance` values in the plan and actual
    /// phase of the running plugin.
    fn run(date: &str, plan: Option<f64>, actual: Option<f64>) -> Item {
        with_data(
            item("running/run", date, 420, 480),
            "running",
            plan.map(|n| num("distance", n)).into_iter().collect(),
            actual.map(|n| num("distance", n)).into_iter().collect(),
        )
    }

    /// A run on `date` with one field set in the given phases.
    fn run_with(date: &str, plan: Vec<Field>, actual: Vec<Field>) -> Item {
        with_data(item("running/run", date, 420, 480), "running", plan, actual)
    }

    #[test]
    fn helpers_totals_sum_plan_and_actual() {
        let c = ctx(vec![
            run("2026-10-19", Some(8.0), Some(7.0)),
            run("2026-10-25", Some(12.0), Some(12.5)),
            run("2026-10-22", Some(5.0), None),
        ]);
        let t = c.totals("running/run", "distance", w43());
        assert_eq!(t.plan, 25.0);
        assert_eq!(t.actual, 19.5);
        assert_eq!(t.items, 3);
        assert_eq!(t.items_with_actual, 2);
    }

    #[test]
    fn helpers_totals_ignore_items_outside_the_week_and_other_types() {
        let other = with_data(
            item("gym/workout", "2026-10-20", 420, 480),
            "gym",
            vec![num("distance", 99.0)],
            vec![],
        );
        let c = ctx(vec![
            run("2026-10-18", Some(8.0), Some(8.0)), // Sunday before
            run("2026-10-26", Some(8.0), Some(8.0)), // Monday after
            run("2026-10-20", Some(3.0), Some(2.0)),
            other,
        ]);
        let t = c.totals("running/run", "distance", w43());
        assert_eq!((t.plan, t.actual, t.items), (3.0, 2.0, 1));
        assert_eq!(c.totals("running/run", "distance", w43().prev()).items, 1);
    }

    #[test]
    fn helpers_totals_missing_and_non_number_fields() {
        let bare = item("running/run", "2026-10-19", 420, 480);
        let odd = run_with(
            "2026-10-20",
            vec![
                Field::new("distance", FieldValue::Text("far".into())),
                Field::new("pace", FieldValue::Number(1.0)),
            ],
            vec![Field::new("distance", FieldValue::Flag(true))],
        );
        let nan = run_with("2026-10-21", vec![num("distance", f64::NAN)], vec![]);
        let c = ctx(vec![bare, odd, nan]);
        let t = c.totals("running/run", "distance", w43());
        assert_eq!(
            t,
            Totals {
                plan: 0.0,
                actual: 0.0,
                items: 3,
                items_with_actual: 0
            }
        );
        // No items at all.
        assert_eq!(
            ctx(vec![]).totals("running/run", "distance", w43()),
            Totals::default()
        );
    }

    #[test]
    fn helpers_totals_read_the_types_own_plugin_namespace() {
        let i = with_data(
            run("2026-10-19", Some(8.0), Some(7.0)),
            // Another plugin stores the same key on the item.
            "core-overhead",
            vec![num("distance", 100.0)],
            vec![num("distance", 100.0)],
        );
        let c = ctx(vec![i]);
        let own = c.totals("running/run", "distance", w43());
        assert_eq!((own.plan, own.actual), (8.0, 7.0));
        let other = c.totals_from("core-overhead", "running/run", "distance", w43());
        assert_eq!((other.plan, other.actual), (100.0, 100.0));
        // A type id without a namespace matches no plugin.
        assert_eq!(c.totals("run", "distance", w43()).plan, 0.0);
    }

    #[test]
    fn helpers_totals_count_durations_as_seconds() {
        let i = run_with(
            "2026-10-19",
            vec![Field::new("pace", FieldValue::Duration(330))],
            vec![Field::new("pace", FieldValue::Duration(300))],
        );
        let t = ctx(vec![i]).totals("running/run", "pace", w43());
        assert_eq!((t.plan, t.actual), (330.0, 300.0));
    }

    #[test]
    fn helpers_average_of_actuals() {
        let c = ctx(vec![
            run_with("2026-10-19", vec![], vec![num("effort", 6.0)]),
            run_with("2026-10-21", vec![], vec![num("effort", 9.0)]),
            // Planned only: does not take part in the average.
            run_with("2026-10-22", vec![num("effort", 1.0)], vec![]),
        ]);
        assert_eq!(c.average("running/run", "effort", w43()), Some(7.5));
        assert_eq!(c.average("running/run", "effort", w43().next()), None);
        assert_eq!(c.average("running/run", "distance", w43()), None);
        assert_eq!(c.average_from("gym", "running/run", "effort", w43()), None);
    }
}
