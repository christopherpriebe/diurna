//! The two rules: a session too close to bedtime, and too many practice days
//! in a row.

use super::*;

/// A planned session on `date` from `start` to `end` minutes.
fn planned(id: &str, date: &str, start: i32, end: i32) -> Item {
    let mut item = session(id, date, "Bloodbath");
    item.planned = Span::new(start, end);
    item.occupied = item.planned;
    item
}

#[test]
fn gd_warns_about_a_session_that_ends_within_the_wind_down_before_bedtime() {
    // Session 20:30-21:30, bedtime 22:00: it ends 30 minutes before bed.
    let items = vec![
        planned("late", "2026-10-21", 1230, 1290),
        night("2026-10-21", 1320, 1860),
    ];
    assert_eq!(
        host_check(&ctx(items)),
        [Warning::item(
            "late",
            Severity::Warn,
            "Practice ends at 9:30pm, 30 min before bedtime (10pm): a late session makes it harder to sleep."
        )]
    );
}

#[test]
fn gd_a_session_that_ends_early_enough_does_not_warn() {
    let items = vec![
        planned("ok", "2026-10-21", 1020, 1080),
        night("2026-10-21", 1320, 1860),
    ];
    assert!(host_check(&ctx(items)).is_empty());
}

#[test]
fn gd_the_wind_down_setting_changes_when_the_bedtime_rule_fires() {
    let items = vec![
        planned("s", "2026-10-21", 1230, 1290),
        night("2026-10-21", 1320, 1860),
    ];
    let calm = ctx_with(items.clone(), vec![num("wind_down_minutes", 15.0)]);
    assert!(host_check(&calm).is_empty());
    let strict = ctx_with(items, vec![num("wind_down_minutes", 60.0)]);
    assert_eq!(
        host_check(&strict),
        [Warning::item(
            "s",
            Severity::Warn,
            "Practice ends at 9:30pm, 30 min before bedtime (10pm): a late session makes it harder to sleep."
        )]
    );
}

#[test]
fn gd_the_wind_down_edge_and_a_session_that_starts_after_bedtime() {
    // Bedtime 10pm, the default wind-down 60 min: a session may end at 9pm.
    let on = |start: i32, end: i32| {
        host_check(&ctx(vec![
            planned("s", "2026-10-21", start, end),
            night("2026-10-21", 1320, 1860),
        ]))
    };
    assert_eq!(on(1200, 1260), []);
    assert_eq!(
        on(1201, 1261),
        [Warning::item(
            "s",
            Severity::Warn,
            "Practice ends at 9:01pm, 59 min before bedtime (10pm): a late session makes it harder to sleep."
        )]
    );
    // Starting after bedtime is not "practice before bed".
    assert_eq!(on(1350, 1380), []);
}

#[test]
fn gd_a_session_that_ends_at_bedtime_says_so() {
    // Session 21:00-22:00, bedtime 22:00.
    let items = vec![
        planned("s", "2026-10-21", 1260, 1320),
        night("2026-10-21", 1320, 1860),
    ];
    assert_eq!(
        host_check(&ctx(items)),
        [Warning::item(
            "s",
            Severity::Warn,
            "Practice ends at bedtime (10pm): a late session makes it harder to sleep."
        )]
    );
}

#[test]
fn gd_a_session_that_runs_past_bedtime_says_by_how_much() {
    // Session 21:30-22:30, bedtime 22:00.
    let items = vec![
        planned("s", "2026-10-21", 1290, 1350),
        night("2026-10-21", 1320, 1860),
    ];
    assert_eq!(
        host_check(&ctx(items)),
        [Warning::item(
            "s",
            Severity::Warn,
            "Practice runs 30 min past bedtime (10pm): a late session makes it harder to sleep."
        )]
    );
}

#[test]
fn gd_without_planned_sleep_there_is_no_bedtime_to_warn_about() {
    assert!(host_check(&ctx(vec![planned("s", "2026-10-21", 1300, 1400)])).is_empty());
}

#[test]
fn gd_other_plugins_items_are_not_checked() {
    let mut late = event("e", "2026-10-21", 1230, 1290);
    late.type_id = "running/run".into();
    let items = vec![late, night("2026-10-21", 1320, 1860)];
    assert!(host_check(&ctx(items)).is_empty());
}

/// Sessions on every day from `first` for `days` days, ids `d0`, `d1`, ...
fn row(first: &str, days: usize) -> Vec<Item> {
    (0..days)
        .map(|i| {
            let date = d(first).add_days(i as i64).expect("date");
            planned(&format!("d{i}"), &date.to_string(), 1020, 1065)
        })
        .collect()
}

