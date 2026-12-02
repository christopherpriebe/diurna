//! The stat lines: session time this week, the current level and a line per
//! level played.

use super::*;

/// The stats the plugin reports for `c`.
fn stats(c: &Context) -> Vec<Stat> {
    summarize(c)
}

#[test]
fn gd_stats_with_nothing_played() {
    assert_eq!(
        stats(&ctx(vec![])),
        [
            Stat::new("GD sessions, this month", "0m"),
            Stat::new("Current level", "none yet"),
        ]
    );
}

#[test]
fn gd_stats_show_session_time_done_against_planned_in_the_view() {
    let items = vec![
        played_for("a", "2026-10-19", "Bloodbath: 0-30", 50),
        session("b", "2026-10-21", "Bloodbath"),
        // Last week does not count.
        bloodbath("old", "2026-10-15", 20.0),
    ];
    let c = ctx(items);
    // Played 50 minutes of 45 + 45 planned.
    let week = GeometryDash::summarize(&c, &View::week_of(c.today));
    assert_eq!(value_of(&week, "GD sessions, this week"), "50m of 1h 30m");
    // The month holds last week's session too.
    assert_eq!(
        value_of(&stats(&c), "GD sessions, this month"),
        "1h 35m of 2h 15m"
    );
}

#[test]
fn gd_stats_level_line_has_best_from_zero_longest_run_completions_and_time() {
    let items = vec![
        played_for("a", "2026-10-15", "Bloodbath: 0-52, 34-100", 40),
        played_for("b", "2026-10-17", "Bloodbath: 0-30, 0-100", 30),
    ];
    assert_eq!(
        value_of(&stats(&ctx(items)), "Level: Bloodbath"),
        "best from 0 100%, longest run 100% (0\u{2013}100%), completed once, 1h 10m played"
    );
}

#[test]
fn gd_stats_best_from_zero_ignores_runs_that_start_later() {
    let items = vec![played("a", "2026-10-15", "Bloodbath: 0-40, 30-95")];
    let value = value_of(&stats(&ctx(items)), "Level: Bloodbath");
    assert!(
        value.starts_with("best from 0 40%, longest run 65% (30\u{2013}95%)"),
        "{value}"
    );
    assert!(value.contains("not completed"), "{value}");
}

#[test]
fn gd_stats_a_level_with_only_later_starts_has_no_best_yet() {
    let items = vec![played("a", "2026-10-15", "Bloodbath: 30-60")];
    let value = value_of(&stats(&ctx(items)), "Level: Bloodbath");
    assert!(
        value.starts_with("no run from 0% yet, longest run 30%"),
        "{value}"
    );
}

#[test]
fn gd_stats_count_every_completion() {
    let items = vec![played("a", "2026-10-15", "Bloodbath: 0-100, 0-100, 0-100")];
    let value = value_of(&stats(&ctx(items)), "Level: Bloodbath");
    assert!(value.contains("completed 3 times"), "{value}");
}

#[test]
fn gd_stats_time_shares_split_a_session_between_levels() {
    let items = vec![
        played_for(
            "a",
            "2026-10-15",
            "Bloodbath (40m): 0-52; Sonic Wave (20m): 0-12",
            60,
        ),
        played_for("b", "2026-10-17", "Bloodbath (25m): 0-55", 30),
    ];
    let s = stats(&ctx(items));
    assert!(value_of(&s, "Level: Bloodbath").ends_with("1h 5m played"));
    assert!(value_of(&s, "Level: Sonic Wave").ends_with("20m played"));
}

#[test]
fn gd_stats_a_lone_level_has_the_whole_session_time() {
    let items = vec![played_for("a", "2026-10-15", "Bloodbath: 0-52", 55)];
    assert!(value_of(&stats(&ctx(items)), "Level: Bloodbath").ends_with("55m played"));
}

