//! The rules: unreadable rows and entries, climbing days in a row, and hard sessions
//! too close together. Warnings attach to the later session.

use super::*;

/// The messages of the warnings for item `id`.
fn messages(warnings: &[Warning], id: &str) -> Vec<String> {
    warnings
        .iter()
        .filter(|w| w.item_id() == Some(id))
        .map(|w| w.message.clone())
        .collect()
}

#[test]
fn climb_warns_about_every_climbs_entry_that_cannot_be_read() {
    let items = vec![played("a", "2026-10-20", "V4 sent; V99 sent; 6b+ sentt")];
    let warnings = host_check(&ctx(items));
    assert_eq!(
        warnings,
        [Warning::item(
            "a",
            Severity::Warn,
            "Couldn't read climbs row 2: \"V99\" is above V17, the top of the V-scale. 1 more row can't be read."
        )
        .at(FieldRef::row("climbs", 1))]
    );
}

#[test]
fn climb_more_unreadable_entries_are_counted() {
    let items = vec![played("a", "2026-10-20", "V4 sent; oops; oops; oops")];
    assert_eq!(
        messages(&host_check(&ctx(items)), "a"),
        ["Couldn't read climbs row 2: \"oops\" is not a grade (V0, 6A or 7B+ for boulders; 6b+ or 5.11a for routes). 2 more rows can't be read."]
    );
}

#[test]
fn climb_climbs_and_target_each_get_their_own_warning() {
    let mut item = targeted("a", "2026-10-24", "nope");
    item.data[0].actual.push(Field::new(
        "climbs",
        FieldValue::Rows(shorthand_rows("oops")),
    ));
    let warnings = host_check(&ctx(vec![item]));
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert!(warnings[0]
        .message
        .starts_with("Couldn't read climbs row 1"));
    assert!(warnings[1]
        .message
        .starts_with("Couldn't read target entry 1"));
}

#[test]
fn climb_a_maximal_field_of_bad_entries_gives_one_warning_the_host_accepts() {
    // 4096 bytes of "x," are 2048 unreadable entries, in both fields.
    let text = "x,".repeat(2048);
    assert_eq!(text.len(), 4096);
    let mut item = played("s", "2026-10-20", &text);
    item.data[0]
        .plan
        .push(Field::new("target", FieldValue::Text(text)));
    let warnings = host_accepts(&ctx(vec![item]));
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    let ends: Vec<_> = warnings
        .iter()
        .map(|w| w.message.ends_with(" 2047 more rows can't be read."))
        .collect();
    assert_eq!(ends.iter().filter(|e| **e).count(), 1, "{warnings:?}");
    assert!(
        warnings
            .iter()
            .any(|w| w.message.ends_with(" 2047 more entries can't be read.")),
        "{warnings:?}"
    );
}

#[test]
fn climb_a_long_entry_is_quoted_cut_on_a_character_boundary() {
    // 2000 two-byte characters in one entry.
    let text = "\u{e9}".repeat(2000);
    let warnings = host_accepts(&ctx(vec![played("s", "2026-10-20", &text)]));
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    let message = &warnings[0].message;
    assert!(message.len() < 200, "{} bytes", message.len());
    assert!(
        message.contains(&format!("\"{}\u{2026}\"", "\u{e9}".repeat(40))),
        "{message}"
    );
}

#[test]
fn climb_warns_about_a_target_that_cannot_be_read() {
    let items = vec![targeted("t", "2026-10-24", "V5, oops")];
    assert_eq!(
        host_check(&ctx(items)),
        [Warning::item(
            "t",
            Severity::Warn,
            "Couldn't read target entry 2: \"oops\" is not a grade (V0, 6A or 7B+ for boulders; 6b+ or 5.11a for routes)."
        )]
    );
}

#[test]
fn climb_readable_sessions_and_other_types_get_no_warnings() {
    let mut other = played("o", "2026-10-20", "nonsense");
    other.type_id = "running/run".into();
    let items = vec![played("a", "2026-10-20", "V4 sent, 6b+ project"), other];
    assert!(host_check(&ctx(items)).is_empty());
}

// --- days in a row -------------------------------------------------------

