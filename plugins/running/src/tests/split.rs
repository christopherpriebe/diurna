//! Splitting a week's km into the long run, a quality session and easy runs.

use super::*;

#[test]
fn running_split_is_long_30_percent_one_quality_session_and_easy_rest() {
    let proposals = plan(&ctx(last_week()));
    let week = in_week(&proposals, "2026-W43");
    let by_key = |suffix: &str| {
        week.iter()
            .find(|p| p.key.ends_with(suffix))
            .map(|p| distance(p))
            .expect(suffix)
    };
    assert_eq!(week.len(), 3);
    assert!((by_key(":long") - 10.2).abs() < 0.001); // 30% of 34.1
    assert!((by_key(":tempo") - 11.95).abs() < 0.051);
    assert!((by_key(":easy-1") - 11.95).abs() < 0.051);
    let sum = by_key(":long") + by_key(":tempo") + by_key(":easy-1");
    assert!((sum - 34.1).abs() < 0.001);
}

#[test]
fn running_quality_session_alternates_between_tempo_and_intervals() {
    let proposals = plan(&ctx(last_week()));
    let keys: Vec<_> = proposals.iter().map(|p| p.key.as_str()).collect();
    assert!(keys.contains(&"run:2026-W43:tempo"), "{keys:?}");
    assert!(keys.contains(&"run:2026-W44:intervals"), "{keys:?}");
}

#[test]
fn running_with_one_run_day_the_week_is_a_single_long_run() {
    let settings = vec![choices("run_days", &["sun"])];
    let proposals = plan(&ctx_on("2026-10-19", 480, last_week(), settings));
    let week = in_week(&proposals, "2026-W43");
    assert_eq!(week.len(), 1);
    assert_eq!(week[0].key, "run:2026-W43:long");
    assert!((distance(week[0]) - 34.1).abs() < 0.05);
}

#[test]
fn running_distances_add_up_to_the_target() {
    let settings = vec![choices(
        "run_days",
        &["mon", "tue", "wed", "thu", "fri", "sun"],
    )];
    let proposals = plan(&ctx_on("2026-10-19", 480, last_week(), settings));
    let week = in_week(&proposals, "2026-W43");
    assert_eq!(week.len(), 6);
    let total: f64 = week.iter().map(|p| distance(p)).sum();
    assert!((total - 34.1).abs() < 0.001, "{total}");
}

#[test]
fn running_a_quality_session_avoids_the_days_next_to_other_hard_runs() {
    // A hard run already on Wednesday: Tuesday would sit next to it. Monday
    // follows last Sunday's long run, Saturday precedes the new long run, so
    // Friday is the first day away from every hard run.
    let mut items = last_week();
    items.push(run("w", "2026-10-21", "long", 5.0, None));
    let proposals = plan(&ctx(items));
    let tempo = proposals
        .iter()
        .find(|p| p.key == "run:2026-W43:tempo")
        .expect("tempo");
    assert_eq!(tempo.date, d("2026-10-23"));
    assert!(
        tempo
            .reason
            .ends_with("+10%. Moved from Tue: next to a hard run."),
        "{}",
        tempo.reason
    );
}

#[test]
fn running_when_every_run_day_is_next_to_the_long_run_the_rest_is_easy() {
    let settings = vec![choices("run_days", &["mon", "sat", "sun"])];
    let proposals = plan(&ctx_on("2026-10-19", 480, last_week(), settings));
    let week = in_week(&proposals, "2026-W43");
    let keys: Vec<_> = week.iter().map(|p| p.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "run:2026-W43:long",
            "run:2026-W43:easy-1",
            "run:2026-W43:easy-2"
        ]
    );
    let total: f64 = week.iter().map(|p| distance(p)).sum();
    assert!((total - 34.1).abs() < 0.001, "{total}");
}
