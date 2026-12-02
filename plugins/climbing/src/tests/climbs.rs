//! The `target` text and its lenient parser.

use crate::climbs::parse_targets;
use crate::grade::parse_grade;

/// The grades of `text`, which must parse cleanly.
fn clean(text: &str) -> Vec<crate::grade::Grade> {
    let (grades, errors) = parse_targets(text);
    assert!(errors.is_empty(), "{text}: {errors:?}");
    grades
}

#[test]
fn climb_targets_are_grades_only() {
    let (targets, errs) = parse_targets("V5; 7a, nonsense, V5 sent");
    assert_eq!(
        targets,
        [
            parse_grade("V5").expect("grade"),
            parse_grade("7a").expect("grade")
        ]
    );
    assert_eq!(errs.len(), 2);
    assert_eq!(errs[0].entry, 3);
    assert_eq!(errs[1].entry, 4);
    assert_eq!(parse_targets("").0, []);
}

#[test]
fn climb_targets_separators_blanks_and_new_lines() {
    let want = vec![
        parse_grade("V4").expect("grade"),
        parse_grade("6b+").expect("grade"),
    ];
    for text in [
        "V4; 6b+",
        "V4, 6b+",
        "V4\n6b+",
        " V4 ;; 6b+ ,",
        "V4,\n\n6b+",
    ] {
        assert_eq!(clean(text), want, "{text:?}");
    }
}

#[test]
fn climb_targets_survive_odd_input() {
    for text in [
        "\u{0}",
        "✓✓✓",
        "x",
        "V",
        "VB VB",
        "5.",
        "5.99999999999999999999",
        "V99999999999999999999",
        "é ü ñ 日本語",
        &"V4, ".repeat(500),
    ] {
        let _ = parse_targets(text);
    }
    let (grades, errors) = parse_targets(&"V4, ".repeat(500));
    assert_eq!((grades.len(), errors.len()), (500, 0));
}

#[test]
fn climb_targets_name_a_grade_that_is_out_of_range() {
    let (_, errs) = parse_targets("5.16");
    assert_eq!(errs[0].message, "\"5.16\" is above 5.15d, the top of YDS");
}

#[test]
fn climb_target_messages_quote_at_most_forty_characters() {
    let long = "\u{e9}".repeat(1500);
    let (_, errs) = parse_targets(&long);
    assert!(errs[0].message.len() < 300);
}
