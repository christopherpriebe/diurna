//! Sizing a week from last week's logged km: growth, hold, cutback.

use super::*;

#[test]
fn running_growth_when_the_plan_was_met_at_easy_effort() {
    let proposals = plan(&ctx(last_week()));
    let week = in_week(&proposals, "2026-W43");
    let total: f64 = week.iter().map(|p| distance(p)).sum();
    // Sized from the 31 km logged, not the 32 planned.
    assert!((total - 34.1).abs() < 0.05, "{total}");
    assert!(week
        .iter()
        .all(|p| p.reason == "Last week 31 of 32 km, effort 6: +10%."));
}

#[test]
fn running_growth_uses_the_weekly_increase_setting() {
    let c = ctx_on(
        "2026-10-19",
        480,
        last_week(),
        vec![num("weekly_increase", 20.0)],
    );
    let week = plan(&c);
    let week = in_week(&week, "2026-W43");
    let total: f64 = week.iter().map(|p| distance(p)).sum();
    assert!((total - 37.2).abs() < 0.05, "{total}");
    assert!(
        week[0].reason.ends_with("effort 6: +20%."),
        "{}",
        week[0].reason
    );
}

#[test]
fn running_holds_when_less_than_90_percent_of_the_plan_was_run() {
    let mut items = last_week();
    // 22 of 32 km.
    items[0] = run("a", "2026-10-13", "tempo", 11.0, Some((2.0, 6.0, 12)));
    let proposals = plan(&ctx(items));
    let week = in_week(&proposals, "2026-W43");
    let total: f64 = week.iter().map(|p| distance(p)).sum();
    assert!((total - 23.0).abs() < 0.05, "{total}");
    assert_eq!(week[0].reason, "Last week 23 of 32 km, effort 6: hold.");
}

/// Last week (W42): one run planned at 30 km, `logged` km run at `effort`.
fn one_run_last_week(logged: f64, effort: f64) -> Vec<Item> {
    vec![run(
        "a",
        "2026-10-13",
        "long",
        30.0,
        Some((logged, effort, 120)),
    )]
}

/// The km and the reason the planner gives the week W43.
fn week_43(items: Vec<Item>) -> (f64, String) {
    let proposals = plan(&ctx(items));
    let week = in_week(&proposals, "2026-W43");
    let total: f64 = week.iter().map(|p| distance(p)).sum();
    (total, week[0].reason.clone())
}

#[test]
fn running_exactly_90_percent_of_the_plan_is_a_good_week() {
    // 27 of 30 km is exactly 90%: grows by 10% (29.7), not held at 27.
    let (total, reason) = week_43(one_run_last_week(27.0, 6.0));
    assert!((total - 29.7).abs() < 0.05, "{total}");
    assert_eq!(reason, "Last week 27 of 30 km, effort 6: +10%.");
}

#[test]
fn running_a_hair_under_90_percent_of_the_plan_holds_the_logged_km() {
    // 26.9 of 30 km is 89.7%: held at the 26.9 logged, not grown.
    let (total, reason) = week_43(one_run_last_week(26.9, 6.0));
    assert!((total - 26.9).abs() < 0.05, "{total}");
    assert_eq!(reason, "Last week 26.9 of 30 km, effort 6: hold.");
}

#[test]
fn running_an_average_effort_between_seven_and_eight_holds() {
    // The plan was met, but the average effort of 7 and 8 is 7.5.
    let items = vec![
        run("a", "2026-10-13", "easy", 15.0, Some((15.0, 7.0, 90))),
        run("b", "2026-10-15", "easy", 15.0, Some((15.0, 8.0, 90))),
    ];
    let (total, reason) = week_43(items);
    assert!((total - 30.0).abs() < 0.05, "{total}");
    assert_eq!(reason, "Last week 30 of 30 km, effort 7.5: hold.");
}

#[test]
fn running_holds_when_the_effort_was_high() {
    let items = vec![
        run("a", "2026-10-13", "tempo", 16.0, Some((16.0, 8.0, 96))),
        run("b", "2026-10-18", "long", 16.0, Some((16.0, 9.0, 96))),
    ];
    let proposals = plan(&ctx(items));
    let week = in_week(&proposals, "2026-W43");
    let total: f64 = week.iter().map(|p| distance(p)).sum();
    assert!((total - 32.0).abs() < 0.05, "{total}");
    assert_eq!(week[0].reason, "Last week 32 of 32 km, effort 8.5: hold.");
}

#[test]
fn running_effort_of_exactly_seven_still_grows() {
    let items = vec![run("a", "2026-10-13", "long", 20.0, Some((20.0, 7.0, 120)))];
    let proposals = plan(&ctx(items));
    assert!(in_week(&proposals, "2026-W43")[0].reason.ends_with("+10%."));
}