#[test]
fn climb_warns_on_the_third_climbing_day_in_a_row() {
    // Tue and Wed played, Thu (today) planned.
    let items = vec![
        played("tue", "2026-10-20", "V3 sent"),
        played("wed", "2026-10-21", "V3 sent"),
        session("thu", "2026-10-22"),
    ];
    let warnings = host_check(&ctx(items));
    assert_eq!(
        messages(&warnings, "thu"),
        ["Climbing day 3 in a row (limit 2): a rest day lets skin and tendons recover."]
    );
    // Days that are over are left alone.
    assert_eq!(warnings.len(), 1, "{warnings:?}");
}

#[test]
fn climb_two_days_in_a_row_are_fine_by_default() {
    let items = vec![
        played("wed", "2026-10-21", "V3 sent"),
        session("thu", "2026-10-22"),
    ];
    assert!(host_check(&ctx(items)).is_empty());
}

#[test]
fn climb_a_planned_session_that_never_happened_breaks_the_row() {
    let items = vec![
        session("tue", "2026-10-20"), // never played
        played("wed", "2026-10-21", "V3 sent"),
        session("thu", "2026-10-22"),
    ];
    assert!(host_check(&ctx(items)).is_empty());
}

#[test]
fn climb_the_row_counts_days_before_the_visible_window() {
    // Today is Monday; Saturday and Sunday are in last week, which the Week
    // view does not show but the plugin's history request brings along.
    let calendar = ctx_on(
        "2026-10-19",
        vec![
            played("sat", "2026-10-17", "V3 sent"),
            played("sun", "2026-10-18", "V3 sent"),
            session("mon", "2026-10-19"),
        ],
        vec![],
    );
    let warnings = host_check(&calendar);
    assert_eq!(
        messages(&warnings, "mon"),
        ["Climbing day 3 in a row (limit 2): a rest day lets skin and tendons recover."]
    );
}

#[test]
fn climb_the_limit_is_a_setting() {
    let items = vec![
        played("tue", "2026-10-20", "V3 sent"),
        played("wed", "2026-10-21", "V3 sent"),
        session("thu", "2026-10-22"),
        session("fri", "2026-10-23"),
    ];
    let calendar = ctx_with(items, vec![num("max_consecutive_days", 3.0)]);
    let warnings = host_check(&calendar);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(
        messages(&warnings, "fri"),
        ["Climbing day 4 in a row (limit 3): a rest day lets skin and tendons recover."]
    );
}

#[test]
fn climb_two_sessions_on_one_day_are_one_day_and_the_first_gets_the_warning() {
    let mut late = session("thu-late", "2026-10-22");
    late.planned = Span::new(1200, 1260);
    let items = vec![
        played("tue", "2026-10-20", "V3 sent"),
        played("wed", "2026-10-21", "V3 sent"),
        late,
        session("thu", "2026-10-22"),
    ];
    let warnings = host_check(&ctx(items));
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(warnings[0].item_id(), Some("thu"));
}

// --- hard sessions -------------------------------------------------------

/// The message a hard session after another gets.
fn too_soon(what: &str, hours: i32, earlier: &str, earlier_what: &str, rest: i32) -> String {
    format!(
        "Hard session ({what}), {hours} h after the last one ({earlier}, {earlier_what}): leave at least {rest} h between hard sessions."
    )
}

#[test]
fn climb_warns_on_a_hard_session_within_the_rest_window_of_another() {
    // Tue 17:00-18:30 V5 sent; Thu 17:00 targets V5: 46 h 30 min later.
    let items = vec![
        played("tue", "2026-10-20", "V3 sent, V5 sent"),
        targeted("thu", "2026-10-22", "V5"),
    ];
    let warnings = host_check(&ctx(items));
    assert_eq!(
        warnings,
        [Warning::item(
            "thu",
            Severity::Warn,
            too_soon("target V5", 46, "2026-10-20", "V5 sent", 48)
        )]
    );
}

#[test]
fn climb_enough_rest_means_no_warning() {
    let items = vec![
        played("tue", "2026-10-20", "V5 sent"),
        targeted("fri", "2026-10-23", "V5"),
    ];
    assert!(host_check(&ctx(items)).is_empty());
}

#[test]
fn climb_the_rest_window_is_a_setting_and_zero_turns_it_off() {
    let items = vec![
        played("tue", "2026-10-20", "V5 sent"),
        targeted("fri", "2026-10-23", "V5"),
    ];
    let strict = host_check(&ctx_with(items.clone(), vec![num("rest_hours", 72.0)]));
    assert_eq!(
        messages(&strict, "fri"),
        [too_soon("target V5", 70, "2026-10-20", "V5 sent", 72)]
    );
    let off = ctx_with(
        vec![
            played("tue", "2026-10-20", "V5 sent"),
            targeted("thu", "2026-10-22", "V5"),
        ],
        vec![num("rest_hours", 0.0)],
    );
    assert!(host_check(&off).is_empty());
}