#[test]
fn gd_stats_shared_time_without_shares_says_so() {
    let items = vec![
        played_for("a", "2026-10-15", "Bloodbath: 0-52; Sonic Wave: 0-12", 60),
        played_for(
            "b",
            "2026-10-17",
            "Bloodbath (25m): 0-55; Sonic Wave: 0-30",
            30,
        ),
    ];
    let s = stats(&ctx(items));
    // Bloodbath: a share on one session, the other shared.
    assert!(
        value_of(&s, "Level: Bloodbath").ends_with("25m played, 1 shared session"),
        "{s:?}"
    );
    assert!(
        value_of(&s, "Level: Sonic Wave").ends_with("time shared with other levels"),
        "{s:?}"
    );
}

#[test]
fn gd_stats_a_lone_level_without_an_actual_span_has_time_not_logged() {
    let mut item = played("a", "2026-10-15", "Bloodbath: 0-52");
    item.actual = None;
    assert!(value_of(&stats(&ctx(vec![item])), "Level: Bloodbath").ends_with("time not logged"));
    // Mixed with a logged session: the two are told apart.
    let mut open = played("b", "2026-10-14", "Bloodbath: 0-40");
    open.actual = None;
    let logged = played_for("c", "2026-10-15", "Bloodbath: 0-52", 30);
    let value = value_of(&stats(&ctx(vec![open, logged])), "Level: Bloodbath");
    assert!(
        value.ends_with("30m played, 1 session without logged time"),
        "{value}"
    );
}

#[test]
fn gd_stats_survive_absurd_time_shares() {
    // Shares add up without overflowing.
    let huge = "Bloodbath (1440m): 0-2; Bloodbath (1440m): 0-3";
    let value = value_of(
        &stats(&ctx(vec![played("a", "2026-10-15", huge)])),
        "Level: Bloodbath",
    );
    assert!(
        value.ends_with("2d played") || value.contains("48h played"),
        "{value}"
    );
    let many = "Bloodbath (1440m): 0-1; ".repeat(100);
    let value = value_of(
        &stats(&ctx(vec![played("b", "2026-10-16", &many)])),
        "Level: Bloodbath",
    );
    assert!(value.contains("played"), "{value}");
}

#[test]
fn gd_stats_levels_are_most_recent_first_and_capped_at_three() {
    let items = vec![
        played("a", "2026-10-01", "Alpha: 0-10"),
        played("b", "2026-10-03", "Bravo: 0-10"),
        played("c", "2026-10-05", "Charlie: 0-10"),
        played("d", "2026-10-07", "Delta: 0-10"),
    ];
    let s = stats(&ctx(items));
    let labels: Vec<_> = s.iter().map(|x| x.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "GD sessions, this month",
            "Current level",
            "Level: Delta",
            "Level: Charlie",
            "Level: Bravo",
        ]
    );
}

#[test]
fn gd_stats_current_level_line() {
    let items = progressing();
    assert_eq!(
        value_of(&stats(&ctx(items.clone())), "Current level"),
        "Bloodbath, best run 52%"
    );
    // A setting names a level that has not been played.
    assert_eq!(
        value_of(
            &stats(&ctx_with(items.clone(), vec![current_level("Sonic Wave")])),
            "Current level"
        ),
        "Sonic Wave, nothing played yet"
    );
    let mut won = items;
    won.push(played("w", "2026-10-17", "Bloodbath: 0-100"));
    assert_eq!(
        value_of(&stats(&ctx(won)), "Current level"),
        "Bloodbath, completed (nothing is planned for it)"
    );
}

#[test]
fn gd_stats_a_session_without_runs_is_time_on_its_planned_level() {
    let mut s = session("p", "2026-10-15", "Bloodbath");
    s.actual = Some(Span::new(1020, 1080));
    let stats = stats(&ctx(vec![s]));
    assert_eq!(
        value_of(&stats, "Level: Bloodbath"),
        "no run from 0% yet, not completed, 1h played"
    );
}

#[test]
fn gd_stats_stay_within_the_hosts_limits() {
    let items: Vec<_> = (0..40)
        .map(|i| played(&format!("s{i}"), "2026-10-15", &format!("Level {i}: 0-{i}")))
        .collect();
    let s = stats(&ctx(items));
    assert!(s.len() <= 2 + crate::stats::MAX_LEVELS);
    assert!(s
        .iter()
        .all(|x| x.value.len() < 4096 && x.label.len() < 4096));
}
