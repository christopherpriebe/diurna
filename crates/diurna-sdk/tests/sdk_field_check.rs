//! `FieldDef::check`: does a value fit the field's declared kind?

use diurna_sdk::prelude::*;
use diurna_sdk::{FieldError, MAX_FIELD_STRING_BYTES, MAX_SEGMENTS};

fn def(kind: impl Into<FieldKind>) -> FieldDef {
    FieldDef::new("f", kind, Phase::Both)
}

#[test]
fn sdk_field_check_accepts_matching_values() {
    let day = Date::new(2026, 10, 11).unwrap();
    let cases = [
        (
            def(Kind::number().range(0.0, 10.0)),
            FieldValue::Number(10.0),
        ),
        (def(Kind::number()), FieldValue::Number(-1e9)),
        (def(Kind::text()), FieldValue::Text("hi".into())),
        (def(Kind::duration()), FieldValue::Duration(0)),
        (
            def(Kind::choice(["a", "b"])),
            FieldValue::Choice("b".into()),
        ),
        (def(Kind::Flag), FieldValue::Flag(false)),
        (def(Kind::day()), FieldValue::Day(day)),
        (
            def(Kind::segments()),
            FieldValue::Segments(vec![Segment::new("shower", 10)]),
        ),
        (def(Kind::segments()), FieldValue::Segments(vec![])),
    ];
    for (def, value) in cases {
        assert_eq!(def.check(&value), Ok(()), "{value:?}");
    }
}

#[test]
fn sdk_field_check_rejects_a_value_of_the_wrong_kind() {
    let err = def(Kind::Flag).check(&FieldValue::Number(1.0)).unwrap_err();
    assert_eq!(
        err,
        FieldError::WrongKind {
            expected: "flag",
            found: "number"
        }
    );
    assert!(err.to_string().contains("flag"));
    assert!(matches!(
        def(Kind::duration()).check(&FieldValue::Text("1h".into())),
        Err(FieldError::WrongKind { .. })
    ));
}

#[test]
fn sdk_field_check_numbers_are_finite_and_in_range() {
    let d = def(Kind::number().range(1.0, 10.0));
    assert_eq!(
        d.check(&FieldValue::Number(f64::NAN)),
        Err(FieldError::NotFinite)
    );
    assert_eq!(
        d.check(&FieldValue::Number(f64::INFINITY)),
        Err(FieldError::NotFinite)
    );
    assert_eq!(
        d.check(&FieldValue::Number(0.5)),
        Err(FieldError::BelowMin {
            min: 1.0,
            value: 0.5
        })
    );
    assert_eq!(
        d.check(&FieldValue::Number(10.5)),
        Err(FieldError::AboveMax {
            max: 10.0,
            value: 10.5
        })
    );
    // Open ends.
    assert!(def(Kind::number().min(0.0))
        .check(&FieldValue::Number(1e12))
        .is_ok());
    assert!(def(Kind::number().max(0.0))
        .check(&FieldValue::Number(-1e12))
        .is_ok());
}

#[test]
fn sdk_field_check_choice_must_be_an_option() {
    assert_eq!(
        def(Kind::choice(["a", "b"])).check(&FieldValue::Choice("c".into())),
        Err(FieldError::NotAnOption("c".into()))
    );
}

#[test]
fn sdk_field_check_segments_are_limited_in_count_but_not_picky() {
    let d = def(Kind::segments());
    // Blank labels and zero minutes are what a user can type into a form.
    assert!(d
        .check(&FieldValue::Segments(vec![Segment::new("  ", 5)]))
        .is_ok());
    assert!(d
        .check(&FieldValue::Segments(vec![Segment::new("", 0)]))
        .is_ok());
    assert!(d
        .check(&FieldValue::Segments(vec![Segment::new("x", 0)]))
        .is_ok());
    let many = (0..=MAX_SEGMENTS)
        .map(|i| Segment::new(format!("s{i}"), 1))
        .collect();
    assert_eq!(
        d.check(&FieldValue::Segments(many)),
        Err(FieldError::TooManySegments { max: MAX_SEGMENTS })
    );
    // A segment can be at most a day long.
    assert!(d
        .check(&FieldValue::Segments(vec![Segment::new("x", 1440)]))
        .is_ok());
    assert_eq!(
        d.check(&FieldValue::Segments(vec![Segment::new("x", 1441)])),
        Err(FieldError::SegmentTooLong { max: 1440 })
    );
    let ok = (0..MAX_SEGMENTS)
        .map(|i| Segment::new(format!("s{i}"), 1))
        .collect();
    assert!(d.check(&FieldValue::Segments(ok)).is_ok());
}

#[test]
fn sdk_field_check_strings_are_bounded() {
    let long = "x".repeat(MAX_FIELD_STRING_BYTES + 1);
    assert_eq!(
        def(Kind::text()).check(&FieldValue::Text(long.clone())),
        Err(FieldError::TooLong {
            max: MAX_FIELD_STRING_BYTES
        })
    );
    assert!(def(Kind::text())
        .check(&FieldValue::Text("x".repeat(MAX_FIELD_STRING_BYTES)))
        .is_ok());
    assert!(matches!(
        def(Kind::segments()).check(&FieldValue::Segments(vec![Segment::new(long, 1)])),
        Err(FieldError::TooLong { .. })
    ));
}