#[test]
fn climb_an_easy_session_in_between_is_not_hard_and_changes_nothing() {
    let items = vec![
        played("tue", "2026-10-20", "V5 sent"),
        played("wed", "2026-10-21", "V2 sent, V3 sent"),
        targeted("thu", "2026-10-22", "V5"),
    ];
    let warnings = host_check(&ctx(items));
    // Wed is easy: V3 is two grades under the hardest send. Thu still warns,
    // against Tue; it is also the third day in a row, so Thu warns twice.
    assert_eq!(
        messages(&warnings, "thu"),
        [
            "Climbing day 3 in a row (limit 2): a rest day lets skin and tendons recover."
                .to_owned(),
            too_soon("target V5", 46, "2026-10-20", "V5 sent", 48)
        ]
    );
    assert!(messages(&warnings, "wed").is_empty());
}

#[test]
fn climb_a_project_within_one_grade_of_the_hardest_send_is_hard() {
    let base = |project: &str| {
        vec![
            played("tue", "2026-10-20", "V4 sent, V6 sent"),
            played_for("thu", "2026-10-22", project, 60),
        ]
    };
    // V5 is one under V6: hard. V4 is two under: easy.
    let hard = host_check(&ctx(base("V5 project")));
    assert_eq!(
        messages(&hard, "thu"),
        [too_soon("V5 project", 46, "2026-10-20", "V6 sent", 48)]
    );
    assert!(host_check(&ctx(base("V4 project"))).is_empty());
}

#[test]
fn climb_a_new_hardest_send_is_hard() {
    let items = vec![
        played("tue", "2026-10-20", "V4 sent"),
        played("thu", "2026-10-22", "V5 sent"),
    ];
    let warnings = host_check(&ctx(items));
    assert_eq!(
        messages(&warnings, "thu"),
        [too_soon("V5 sent", 46, "2026-10-20", "V4 sent", 48)]
    );
}

#[test]
fn climb_routes_are_hard_within_two_steps_of_the_hardest_route() {
    // 7a is rank 12; 6c+ is one step under, 6c two, 6b+ three.
    let base = |target: &str| {
        vec![
            played("tue", "2026-10-20", "7a sent"),
            targeted("thu", "2026-10-22", target),
        ]
    };
    assert_eq!(
        messages(&host_check(&ctx(base("6c+"))), "thu"),
        [too_soon("target 6c+", 46, "2026-10-20", "7a sent", 48)]
    );
    // Exactly two steps under is still hard.
    assert_eq!(
        host_check(&ctx(base("6c"))),
        [Warning::item(
            "thu",
            Severity::Warn,
            too_soon("target 6c", 46, "2026-10-20", "7a sent", 48)
        )]
    );
    assert!(host_check(&ctx(base("6b+"))).is_empty());
}

#[test]
fn climb_boulders_and_routes_do_not_measure_each_other() {
    // Hardest route 7a; a boulder session of V0 sends is easy for boulders
    // (the hardest boulder is V8) however the ranks compare.
    let items = vec![
        played("mon", "2026-10-19", "V8 sent"),
        played("tue", "2026-10-20", "7a sent"),
        played("thu", "2026-10-22", "V0 sent, 5c sent"),
    ];
    assert!(host_check(&ctx(items)).is_empty());
}

#[test]
fn climb_a_grade_with_no_sends_to_compare_to_counts_as_hard() {
    // No route send yet: a route target has nothing to be easy against.
    let items = vec![
        played("tue", "2026-10-20", "V5 sent"),
        targeted("thu", "2026-10-22", "6a"),
    ];
    assert_eq!(
        messages(&host_check(&ctx(items)), "thu"),
        [too_soon("target 6a", 46, "2026-10-20", "V5 sent", 48)]
    );
}

#[test]
fn climb_a_played_session_with_no_climbs_logged_yet_is_judged_by_its_target() {
    let mut thu = targeted("thu", "2026-10-22", "V5");
    thu.actual = Some(Span::new(1020, 1080));
    let items = vec![played("tue", "2026-10-20", "V5 sent"), thu];
    assert_eq!(
        messages(&host_check(&ctx(items)), "thu"),
        [too_soon("target V5", 46, "2026-10-20", "V5 sent", 48)]
    );
}

