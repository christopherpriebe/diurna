//! Stat lines that several plugins would otherwise each build the same way.

use crate::hooks::{Stat, View};
use crate::{fmt_dur, Context};

impl Context {
    /// The stat line "`title`, this week" for the items of `type_id` in
    /// `view`: the time logged against the time planned, `50m of 1h 30m`, or
    /// the time logged alone (`50m`) when nothing is planned.
    ///
    /// The label ends with [`View::phrase`], so it follows the range on screen.
    /// An item counts for the view when its date is in it; its planned time is
    /// the length of its planned span and its logged time that of its actual
    /// span (none counts as 0).
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let today = Date::new(2026, 10, 21).unwrap();
    /// let mut session = Item::new("s1", "gym/session", "Legs", today, Span::new(600, 690));
    /// session.actual = Some(Span::new(600, 650));
    /// let ctx = Context::new(today, 700, today, vec![session], vec![]);
    ///
    /// let stat = ctx.time_stat("Gym sessions", "gym/session", &View::week_of(today));
    /// assert_eq!(stat, Stat::new("Gym sessions, this week", "50m of 1h 30m"));
    /// ```
    pub fn time_stat(&self, title: &str, type_id: &str, view: &View) -> Stat {
        let (mut done, mut planned) = (0, 0);
        for item in self
            .items
            .iter()
            .filter(|i| i.type_id == type_id && view.contains(i.date))
        {
            planned += item.planned.duration();
            done += item.actual.map_or(0, |a| a.duration());
        }
        let time = if planned > 0 {
            format!("{} of {}", fmt_dur(done), fmt_dur(planned))
        } else {
            fmt_dur(done)
        };
        Stat::new(format!("{title}, {}", view.phrase(self.today)), time)
    }
}

#[cfg(test)]
mod tests {
    use crate::helpers::test_support::{ctx, d, item};
    use crate::{Span, View, ViewKind};

    #[test]
    fn helpers_time_stat_sums_the_items_of_the_type_in_the_view() {
        let mut logged = item("gym/session", "2026-10-20", 600, 690);
        logged.actual = Some(Span::new(600, 650));
        let mut late = item("gym/session", "2026-10-22", 600, 660);
        late.actual = Some(Span::new(600, 625));
        let c = ctx(vec![
            logged,
            late,
            // Another type, and another week.
            item("core/event", "2026-10-20", 600, 700),
            item("gym/session", "2026-10-27", 600, 700),
        ]);
        let stat = c.time_stat("Gym", "gym/session", &View::week_of(c.today));
        assert_eq!(stat.label, "Gym, this week");
        assert_eq!(stat.value, "1h 15m of 2h 30m");
    }

    #[test]
    fn helpers_time_stat_follows_the_view() {
        let c = ctx(vec![item("gym/session", "2026-10-27", 600, 700)]);
        let next = View::week_of(d("2026-10-27"));
        let stat = c.time_stat("Gym", "gym/session", &next);
        assert_eq!(stat.label, "Gym, in the week of 26 Oct");
        assert_eq!(stat.value, "0m of 1h 40m");
        let day = View {
            kind: ViewKind::Day,
            start: d("2026-10-21"),
            end: d("2026-10-21"),
        };
        assert_eq!(c.time_stat("Gym", "gym/session", &day).value, "0m");
    }

    #[test]
    fn helpers_time_stat_shows_only_the_logged_time_without_a_plan() {
        // An item whose planned span is empty plans nothing.
        let mut item = item("gym/session", "2026-10-21", 600, 600);
        item.actual = Some(Span::new(600, 645));
        let c = ctx(vec![item]);
        let stat = c.time_stat("Gym", "gym/session", &View::week_of(c.today));
        assert_eq!(stat.value, "45m");
    }
}
