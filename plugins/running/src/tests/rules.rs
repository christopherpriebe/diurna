//! The hard-run and weekly-jump rules on hand-made calendars.

use super::*;

#[test]
fn running_warns_about_hard_runs_on_consecutive_days() {
    let items = vec![
        run("t", "2026-10-20", "tempo", 10.0, None),
        run("l", "2026-10-21", "long", 10.0, None),
        run("e", "2026-10-22", "easy", 10.0, None),
    ];
    let warnings = host_check(&ctx(items));
    assert_eq!(
        warnings,
        [Warning::item(
            "l",
            Severity::Warn,
            "Hard runs on consecutive days: long after tempo."
        )]
    );
}

#[test]
fn running_hard_runs_on_consecutive_days_are_found_across_the_iso_week_boundary() {
    // Sunday of W43 and Monday of W44.
    let items = vec![
        run("l", "2026-10-25", "long", 10.0, None),
        run("t", "2026-10-26", "tempo", 10.0, None),
    ];
    let warnings = host_check_window(
        &ctx_on("2026-10-25", 480, items, vec![]),
        d("2026-10-19"),
        d("2026-11-01"),
    );
    assert_eq!(
        warnings,
        [Warning::item(
            "t",
            Severity::Warn,
            "Hard runs on consecutive days: tempo after long."
        )]
    );
}

#[test]
fn running_two_hard_runs_on_the_same_day_are_not_consecutive_days() {
    let items = vec![
        run("t", "2026-10-21", "tempo", 10.0, None),
        run("i", "2026-10-21", "intervals", 10.0, None),
    ];
    assert_eq!(host_check(&ctx(items)), []);
}

#[test]
fn running_hard_runs_with_a_day_between_or_easy_runs_do_not_warn() {
    let items = vec![
        run("t", "2026-10-20", "intervals", 10.0, None),
        run("e", "2026-10-21", "easy", 10.0, None),
        run("l", "2026-10-22", "long", 10.0, None),
    ];
    assert!(host_check(&ctx(items))
        .iter()
        .all(|w| !w.message.starts_with("Hard runs")));
}

#[test]
fn running_warns_when_the_planned_week_jumps_more_than_15_percent() {
    // Last week 31 km logged; this week 36 km planned is +16%.
    let mut items = last_week();
    items.push(run("n1", "2026-10-20", "easy", 18.0, None));
    items.push(run("n2", "2026-10-23", "easy", 18.0, None));
    let warnings = host_check(&ctx(items.clone()));
    assert_eq!(
        warnings,
        [Warning::item(
            "n1",
            Severity::Warn,
            "Week 2026-W43 plans 36 km, +16% over the last logged week (31 km)."
        )]
    );
    // 35 km is +12.9%: fine.
    items[3] = run("n1", "2026-10-20", "easy", 17.0, None);
    assert!(host_check(&ctx(items)).is_empty());
}

#[test]
fn running_jump_rule_needs_a_logged_week_and_ignores_past_weeks() {
    let planned_only = vec![run("n1", "2026-10-20", "easy", 30.0, None)];
    assert!(host_check(&ctx(planned_only)).is_empty());
    // Last week is entirely in the past: its own jump is nobody's business.
    let mut items = last_week();
    items.push(run("old", "2026-10-06", "easy", 5.0, Some((5.0, 4.0, 30))));
    assert!(host_check(&ctx(items)).is_empty());
}
