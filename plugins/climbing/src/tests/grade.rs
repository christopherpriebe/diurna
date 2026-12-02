//! Grades: parsing, the V/Font and French/YDS tables, ranks and labels.

use crate::grade::{parse_grade, BoulderScale, Discipline, Grade, RouteScale, Scales, ROUTES};

/// The grade of `text`, panicking with the error message when it is not one.
fn grade(text: &str) -> Grade {
    parse_grade(text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

/// The label of `grade` in the given scales.
fn label(text: &str, boulder: BoulderScale, route: RouteScale) -> String {
    grade(text).label(&Scales { boulder, route })
}

#[test]
fn climb_v_grades_rank_from_vb_to_v17() {
    assert_eq!(grade("VB"), Grade::new(Discipline::Boulder, 0));
    assert_eq!(grade("V0"), Grade::new(Discipline::Boulder, 1));
    assert_eq!(grade("V4"), Grade::new(Discipline::Boulder, 5));
    assert_eq!(grade("V17"), Grade::new(Discipline::Boulder, 18));
    // The V may be lower case.
    assert_eq!(grade("v4"), grade("V4"));
    assert_eq!(grade("vb"), grade("VB"));
}

#[test]
fn climb_enormous_v_grades_are_errors_not_overflows() {
    for text in [
        "V4294967295",
        "V18446744073709551615",
        "V99999999999999999999999",
    ] {
        assert_eq!(
            parse_grade(text),
            Err(format!("\"{text}\" is above V17, the top of the V-scale")),
            "{text}"
        );
    }
}

#[test]
fn climb_yds_above_5_15d_or_below_5_4_say_so() {
    assert_eq!(
        parse_grade("5.16"),
        Err("\"5.16\" is above 5.15d, the top of YDS".to_owned())
    );
    assert_eq!(
        parse_grade("5.16a"),
        Err("\"5.16a\" is above 5.15d, the top of YDS".to_owned())
    );
    assert!(parse_grade("5.99999999999999999999").is_err());
    assert_eq!(
        parse_grade("5.3"),
        Err("\"5.3\" is below 5.4, the easiest grade supported".to_owned())
    );
}

#[test]
fn climb_long_tokens_are_quoted_cut() {
    let long = format!("V{}", "9".repeat(3000));
    let message = parse_grade(&long).expect_err("above V17");
    assert!(message.len() < 150, "{} bytes", message.len());
    assert!(message.contains('\u{2026}'));
    let long = "\u{e9}".repeat(3000);
    let message = parse_grade(&long).expect_err("not a grade");
    assert!(message.len() < 200, "{} bytes", message.len());
}

#[test]
fn climb_v_grades_beyond_the_scale_are_errors() {
    for bad in ["V18", "V99", "V", "V-1", "V4+", "Vx"] {
        assert!(parse_grade(bad).is_err(), "{bad}");
    }
    assert_eq!(
        parse_grade("V18"),
        Err("\"V18\" is above V17, the top of the V-scale".to_owned())
    );
}

#[test]
fn climb_font_grades_are_upper_case_and_share_a_rank_with_their_v_grade() {
    // The standard table, lower end of each V grade:
    // V0 4, V1 5, V2 5+, V3 6A, V4 6B, V5 6C, V6 7A, V7 7A+, V8 7B, V9 7C,
    // V10 7C+, V11 8A, V12 8A+, V13 8B, V14 8B+, V15 8C, V16 8C+, V17 9A.
    let table = [
        ("3", "VB"),
        ("4", "V0"),
        ("5", "V1"),
        ("5+", "V2"),
        ("6A", "V3"),
        ("6B", "V4"),
        ("6C", "V5"),
        ("7A", "V6"),
        ("7A+", "V7"),
        ("7B", "V8"),
        ("7C", "V9"),
        ("7C+", "V10"),
        ("8A", "V11"),
        ("8A+", "V12"),
        ("8B", "V13"),
        ("8B+", "V14"),
        ("8C", "V15"),
        ("8C+", "V16"),
        ("9A", "V17"),
    ];
    for (font, v) in table {
        assert_eq!(grade(font), grade(v), "{font} is {v}");
    }
    // The pluses that fall inside a V grade.
    for (font, v) in [
        ("4+", "V0"),
        ("6A+", "V3"),
        ("6B+", "V4"),
        ("6C+", "V5"),
        ("7B+", "V8"),
    ] {
        assert_eq!(grade(font), grade(v), "{font} is {v}");
    }
}

#[test]
fn climb_case_tells_font_boulders_from_french_routes() {
    assert_eq!(grade("6A").discipline, Discipline::Boulder);
    assert_eq!(grade("6a").discipline, Discipline::Route);
    assert_eq!(grade("7B+").discipline, Discipline::Boulder);
    assert_eq!(grade("7b+").discipline, Discipline::Route);
    assert_eq!(grade("5.11a").discipline, Discipline::Route);
    assert_eq!(grade("V3").discipline, Discipline::Boulder);
}

#[test]
fn climb_french_and_yds_route_grades_follow_the_standard_table() {
    // 4a 5.4, 4b 5.5, 4c 5.6, 5a 5.7, 5b 5.8, 5c 5.9, 6a 5.10a, 6a+ 5.10b,
    // 6b 5.10c, 6b+ 5.10d and 5.11a, 6c 5.11b, 6c+ 5.11c, 7a 5.11d,
    // 7a+ 5.12a ... 9c 5.15d.
    for (yds, french) in [
        ("5.4", "4a"),
        ("5.5", "4b"),
        ("5.6", "4c"),
        ("5.7", "5a"),
        ("5.8", "5b"),
        ("5.9", "5c"),
        ("5.10a", "6a"),
        ("5.10b", "6a+"),
        ("5.10c", "6b"),
        ("5.10d", "6b+"),
        ("5.11a", "6b+"),
        ("5.11b", "6c"),
        ("5.11c", "6c+"),
        ("5.11d", "7a"),
        ("5.12a", "7a+"),
        ("5.12b", "7b"),
        ("5.12c", "7b+"),
        ("5.12d", "7c"),
        ("5.13a", "7c+"),
        ("5.13b", "8a"),
        ("5.14a", "8b+"),
        ("5.14d", "9a"),
        ("5.15a", "9a+"),
        ("5.15d", "9c"),
    ] {
        assert_eq!(grade(yds), grade(french), "{yds} is {french}");
    }
    // Upper case YDS letters are fine: the "5." says it is YDS.
    assert_eq!(grade("5.11A"), grade("5.11a"));
}

#[test]
fn climb_french_6b_plus_spans_two_yds_grades_and_shows_both() {
    assert_eq!(
        label("6b+", BoulderScale::V, RouteScale::Yds),
        "5.10d/5.11a"
    );
    assert_eq!(label("5.11a", BoulderScale::V, RouteScale::French), "6b+");
    // The neighbours stay single.
    assert_eq!(label("6b", BoulderScale::V, RouteScale::Yds), "5.10c");
    assert_eq!(label("6c", BoulderScale::V, RouteScale::Yds), "5.11b");
}

#[test]
fn climb_every_route_label_reads_back_to_its_rank() {
    assert_eq!(ROUTES.len(), 29);
    for (rank, (french, yds)) in ROUTES.iter().enumerate() {
        let g = Grade::new(Discipline::Route, rank);
        assert_eq!(grade(french), g, "{french}");
        for piece in yds.split('/') {
            assert_eq!(grade(piece), g, "{piece}");
        }
        assert_eq!(g.label(&Scales::default()), *french);
        assert_eq!(
            g.label(&Scales {
                route: RouteScale::Yds,
                ..Scales::default()
            }),
            *yds
        );
    }
    // Ranks grow with difficulty.
    assert!(grade("6b") < grade("6b+"));
    assert!(grade("6b+") < grade("6c"));
    assert!(grade("5.9") < grade("5.10a"));
    assert!(grade("9b") < grade("9c"));
}

#[test]
fn climb_labels_follow_the_preferred_scales() {
    assert_eq!(label("6B+", BoulderScale::V, RouteScale::French), "V4");
    assert_eq!(
        label("6B+", BoulderScale::Font, RouteScale::French),
        "6B/6B+"
    );
    assert_eq!(label("V7", BoulderScale::Font, RouteScale::French), "7A+");
    assert_eq!(label("V1", BoulderScale::Font, RouteScale::French), "5");
    assert_eq!(label("7b+", BoulderScale::V, RouteScale::French), "7b+");
    assert_eq!(label("7b+", BoulderScale::V, RouteScale::Yds), "5.12c");
    assert_eq!(label("5.10a", BoulderScale::V, RouteScale::French), "6a");
}

#[test]
fn climb_grades_that_need_a_letter_say_so() {
    assert_eq!(
        parse_grade("6"),
        Err("\"6\" needs a letter: 6A for a boulder (Font), 6a for a route (French)".to_owned())
    );
    assert_eq!(
        parse_grade("5.10"),
        Err("\"5.10\" needs a letter from a to d, like 5.10a".to_owned())
    );
}

#[test]
fn climb_things_that_are_not_grades_are_errors() {
    for bad in [
        "", "hello", "5.3", "5.16a", "10a", "2", "6d", "6A++", "9A+", "9c+", "3a", "x3",
    ] {
        assert!(parse_grade(bad).is_err(), "{bad:?}");
    }
    let message = parse_grade("hello").expect_err("not a grade");
    assert!(message.starts_with("\"hello\" is not a grade"), "{message}");
}

#[test]
fn climb_grades_are_only_comparable_within_a_discipline() {
    assert_eq!(Discipline::Boulder.count(), 19);
    assert_eq!(Discipline::Route.count(), 29);
}