#[test]
fn running_every_nth_week_is_a_cutback_of_20_percent() {
    // W44 is a multiple of the default 4; this week (W43) is projected to be
    // met, so W44 is 80% of W43's 34.1 km.
    let proposals = plan(&ctx(last_week()));
    let week = in_week(&proposals, "2026-W44");
    let total: f64 = week.iter().map(|p| distance(p)).sum();
    assert!((total - 27.3).abs() < 0.05, "{total}");
    assert_eq!(
        week[0].reason,
        "This week 34.1 km planned, effort 6: cutback week, -20%."
    );
}

#[test]
fn running_cutback_every_is_a_setting_and_zero_turns_it_off() {
    let off = ctx_on(
        "2026-10-19",
        480,
        last_week(),
        vec![num("cutback_every", 0.0)],
    );
    let proposals = plan(&off);
    let week = in_week(&proposals, "2026-W44");
    let total: f64 = week.iter().map(|p| distance(p)).sum();
    assert!((total - 37.5).abs() < 0.1, "{total}");
    let on = ctx_on(
        "2026-10-19",
        480,
        last_week(),
        vec![num("cutback_every", 3.0)],
    );
    // W42 is a multiple of 3, W43 is not.
    let proposals = plan(&on);
    assert!(in_week(&proposals, "2026-W43")[0].reason.ends_with("+10%."));
}

#[test]
fn running_without_any_history_proposes_nothing() {
    assert!(plan(&ctx(vec![])).is_empty());
}

#[test]
fn running_with_only_logged_km_and_no_plan_grows_from_the_actual() {
    let items = vec![run("a", "2026-10-13", "easy", 0.0, Some((20.0, 5.0, 120)))];
    let proposals = plan(&ctx(items));
    let week = in_week(&proposals, "2026-W43");
    assert_eq!(week[0].reason, "Last week 20 km, effort 5: +10%.");
    let total: f64 = week.iter().map(|p| distance(p)).sum();
    assert!((total - 22.0).abs() < 0.05);
}

#[test]
fn running_without_logged_km_the_plan_is_held() {
    let items = vec![run("a", "2026-10-13", "easy", 20.0, None)];
    let proposals = plan(&ctx(items));
    let week = in_week(&proposals, "2026-W43");
    let total: f64 = week.iter().map(|p| distance(p)).sum();
    assert!((total - 20.0).abs() < 0.05, "{total}");
    assert_eq!(week[0].reason, "Last week 0 of 20 km: hold.");
}

#[test]
fn running_the_week_after_a_cutback_sizes_from_the_last_full_week() {
    // W44 is the cutback week; today is in W45.
    let items = vec![
        run("a", "2026-10-20", "long", 34.0, Some((34.0, 6.0, 204))),
        run("b", "2026-10-27", "easy", 27.0, Some((27.0, 5.0, 162))),
    ];
    let proposals = plan(&ctx_on("2026-11-02", 480, items, vec![]));
    let week = in_week(&proposals, "2026-W45");
    let total: f64 = week.iter().map(|p| distance(p)).sum();
    assert!((total - 37.4).abs() < 0.05, "{total}");
    assert_eq!(
        week[0].reason,
        "Last full week 34 of 34 km, effort 6: +10%."
    );
    let next = in_week(&proposals, "2026-W46");
    let total: f64 = next.iter().map(|p| distance(p)).sum();
    assert!((total - 41.1).abs() < 0.05, "{total}");
}

#[test]
fn running_the_projected_week_after_a_cutback_resumes_from_the_same_base() {
    let items = vec![run("a", "2026-10-20", "long", 34.0, Some((34.0, 6.0, 204)))];
    let proposals = plan(&ctx_on("2026-10-26", 480, items, vec![]));
    let cut = in_week(&proposals, "2026-W44");
    let total: f64 = cut.iter().map(|p| distance(p)).sum();
    assert!((total - 27.2).abs() < 0.05, "{total}");
    assert_eq!(
        cut[0].reason,
        "Last week 34 of 34 km, effort 6: cutback week, -20%."
    );
    let after = in_week(&proposals, "2026-W45");
    let total: f64 = after.iter().map(|p| distance(p)).sum();
    assert!((total - 37.4).abs() < 0.05, "{total}");
    assert_eq!(
        after[0].reason,
        "Before the cutback week 34 of 34 km, effort 6: +10%."
    );
}

#[test]
fn running_growth_rounds_down_so_15_percent_never_trips_the_rule() {
    // 20 km logged at +15% is exactly 23.0; 21.3 km would be 24.495 and must
    // not round up to 24.5 (+15.02%).
    for logged in [20.0, 21.3, 33.7, 41.9] {
        let items = vec![run(
            "a",
            "2026-10-13",
            "long",
            logged,
            Some((logged, 6.0, 120)),
        )];
        let c = ctx_on("2026-10-19", 480, items, vec![num("weekly_increase", 15.0)]);
        let proposals = plan(&c);
        let total: f64 = in_week(&proposals, "2026-W43")
            .iter()
            .map(|p| distance(p))
            .sum();
        assert!(total <= logged * 1.15 + 1e-6, "{logged}: {total}");
        assert!(total >= logged * 1.15 - 0.15, "{logged}: {total}");
        assert_eq!(host_check(&accept_all(&c, &[])), [], "{logged}");
    }
}
