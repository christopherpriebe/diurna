//! The stat lines: session time this week, hardest sends, grade pyramids and
//! open projects per discipline.

use super::*;

/// The stats the plugin reports for `c`, over the week of its `today`.
fn stats(c: &Context) -> Vec<Stat> {
    stats_in(c, &View::week_of(c.today))
}

/// Three played sessions (two last week) and one planned later this week.
/// Today is Thursday 2026-10-22.
///
/// - Sat 10-10: V3, V4 x2 sent, V5 project
/// - Tue 10-13: V4, V5, 6a sent, 6b+ project
/// - Tue 10-20 (this week): V4 x2, 6b sent, V5 project
fn history() -> Vec<Item> {
    vec![
        played("a", "2026-10-10", "V3 sent, V4 sent x2, V5 project"),
        played("b", "2026-10-13", "V4 sent, V5 sent, 6a sent, 6b+ project"),
        played("c", "2026-10-20", "V4 sent x2, V5 project, 6b sent"),
        session("d", "2026-10-24"),
    ]
}

#[test]
fn climb_stats_with_nothing_logged() {
    assert_eq!(
        stats(&ctx(vec![])),
        [
            Stat::new("Climbing sessions, this week", "0m"),
            Stat::new("Hardest send", "no sends logged yet"),
        ]
    );
}

#[test]
fn climb_stats_show_time_done_against_planned_this_week() {
    let items = vec![
        played_for("a", "2026-10-20", "V3 sent", 75),
        session("b", "2026-10-24"),
        // Last week does not count.
        played("old", "2026-10-15", "V3 sent"),
    ];
    // 75 minutes done of 90 + 90 planned.
    assert_eq!(
        value_of(&stats(&ctx(items)), "Climbing sessions, this week"),
        "1h 15m of 3h"
    );
}

#[test]
fn climb_stats_time_is_the_actual_alone_when_nothing_is_planned() {
    // A planned span of zero minutes does not make a plan.
    let mut item = played_for("a", "2026-10-20", "V3 sent", 60);
    item.planned = Span::new(1020, 1020);
    assert_eq!(
        value_of(&stats(&ctx(vec![item])), "Climbing sessions, this week"),
        "1h"
    );
}

#[test]
fn climb_stats_report_each_discipline_in_the_default_scales() {
    assert_eq!(
        stats(&ctx(history())),
        [
            Stat::new("Climbing sessions, this week", "1h 30m of 3h"),
            Stat::new("Hardest boulder send", "V4 this week, V5 in 90 days"),
            Stat::new(
                "Boulder pyramid (90 days)",
                "V5 \u{2587} 1 \u{b7} V4 \u{2587}\u{2587}\u{2587}\u{2587}\u{2587} 5 \u{b7} V3 \u{2587} 1"
            ),
            Stat::new("Boulder projects", "V5 in 1 session"),
            Stat::new("Hardest route send", "6b this week, 6b in 90 days"),
            Stat::new("Route pyramid (90 days)", "6b \u{2587} 1 \u{b7} 6a \u{2587} 1"),
            Stat::new("Route projects", "6b+ in 1 session"),
        ]
    );
}

#[test]
fn climb_stats_use_the_preferred_scales() {
    let calendar = ctx_with(
        history(),
        vec![
            choice("boulder_scale", "Font"),
            choice("route_scale", "YDS"),
        ],
    );
    let stats = stats(&calendar);
    assert_eq!(
        value_of(&stats, "Hardest boulder send"),
        "6B/6B+ this week, 6C/6C+ in 90 days"
    );
    assert_eq!(
        value_of(&stats, "Boulder pyramid (90 days)"),
        "6C/6C+ \u{2587} 1 \u{b7} 6B/6B+ \u{2587}\u{2587}\u{2587}\u{2587}\u{2587} 5 \u{b7} 6A/6A+ \u{2587} 1"
    );
    assert_eq!(value_of(&stats, "Boulder projects"), "6C/6C+ in 1 session");
    assert_eq!(
        value_of(&stats, "Hardest route send"),
        "5.10c this week, 5.10c in 90 days"
    );
    assert_eq!(
        value_of(&stats, "Route pyramid (90 days)"),
        "5.10c \u{2587} 1 \u{b7} 5.10a \u{2587} 1"
    );
    assert_eq!(
        value_of(&stats, "Route projects"),
        "5.10d/5.11a in 1 session"
    );
}

