//! The `climbs` field as rows: the write check and the stats that read them.

use super::*;

/// The owner of the `climbs` field.
fn climbs_owner() -> Owner {
    Owner::ItemType("climbing/session".into())
}

#[test]
fn climbing_validator_rejects_v99_row() {
    let field = Field::new(
        "climbs",
        FieldValue::Rows(vec![
            climb_row(("V4", "sent", Some(2))),
            climb_row(("V99", "sent", None)),
            climb_row(("6A", "project", None)),
            climb_row(("6c", "sent", None)),
            climb_row(("7", "sent", None)),
        ]),
    );
    let problems = Climbing::validate(&climbs_owner(), &field);
    let at: Vec<_> = problems
        .iter()
        .map(|p| (p.row, p.column.as_deref()))
        .collect();
    // V99 (row 1) and 7 (row 4, a grade needs a letter) are refused, each under
    // its Grade cell; 6A (Font) and 6c (French) are fine.
    assert_eq!(at, [(Some(1), Some("grade")), (Some(4), Some("grade"))]);
    assert!(
        problems[0].message.contains("above V17"),
        "{}",
        problems[0].message
    );
    assert!(
        problems[1].message.contains("needs a letter")
            || problems[1].message.contains("not a grade"),
        "{}",
        problems[1].message
    );
    diurna_host::validate::problems(&problems).expect("the host accepts the problems");
}

#[test]
fn climbing_validator_leaves_other_values_alone() {
    let good = Field::new(
        "climbs",
        FieldValue::Rows(vec![climb_row(("V4", "sent", None))]),
    );
    assert!(Climbing::validate(&climbs_owner(), &good).is_empty());
    let bad = Field::new(
        "climbs",
        FieldValue::Rows(vec![climb_row(("V99", "sent", None))]),
    );
    assert!(Climbing::validate(&Owner::Setting, &bad).is_empty());
    let target = Field::new("target", FieldValue::Text("V99".into()));
    assert!(Climbing::validate(&climbs_owner(), &target).is_empty());
}

#[test]
fn climbing_the_field_check_requires_a_grade_and_a_status() {
    let def = crate::rows::def();
    let check = |row: Row| def.check(&FieldValue::Rows(vec![row]));
    assert!(check(climb_row(("V4", "sent", Some(3)))).is_ok());
    assert!(check(Row::new().cell("status", CellValue::Choice("sent".into()))).is_err());
    assert!(check(Row::new().cell("grade", CellValue::Text("V4".into()))).is_err());
    assert!(check(climb_row(("V4", "flash", None))).is_err());
    assert!(check(climb_row(("V4", "sent", Some(0)))).is_err());
    assert!(check(climb_row(("V4", "sent", Some(100)))).is_err());
}

#[test]
fn climbing_a_count_repeats_a_row_and_an_empty_one_is_once() {
    let item = played_rows(
        "a",
        "2026-10-20",
        60,
        &[
            ("V4", "sent", Some(3)),
            ("V4", "sent", None),
            ("V5", "project", Some(2)),
        ],
    );
    let s = stats_in(&ctx(vec![item]), &View::week_of(d("2026-10-22")));
    assert_eq!(
        value_of(&s, "Boulder pyramid (90 days)"),
        "V4 \u{2587}\u{2587}\u{2587}\u{2587} 4"
    );
    assert_eq!(
        value_of(&s, "Boulder projects"),
        "V5 in 1 session (2 attempts)"
    );
}

#[test]
fn climbing_a_row_the_plugin_cannot_read_is_reported_and_skipped() {
    let item = played_rows(
        "a",
        "2026-10-20",
        60,
        &[("V4", "sent", None), ("V99", "sent", None)],
    );
    let warnings = host_accepts(&ctx(vec![item.clone()]));
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    // The message names the row and the warning points at it.
    assert_eq!(warnings[0].field, Some(FieldRef::row("climbs", 1)));
    assert!(
        warnings[0]
            .message
            .starts_with("Couldn't read climbs row 2:"),
        "{}",
        warnings[0].message
    );
    let s = stats_in(&ctx(vec![item]), &View::week_of(d("2026-10-22")));
    assert_eq!(value_of(&s, "Boulder pyramid (90 days)"), "V4 \u{2587} 1");
}

#[test]
fn climbing_stats_follow_view() {
    let items = vec![
        played_rows(
            "a",
            "2026-10-13",
            60,
            &[("V5", "sent", None), ("6c", "sent", None)],
        ),
        played_rows("b", "2026-10-20", 80, &[("V4", "sent", Some(2))]),
        session("c", "2026-10-24"),
    ];
    let c = ctx(items);
    let get = |v: &View, label: &str| stats_in(&c, v).into_iter().find(|s| s.label == label);

    // This week (Mon 19 to Sun 25): 80m of 90 + 90 planned, hardest V4 here
    // and V5 in 90 days.
    let week = View::week_of(c.today);
    assert_eq!(
        get(&week, "Climbing sessions, this week").map(|s| s.value),
        Some("1h 20m of 3h".to_owned())
    );
    assert_eq!(
        get(&week, "Hardest boulder send").map(|s| s.value),
        Some("V4 this week, V5 in 90 days".to_owned())
    );
    assert_eq!(
        get(&week, "Hardest route send").map(|s| s.value),
        Some("none this week, 6c in 90 days".to_owned())
    );

    // The week before.
    let last = View::week_of(d("2026-10-13"));
    assert_eq!(
        get(&last, "Climbing sessions, in the week of 12 Oct").map(|s| s.value),
        Some("1h of 1h 30m".to_owned())
    );
    assert_eq!(
        get(&last, "Hardest boulder send").map(|s| s.value),
        Some("V5 in the week of 12 Oct, V5 in 90 days".to_owned())
    );

    // One day.
    let day = View {
        kind: ViewKind::Day,
        start: d("2026-10-20"),
        end: d("2026-10-20"),
    };
    assert_eq!(
        get(&day, "Climbing sessions, on Tue 20 Oct").map(|s| s.value),
        Some("1h 20m of 1h 30m".to_owned())
    );

    // The history lines do not depend on the view.
    assert_eq!(
        get(&week, "Boulder pyramid (90 days)"),
        get(&last, "Boulder pyramid (90 days)")
    );
}
