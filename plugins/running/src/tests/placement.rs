//! Placing runs in free time, on run days, and moving them when a day is full.

use super::*;

#[test]
fn running_places_runs_on_the_run_days() {
    let proposals = plan(&ctx(last_week()));
    let day = |key: &str| {
        proposals
            .iter()
            .find(|p| p.key == key)
            .map(|p| p.date.to_string())
            .expect(key)
    };
    // Default run days: Tue, Thu, Sun; the long run on Sunday.
    assert_eq!(day("run:2026-W43:long"), "2026-10-25");
    assert_eq!(day("run:2026-W43:tempo"), "2026-10-20");
    assert_eq!(day("run:2026-W43:easy-1"), "2026-10-22");
}

#[test]
fn running_run_and_long_run_day_settings_choose_the_days() {
    let settings = vec![
        choices("run_days", &["wed", "sat"]),
        Field::new("long_run_day", FieldValue::Choice("sat".into())),
    ];
    let proposals = plan(&ctx_on("2026-10-19", 480, last_week(), settings));
    let week = in_week(&proposals, "2026-W43");
    let dates: Vec<_> = week
        .iter()
        .map(|p| (p.key.as_str(), p.date.to_string()))
        .collect();
    assert!(
        dates.contains(&("run:2026-W43:long", "2026-10-24".to_owned())),
        "{dates:?}"
    );
    assert!(dates.iter().any(|(_, d)| d == "2026-10-21"), "{dates:?}");
    assert_eq!(dates.len(), 2, "{dates:?}");
}

#[test]
fn running_runs_start_in_the_first_free_slot_that_fits_the_occupied_length() {
    // Thursday: a meeting 06:00-09:00 and one 10:00-10:30 leaves 09:00-10:00
    // (too short for 71 + 15 minutes) and then 10:30.
    let mut items = last_week();
    items.push(event("m1", "2026-10-22", 360, 540));
    items.push(event("m2", "2026-10-22", 600, 630));
    let proposals = plan(&ctx(items));
    let easy = proposals
        .iter()
        .find(|p| p.key == "run:2026-W43:easy-1")
        .expect("easy");
    assert_eq!(easy.date, d("2026-10-22"));
    // 10:30 occupied start, 10 minutes of warm-up.
    assert_eq!(easy.planned, Span::new(630 + 10, 630 + 10 + 71));
}

#[test]
fn running_avoids_planned_sleep() {
    // The night before Thursday ends at 09:00.
    let mut items = last_week();
    items.push(night("2026-10-21", 1500, 1980));
    let proposals = plan(&ctx(items));
    let easy = proposals
        .iter()
        .find(|p| p.key == "run:2026-W43:easy-1")
        .expect("easy");
    assert_eq!(easy.planned.start, 540 + 10);
}

#[test]
fn running_starts_at_six_in_the_morning_when_nothing_is_in_the_way() {
    let proposals = plan(&ctx(last_week()));
    let easy = proposals
        .iter()
        .find(|p| p.key == "run:2026-W43:easy-1")
        .expect("easy");
    assert_eq!(easy.planned.start, 360 + 10);
}

#[test]
fn running_today_only_gets_a_slot_after_now() {
    // Thursday 10:02: the run's occupied time starts at 10:05.
    let c = ctx_on("2026-10-22", 602, last_week(), vec![]);
    let proposals = plan(&c);
    let easy = proposals
        .iter()
        .find(|p| p.key == "run:2026-W43:easy-1")
        .expect("easy");
    assert_eq!(easy.date, d("2026-10-22"));
    assert_eq!(easy.planned.start, 605 + 10);
}

#[test]
fn running_past_run_days_get_no_proposal() {
    // Wednesday: Tuesday's tempo run is behind us.
    let c = ctx_on("2026-10-21", 480, last_week(), vec![]);
    let proposals = plan(&c);
    let keys: Vec<_> = in_week(&proposals, "2026-W43")
        .iter()
        .map(|p| p.key.clone())
        .collect();
    assert_eq!(keys, ["run:2026-W43:long", "run:2026-W43:easy-1"]);
}

#[test]
fn running_moves_a_run_to_the_nearest_free_day_when_its_day_is_full() {
    let mut items = last_week();
    items.push(event("busy", "2026-10-22", 360, 1260));
    let proposals = plan(&ctx(items));
    let easy = proposals
        .iter()
        .find(|p| p.key == "run:2026-W43:easy-1")
        .expect("easy");
    // Wednesday and Friday are both one day away; the earlier one wins.
    assert_eq!(easy.date, d("2026-10-21"));
    assert!(
        easy.reason.ends_with("+10%. Moved from Thu: no room."),
        "{}",
        easy.reason
    );
}

#[test]
fn running_leaves_a_run_out_when_no_day_has_room() {
    let mut items = last_week();
    for (i, day) in ["19", "20", "21", "22", "23", "24", "25"]
        .iter()
        .enumerate()
    {
        items.push(event(
            &format!("b{i}"),
            &format!("2026-10-{day}"),
            360,
            1260,
        ));
    }
    let proposals = plan(&ctx(items));
    assert!(in_week(&proposals, "2026-W43").is_empty());
}

#[test]
fn running_does_not_plan_past_the_horizon() {
    let mut c = ctx(last_week());
    c.horizon_end = d("2026-10-22");
    let proposals = plan(&c);
    assert!(proposals.iter().all(|p| p.date <= d("2026-10-22")));
    assert!(!proposals.is_empty());
}