#[test]
fn climb_grades_of_different_scales_land_in_the_same_pyramid_row() {
    let items = vec![played(
        "a",
        "2026-10-20",
        "V4 sent, 6B sent, 6B+ sent, 6a sent, 5.10a sent",
    )];
    let stats = stats(&ctx(items));
    assert_eq!(
        value_of(&stats, "Boulder pyramid (90 days)"),
        "V4 \u{2587}\u{2587}\u{2587} 3"
    );
    assert_eq!(
        value_of(&stats, "Route pyramid (90 days)"),
        "6a \u{2587}\u{2587} 2"
    );
}

#[test]
fn climb_the_pyramid_shows_the_top_four_grades_with_sends() {
    let items = vec![played(
        "a",
        "2026-10-20",
        "V1 sent, V2 sent, V3 sent, V4 sent, V5 sent, V6 sent, V8 project",
    )];
    assert_eq!(
        value_of(&stats(&ctx(items)), "Boulder pyramid (90 days)"),
        "V6 \u{2587} 1 \u{b7} V5 \u{2587} 1 \u{b7} V4 \u{2587} 1 \u{b7} V3 \u{2587} 1"
    );
}

#[test]
fn climb_pyramid_bars_have_a_block_per_send_up_to_twelve() {
    let items = vec![played("a", "2026-10-20", "V4 sent x12, V3 sent x5")];
    assert_eq!(
        value_of(&stats(&ctx(items)), "Boulder pyramid (90 days)"),
        format!(
            "V4 {} 12 \u{b7} V3 {} 5",
            "\u{2587}".repeat(12),
            "\u{2587}".repeat(5)
        )
    );
}

#[test]
fn climb_pyramid_bars_scale_to_the_largest_row_above_twelve() {
    // ceil(n * 12 / 40): 12, 6 and 2 (1.5 rounds up) blocks; a lone send in a
    // row of 40 still gets a block. The counts stay exact.
    let items = vec![played(
        "a",
        "2026-10-20",
        "V4 sent x40, V3 sent x20, V2 sent x5, V1 sent",
    )];
    let blocks = |n: usize| "\u{2587}".repeat(n);
    assert_eq!(
        value_of(&stats(&ctx(items)), "Boulder pyramid (90 days)"),
        format!(
            "V4 {} 40 \u{b7} V3 {} 20 \u{b7} V2 {} 5 \u{b7} V1 {} 1",
            blocks(12),
            blocks(6),
            blocks(2),
            blocks(1)
        )
    );
}

#[test]
fn climb_hardest_send_this_week_can_be_none() {
    let items = vec![
        played("a", "2026-10-13", "V5 sent"),
        played("b", "2026-10-20", "V6 project"),
    ];
    assert_eq!(
        value_of(&stats(&ctx(items)), "Hardest boulder send"),
        "none this week, V5 in 90 days"
    );
}

#[test]
fn climb_a_discipline_never_climbed_has_no_lines() {
    let items = vec![played("a", "2026-10-20", "V4 sent")];
    let labels: Vec<_> = stats(&ctx(items)).into_iter().map(|s| s.label).collect();
    assert_eq!(
        labels,
        [
            "Climbing sessions, this week",
            "Hardest boulder send",
            "Boulder pyramid (90 days)"
        ]
    );
}

#[test]
fn climb_a_discipline_with_only_projects_has_no_send_yet() {
    let items = vec![played("a", "2026-10-20", "7a project x3")];
    let stats = stats(&ctx(items));
    assert_eq!(value_of(&stats, "Hardest route send"), "no sends yet");
    assert_eq!(
        value_of(&stats, "Route projects"),
        "7a in 1 session (3 attempts)"
    );
    assert!(stats.iter().all(|s| s.label != "Route pyramid (90 days)"));
}

#[test]
fn climb_projects_stay_open_until_a_send_at_that_grade() {
    let items = vec![
        played("a", "2026-10-06", "V5 project"),
        played("b", "2026-10-08", "V5 project x2"),
        played("c", "2026-10-10", "V4 sent"),
    ];
    // Still open: V5 was projected in two sessions, three attempts.
    assert_eq!(
        value_of(&stats(&ctx(items.clone())), "Boulder projects"),
        "V5 in 2 sessions (3 attempts)"
    );
    // A send at V5 closes them; later projecting opens it again.
    let mut closed = items.clone();
    closed.push(played("d", "2026-10-13", "V5 sent"));
    assert!(stats(&ctx(closed.clone()))
        .iter()
        .all(|s| s.label != "Boulder projects"));
    closed.push(played("e", "2026-10-15", "V5 project; V6 project"));
    assert_eq!(
        value_of(&stats(&ctx(closed)), "Boulder projects"),
        "V6 in 1 session, V5 in 1 session"
    );
}