#[test]
fn gd_warns_on_the_fourth_practice_day_in_a_row() {
    let warnings = host_check(&ctx(row("2026-10-20", 5)));
    let ids: Vec<_> = warnings
        .iter()
        .map(|w| w.item_id().unwrap_or_default())
        .collect();
    assert_eq!(ids, ["d3", "d4"]);
    assert_eq!(warnings[0].severity, Severity::Warn);
    assert_eq!(
        warnings[0].message,
        "Practice day 4 in a row (limit 3): a rest day keeps it fun."
    );
}

#[test]
fn gd_three_in_a_row_or_a_gap_does_not_warn() {
    assert!(host_check(&ctx(row("2026-10-20", 3))).is_empty());
    let mut items = row("2026-10-20", 3);
    items.extend(row("2026-10-24", 3).into_iter().map(|mut i| {
        i.id = format!("x{}", i.id);
        i
    }));
    assert!(host_check(&ctx(items)).is_empty());
}

#[test]
fn gd_the_streak_counts_days_before_the_visible_window() {
    // Sat 17 and Sun 18 were played; Mon 19 and Tue 20 are planned. The Week
    // view (Mon to Sun) only shows the last two, but the history request
    // brings the days before.
    let mut items = row("2026-10-17", 4);
    items[0] = bloodbath("d0", "2026-10-17", 30.0);
    items[1] = bloodbath("d1", "2026-10-18", 31.0);
    let calendar = ctx(items);
    let warnings = host_check(&calendar);
    assert_eq!(
        warnings
            .iter()
            .map(|w| w.item_id().unwrap_or_default())
            .collect::<Vec<_>>(),
        ["d3"]
    );
}

#[test]
fn gd_two_sessions_on_one_day_are_one_practice_day() {
    let mut items = row("2026-10-20", 3);
    items.push(planned("extra", "2026-10-22", 1100, 1150));
    assert!(host_check(&ctx(items)).is_empty());
}

#[test]
fn gd_max_in_a_row_setting_changes_the_limit() {
    let c = ctx_with(row("2026-10-20", 3), vec![num("max_in_a_row", 2.0)]);
    let warnings = host_check(&c);
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].message.contains("day 3 in a row (limit 2)"));
}

#[test]
fn gd_streaks_that_are_already_over_are_nobodys_business() {
    // Today is Monday 2026-10-19; a row of five days last week is history.
    assert!(host_check(&ctx(row("2026-10-12", 5))).is_empty());
}

#[test]
fn gd_a_planned_session_that_never_happened_does_not_extend_a_row() {
    // Thursday. Mon and Wed were played, Tue was planned and skipped. Wed,
    // Thu, Fri is three in a row, not Mon to Thu.
    let items = vec![
        bloodbath("mon", "2026-10-19", 30.0),
        planned("tue", "2026-10-20", 1020, 1065),
        bloodbath("wed", "2026-10-21", 31.0),
        planned("thu", "2026-10-22", 1020, 1065),
        planned("fri", "2026-10-23", 1020, 1065),
    ];
    let calendar = ctx_on("2026-10-22", 480, items.clone(), vec![]);
    assert!(host_check(&calendar).is_empty());
    // Had Tuesday been played, Thursday would be the fourth day.
    let mut played = items;
    played[1] = bloodbath("tue", "2026-10-20", 30.0);
    let warnings = host_check(&ctx_on("2026-10-22", 480, played, vec![]));
    assert_eq!(warnings.len(), 2, "Thursday and Friday: {warnings:?}");
}

#[test]
fn gd_readable_runs_do_not_warn() {
    let items = vec![played("s", "2026-10-20", "Bloodbath (40m): 0-52, 34-100")];
    assert!(host_check(&ctx(items)).is_empty());
}

#[test]
fn gd_a_session_with_runs_but_no_actual_span_counts_as_played_for_a_row() {
    // Thursday. Tue has runs logged without an actual span.
    let mut tue = planned("tue", "2026-10-20", 1020, 1065);
    tue.data[0].actual.push(Field::new(
        "runs",
        FieldValue::Rows(shorthand_rows("Bloodbath: 0-30")),
    ));
    let items = vec![
        bloodbath("mon", "2026-10-19", 30.0),
        tue,
        bloodbath("wed", "2026-10-21", 31.0),
        planned("thu", "2026-10-22", 1020, 1065),
    ];
    let warnings = host_check(&ctx_on("2026-10-22", 480, items, vec![]));
    assert_eq!(
        warnings.len(),
        1,
        "Thursday is the fourth day: {warnings:?}"
    );
}
