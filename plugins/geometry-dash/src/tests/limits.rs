//! The host's output limits (4096 bytes per string): a level name as long as
//! a text field allows must not push any output over them.

use super::*;

/// A level name of about 4 KB, with multi-byte characters.
fn huge_name() -> String {
    format!("{}\u{e9}", "Level \u{e9}".repeat(580))
}

/// Five stalled sessions on the huge level, the latest today-ish, so that the
/// planner proposes a longer week with a focus.
fn huge_calendar() -> Context {
    let name = huge_name();
    let dates = [
        "2026-10-01",
        "2026-10-03",
        "2026-10-06",
        "2026-10-08",
        "2026-10-10",
    ];
    let best = [52.0, 50.0, 51.0, 52.0, 49.0];
    let items: Vec<Item> = dates
        .iter()
        .zip(best)
        .enumerate()
        .map(|(i, (date, best))| played(&format!("s{i}"), date, &format!("huge: 0-{best}")))
        .collect();
    with_levels(
        ctx_with(items, vec![current_level("huge")]),
        &[("huge", &name, None)],
    )
}

#[test]
fn gd_a_4_kb_level_name_keeps_the_stats_within_the_host_limits() {
    let stats = summarize(&huge_calendar());
    diurna_host::validate::stats(&stats).expect("the host accepts the stats");
    let level = stats
        .iter()
        .find(|s| s.label.starts_with("Level: "))
        .expect("a level line");
    assert!(level.label.chars().count() < 80, "{}", level.label);
    assert!(level.label.ends_with('\u{2026}'), "{}", level.label);
}

#[test]
fn gd_a_4_kb_level_name_keeps_the_proposals_within_the_host_limits() {
    let calendar = huge_calendar();
    let proposals = plan(&calendar);
    assert!(!proposals.is_empty());
    diurna_host::validate::proposals(&GeometryDash::manifest(), &proposals)
        .expect("the host accepts the proposals");
    for p in &proposals {
        assert!(p.title.len() < 300, "{}", p.title);
        assert!(p.reason.len() < 600, "{}", p.reason);
    }
    assert!(
        proposals.iter().any(|p| p.title.contains('\u{2026}')),
        "{proposals:?}"
    );
}

#[test]
fn gd_a_4_kb_level_name_keeps_the_warnings_within_the_host_limits() {
    host_accepts(&huge_calendar());
}

#[test]
fn gd_a_planned_level_name_is_cut_too() {
    let mut item = session("p", "2026-10-20", "huge");
    item.actual = Some(Span::new(1020, 1065));
    let calendar = with_levels(ctx(vec![item]), &[("huge", &huge_name(), None)]);
    let stats = summarize(&calendar);
    diurna_host::validate::stats(&stats).expect("the host accepts the stats");
}

#[test]
fn gd_names_up_to_sixty_characters_are_kept_whole() {
    let name = "N".repeat(60);
    let stats = summarize(&ctx(vec![played(
        "a",
        "2026-10-20",
        &format!("{name}: 0-30"),
    )]));
    assert!(
        stats.iter().any(|s| s.label == format!("Level: {name}")),
        "{stats:?}"
    );
}

/// Five stalled sessions on the huge level, logged as rows, and a second
/// level of the same name.
fn huge_rows_calendar() -> Context {
    let name = huge_name();
    let best = [52.0, 50.0, 51.0, 52.0, 49.0];
    let dates = [
        "2026-10-01",
        "2026-10-03",
        "2026-10-06",
        "2026-10-08",
        "2026-10-10",
    ];
    let mut items: Vec<Item> = dates
        .iter()
        .zip(best)
        .enumerate()
        .map(|(i, (date, best))| {
            played_rows(&format!("s{i}"), date, 45, &[("k7", 0.0, best, None)])
        })
        .collect();
    // Another level of the same name, so the labels carry the ID.
    items.push(played_rows(
        "other",
        "2026-10-12",
        45,
        &[("k8", 0.0, 10.0, None)],
    ));
    with_levels(
        ctx_with(items, vec![current_level("k7")]),
        &[("k7", &name, Some(7)), ("k8", &name, Some(8))],
    )
}

#[test]
fn gd_a_4_kb_level_name_in_a_row_keeps_the_output_within_the_host_limits() {
    let calendar = huge_rows_calendar();
    let stats = summarize(&calendar);
    diurna_host::validate::stats(&stats).expect("the host accepts the stats");
    let level = stats
        .iter()
        .find(|s| s.label.starts_with("Level: "))
        .expect("a level line");
    assert!(level.label.chars().count() < 90, "{}", level.label);
    assert!(level.label.contains(" #"), "{}", level.label);
    let proposals = plan(&calendar);
    assert!(!proposals.is_empty());
    diurna_host::validate::proposals(&GeometryDash::manifest(), &proposals)
        .expect("the host accepts the proposals");
    assert!(proposals.iter().all(|p| p.title.len() < 300));
    assert_eq!(
        plan_field(&proposals[0], "level"),
        Some(&FieldValue::Ref("k7".into()))
    );
    host_accepts(&calendar);
}