#[test]
fn climb_a_planned_session_without_a_target_and_a_played_one_without_climbs_are_not_hard() {
    let items = vec![
        played("tue", "2026-10-20", "V5 sent"),
        session("thu", "2026-10-22"),
        played_for("fri-a", "2026-10-23", "", 60),
    ];
    assert!(host_check(&ctx(items)).is_empty());
}

#[test]
fn climb_only_sessions_from_today_on_are_warned_about() {
    let items = vec![
        played("mon", "2026-10-19", "V5 sent"),
        played("tue", "2026-10-20", "V5 sent"),
    ];
    assert!(host_check(&ctx(items)).is_empty());
}

#[test]
fn climb_a_planned_session_that_never_happened_does_not_make_the_next_one_too_soon() {
    let items = vec![
        targeted("tue", "2026-10-20", "V5"), // before today, never played
        targeted("thu", "2026-10-22", "V5"),
    ];
    assert!(host_check(&ctx(items)).is_empty());
}

#[test]
fn climb_the_rest_window_counts_from_the_end_of_the_actual_time() {
    // Tue played 17:00-21:00 (240 min): Thu 17:00 is 44 h later.
    let items = vec![
        played_for("tue", "2026-10-20", "V5 sent", 240),
        targeted("thu", "2026-10-22", "V5"),
    ];
    assert_eq!(
        messages(&host_check(&ctx(items)), "thu"),
        [too_soon("target V5", 44, "2026-10-20", "V5 sent", 48)]
    );
}

#[test]
fn climb_a_gap_of_exactly_the_rest_window_is_enough_and_a_minute_less_is_not() {
    // Tue played 17:00-18:30; Thu 18:30 is exactly 48 h after it.
    let thu = |start: i32| {
        let mut thu = targeted("thu", "2026-10-22", "V5");
        thu.planned = Span::new(start, start + 60);
        thu
    };
    let tue = || played("tue", "2026-10-20", "V5 sent");
    assert_eq!(host_check(&ctx(vec![tue(), thu(1110)])), []);
    // A minute earlier is 47 h 59 min, worded as 47 h.
    assert_eq!(
        host_check(&ctx(vec![tue(), thu(1109)])),
        [Warning::item(
            "thu",
            Severity::Warn,
            too_soon("target V5", 47, "2026-10-20", "V5 sent", 48)
        )]
    );
}

#[test]
fn climb_a_session_across_midnight_ends_on_the_next_day_for_the_rest_window() {
    // Tue 22:00 to Wed 01:00 (planned and played): Thu 17:00 is 40 h after
    // the real end, not 41 h after midnight.
    let mut tue = played("tue", "2026-10-20", "V5 sent");
    tue.planned = Span::new(1320, 1500);
    tue.actual = Some(Span::new(1320, 1500));
    let items = vec![tue, targeted("thu", "2026-10-22", "V5")];
    assert_eq!(
        host_check(&ctx(items)),
        [Warning::item(
            "thu",
            Severity::Warn,
            too_soon("target V5", 40, "2026-10-20", "V5 sent", 48)
        )]
    );
}

#[test]
fn climb_a_gap_under_an_hour_is_worded_as_such() {
    let mut a = played_for("a", "2026-10-22", "V5 sent", 60);
    a.planned = Span::new(900, 960);
    a.actual = Some(Span::new(900, 960));
    let mut b = targeted("b", "2026-10-22", "V5");
    b.planned = Span::new(990, 1050);
    let warnings = host_check(&ctx(vec![a, b]));
    assert_eq!(
        messages(&warnings, "b"),
        ["Hard session (target V5), under an hour after the last one (2026-10-22, V5 sent): leave at least 48 h between hard sessions."]
    );
}

#[test]
fn climb_the_hard_rule_names_grades_in_the_preferred_scale() {
    let items = vec![
        played("tue", "2026-10-20", "V4 sent"),
        targeted("thu", "2026-10-22", "6B+"),
    ];
    let calendar = ctx_with(items, vec![choice("boulder_scale", "Font")]);
    assert_eq!(
        messages(&host_check(&calendar), "thu"),
        [too_soon(
            "target 6B/6B+",
            46,
            "2026-10-20",
            "6B/6B+ sent",
            48
        )]
    );
}
