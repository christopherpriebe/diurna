//! The stat lines.

use super::*;

#[test]
fn running_stats_show_km_done_against_planned_this_week() {
    let mut items = last_week();
    items.push(run("a", "2026-10-20", "easy", 12.0, Some((11.5, 5.0, 69))));
    items.push(run("b", "2026-10-22", "easy", 20.0, None));
    let stats = summarize(&ctx(items));
    assert_eq!(stats, [Stat::new("Running, this week", "11.5 of 32 km")]);
}

#[test]
fn running_stats_show_the_days_to_the_goal_race() {
    let settings = vec![Field::new("goal_race", FieldValue::Day(d("2026-11-15")))];
    let stats = summarize(&ctx_on("2026-10-19", 480, vec![], settings));
    assert_eq!(
        stats,
        [
            Stat::new("Running, this week", "0 of 0 km"),
            Stat::new("Goal race", "in 3w 6d"),
        ]
    );
    let past = vec![Field::new("goal_race", FieldValue::Day(d("2026-10-01")))];
    assert_eq!(summarize(&ctx_on("2026-10-19", 480, vec![], past)).len(), 1);
}

#[test]
fn running_stats_plan_is_the_proposed_week_until_a_run_is_accepted() {
    let c = ctx(last_week());
    assert_eq!(
        summarize(&c),
        [Stat::new("Running, this week", "0 of 34.1 km")]
    );
    let mut items = last_week();
    items.push(run("n", "2026-10-20", "easy", 12.0, None));
    assert_eq!(
        summarize(&ctx(items)),
        [Stat::new("Running, this week", "0 of 12 km")]
    );
}

#[test]
fn running_stats_follow_view() {
    let mut items = last_week();
    items.push(run("a", "2026-10-20", "easy", 12.0, Some((11.5, 5.0, 69))));
    items.push(run("b", "2026-10-22", "easy", 20.0, None));
    let c = ctx(items);
    let line = |v: &View| Running::summarize(&c, v).remove(0);

    // This week: 11.5 of 32 km.
    assert_eq!(
        line(&View::week_of(c.today)),
        Stat::new("Running, this week", "11.5 of 32 km")
    );
    // Last week: 31 of 32 km logged.
    assert_eq!(
        line(&View::week_of(d("2026-10-14"))),
        Stat::new("Running, in the week of 12 Oct", "31 of 32 km")
    );
    // One day, and a month holding both weeks.
    let day = View {
        kind: ViewKind::Day,
        start: d("2026-10-20"),
        end: d("2026-10-20"),
    };
    assert_eq!(
        line(&day),
        Stat::new("Running, on Tue 20 Oct", "11.5 of 12 km")
    );
    let month = View {
        kind: ViewKind::Month,
        start: d("2026-10-01"),
        end: d("2026-10-31"),
    };
    assert_eq!(
        line(&month),
        Stat::new("Running, this month", "42.5 of 64 km")
    );
}
