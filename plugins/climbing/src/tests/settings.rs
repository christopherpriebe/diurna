//! Settings: declarations, defaults and what counts as unset.

use super::*;
use crate::grade::{BoulderScale, RouteScale};
use crate::settings::Settings;

#[test]
fn climb_settings_are_declared() {
    let info = Climbing::manifest();
    let keys: Vec<_> = info.settings.iter().map(|s| s.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "boulder_scale",
            "route_scale",
            "rest_hours",
            "max_consecutive_days"
        ]
    );
    let kind = |key: &str| {
        info.settings
            .iter()
            .find(|s| s.key == key)
            .map(|s| s.kind.clone())
            .expect(key)
    };
    assert_eq!(kind("boulder_scale"), Kind::choice(["V-scale", "Font"]));
    assert_eq!(kind("route_scale"), Kind::choice(["French", "YDS"]));
    assert_eq!(
        kind("rest_hours"),
        Kind::from(Kind::number().unit("h").range(0.0, 168.0).step(1.0))
    );
    assert_eq!(
        kind("max_consecutive_days"),
        Kind::from(Kind::number().range(1.0, 7.0).step(1.0))
    );
}

#[test]
fn climb_settings_defaults() {
    let s = Settings::read(&ctx(vec![]));
    assert_eq!(s.scales.boulder, BoulderScale::V);
    assert_eq!(s.scales.route, RouteScale::French);
    assert_eq!(s.rest_hours, 48);
    assert_eq!(s.max_consecutive_days, 2);
}

#[test]
fn climb_settings_read_what_the_user_set() {
    let s = Settings::read(&ctx_with(
        vec![],
        vec![
            choice("boulder_scale", "Font"),
            choice("route_scale", "YDS"),
            num("rest_hours", 36.0),
            num("max_consecutive_days", 3.0),
        ],
    ));
    assert_eq!(s.scales.boulder, BoulderScale::Font);
    assert_eq!(s.scales.route, RouteScale::Yds);
    assert_eq!(s.rest_hours, 36);
    assert_eq!(s.max_consecutive_days, 3);
}

#[test]
fn climb_zero_rest_hours_is_a_valid_way_to_turn_the_rule_off() {
    assert_eq!(
        Settings::read(&ctx_with(vec![], vec![num("rest_hours", 0.0)])).rest_hours,
        0
    );
}

#[test]
fn climb_out_of_range_or_mistyped_settings_count_as_unset() {
    let bad = vec![
        choice("boulder_scale", "Fontainebleau"),
        Field::new("route_scale", FieldValue::Number(1.0)),
        num("rest_hours", 200.0),
        num("max_consecutive_days", 0.0),
    ];
    assert_eq!(
        Settings::read(&ctx_with(vec![], bad)),
        Settings::read(&ctx(vec![]))
    );
    for (key, n) in [
        ("rest_hours", -1.0),
        ("rest_hours", f64::NAN),
        ("max_consecutive_days", 8.0),
    ] {
        assert_eq!(
            Settings::read(&ctx_with(vec![], vec![num(key, n)])),
            Settings::read(&ctx(vec![])),
            "{key} {n}"
        );
    }
}

#[test]
fn climb_settings_labels_explain_the_defaults() {
    let info = Climbing::manifest();
    let label = |key: &str| {
        info.settings
            .iter()
            .find(|s| s.key == key)
            .map(|s| s.label.clone())
            .expect(key)
    };
    assert!(label("boulder_scale").contains("default: V-scale"));
    assert!(label("route_scale").contains("default: French"));
    assert!(label("rest_hours").contains("default: 48"));
    assert!(label("rest_hours").contains("0 turns"));
    assert!(label("max_consecutive_days").contains("default: 2"));
}

#[test]
fn climb_settings_declare_defaults_and_steps() {
    let info = Climbing::manifest();
    let def = |key: &str| info.settings.iter().find(|s| s.key == key).expect(key);
    assert_eq!(def("rest_hours").default, Some(FieldValue::Number(48.0)));
    assert_eq!(
        def("max_consecutive_days").default,
        Some(FieldValue::Number(2.0))
    );
    assert_eq!(
        def("boulder_scale").default,
        Some(FieldValue::Choice("V-scale".into()))
    );
    assert_eq!(
        def("route_scale").default,
        Some(FieldValue::Choice("French".into()))
    );
    for key in ["rest_hours", "max_consecutive_days"] {
        let FieldKind::Number(spec) = &def(key).kind else {
            panic!("{key} is not a number");
        };
        assert_eq!(spec.step, Some(1.0), "{key}");
    }
}