#[test]
fn climb_a_send_in_the_same_session_closes_the_project() {
    let items = vec![played("a", "2026-10-20", "V5 project, V5 sent")];
    assert!(stats(&ctx(items))
        .iter()
        .all(|s| s.label != "Boulder projects"));
}

#[test]
fn climb_a_send_before_the_project_does_not_close_it() {
    let items = vec![
        played("a", "2026-10-13", "V5 sent"),
        played("b", "2026-10-15", "V5 project"),
    ];
    assert_eq!(
        value_of(&stats(&ctx(items)), "Boulder projects"),
        "V5 in 1 session"
    );
}

#[test]
fn climb_projects_list_at_most_three_grades() {
    let items = vec![played(
        "a",
        "2026-10-20",
        "V3 project, V4 project, V5 project, V6 project",
    )];
    assert_eq!(
        value_of(&stats(&ctx(items)), "Boulder projects"),
        "V6 in 1 session, V5 in 1 session, V4 in 1 session"
    );
}

#[test]
fn climb_unreadable_entries_are_left_out_of_the_stats() {
    let items = vec![played("a", "2026-10-20", "V4 sent; nonsense; V5 sent")];
    assert_eq!(
        value_of(&stats(&ctx(items)), "Hardest boulder send"),
        "V5 this week, V5 in 90 days"
    );
}

#[test]
fn climb_planned_sessions_log_no_sends() {
    let items = vec![targeted("a", "2026-10-24", "V7")];
    assert_eq!(
        value_of(&stats(&ctx(items)), "Hardest send"),
        "no sends logged yet"
    );
}

#[test]
fn climb_stats_stay_within_the_hosts_limits() {
    // An older session projects every grade of both disciplines; a newer one
    // sends the easier half. Counts are the largest, the texts about the
    // largest a field holds.
    let boulders: Vec<String> = (0..=17).map(|n| format!("V{n}")).collect();
    let routes = ["6a", "6a+", "7a", "7b+", "5.12d", "9c"].map(str::to_owned);
    let every: Vec<String> = boulders.iter().cloned().chain(routes).collect();
    let entries = |grades: &[String], word: &str| {
        let mut text = grades
            .iter()
            .map(|g| format!("{g} {word} x99"))
            .collect::<Vec<_>>()
            .join(", ");
        text.truncate(4096);
        text
    };
    let easier: Vec<String> = every
        .iter()
        .filter(|g| !["V9", "V12", "V17", "7b+", "5.12d", "9c"].contains(&g.as_str()))
        .cloned()
        .collect();
    let items = vec![
        played("old", "2026-10-13", &entries(&every, "project")),
        played("new", "2026-10-20", &entries(&easier, "sent")),
    ];
    let stats = stats(&ctx(items));
    assert!(stats.len() <= 7, "{stats:?}");
    assert!(
        stats.iter().any(|s| s.label.starts_with("Route")),
        "{stats:?}"
    );
    assert!(
        stats.iter().any(|s| s.label.ends_with("projects")),
        "{stats:?}"
    );
    diurna_host::validate::stats(&stats).expect("the host accepts the stats");
}

#[test]
fn climbing_history_lines_ignore_sessions_older_than_the_history() {
    // Today is 2026-10-22. The June sessions are 120 days back, outside the 90
    // days the plugin asks for; the host adds them when June is on screen.
    let items = vec![
        played("old", "2026-06-16", "V8 sent, V9 project, 7a sent"),
        played("recent", "2026-10-20", "V4 sent x2, V5 project"),
    ];
    let c = ctx(items);
    let june = View {
        kind: ViewKind::Month,
        start: d("2026-06-01"),
        end: d("2026-06-30"),
    };
    let s = stats_in(&c, &june);
    // The hardest send in the view is June's, the history lines are from the
    // last 90 days only: no V8 in the pyramid, no V9 project, no route lines.
    assert_eq!(
        value_of(&s, "Hardest boulder send"),
        "V8 in Jun 2026, V4 in 90 days"
    );
    assert_eq!(
        value_of(&s, "Boulder pyramid (90 days)"),
        "V4 \u{2587}\u{2587} 2"
    );
    assert_eq!(value_of(&s, "Boulder projects"), "V5 in 1 session");
    assert!(
        s.iter().all(|x| !x.label.starts_with("Hardest route")),
        "{s:?}"
    );
    // The same lines for a view in the history.
    let week = stats_in(&c, &View::week_of(c.today));
    assert_eq!(
        value_of(&week, "Boulder pyramid (90 days)"),
        value_of(&s, "Boulder pyramid (90 days)")
    );
    assert_eq!(
        value_of(&week, "Boulder projects"),
        value_of(&s, "Boulder projects")
    );
}
