//! Settings: declarations, defaults and what counts as unset.

use super::*;
use crate::settings::Settings;

#[test]
fn gd_settings_are_declared() {
    let info = GeometryDash::manifest();
    let keys: Vec<_> = info.settings.iter().map(|s| s.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "practice_days",
            "sessions_per_week",
            "session_minutes",
            "current_level",
            "window_start",
            "window_end",
            "wind_down_minutes",
            "max_in_a_row",
        ]
    );
    let kind = |key: &str| &info.settings.iter().find(|s| s.key == key).expect(key).kind;
    assert!(matches!(kind("practice_days"), FieldKind::Choices(o) if o.len() == 7));
    assert_eq!(kind("window_start"), &FieldKind::time());
    assert_eq!(kind("window_end"), &FieldKind::time());
    info.validate().expect("the manifest is valid");
}

#[test]
fn gd_settings_declare_defaults_except_the_days_and_the_window() {
    let info = GeometryDash::manifest();
    let default = |key: &str| {
        info.settings
            .iter()
            .find(|s| s.key == key)
            .expect(key)
            .default
            .clone()
    };
    assert_eq!(default("sessions_per_week"), Some(FieldValue::Number(3.0)));
    assert_eq!(default("session_minutes"), Some(FieldValue::Number(45.0)));
    assert_eq!(default("wind_down_minutes"), Some(FieldValue::Number(60.0)));
    assert_eq!(default("max_in_a_row"), Some(FieldValue::Number(3.0)));
    // These declare none: unset means the plugin's own choice.
    for key in [
        "practice_days",
        "window_start",
        "window_end",
        "current_level",
    ] {
        assert_eq!(default(key), None, "{key}");
    }
}

#[test]
fn gd_the_small_integer_settings_declare_their_steps() {
    let info = GeometryDash::manifest();
    for key in ["sessions_per_week", "max_in_a_row"] {
        let def = info.settings.iter().find(|s| s.key == key).expect(key);
        let FieldKind::Number(spec) = &def.kind else {
            panic!("{key} is not a number");
        };
        assert_eq!(spec.step, Some(1.0), "{key}");
    }
}

#[test]
fn gd_settings_defaults() {
    let s = Settings::read(&ctx(vec![]));
    // Tuesday, Thursday and Saturday.
    assert_eq!(
        s.practice_days,
        [false, true, false, true, false, true, false]
    );
    assert_eq!(s.sessions, 3);
    assert_eq!(s.minutes, 45);
    assert_eq!(s.level, None);
    assert_eq!((s.window_start, s.window_end), (16 * 60, 22 * 60));
    assert_eq!(s.wind_down, 60);
    assert_eq!(s.max_in_a_row, 3);
}

#[test]
fn gd_settings_read_what_the_user_set() {
    let s = Settings::read(&ctx_with(
        vec![],
        vec![
            num("sessions_per_week", 5.0),
            num("session_minutes", 30.0),
            Field::new("current_level", FieldValue::Ref("Bloodbath".into())),
            time("window_start", 9 * 60 + 30),
            time("window_end", 20 * 60),
            num("wind_down_minutes", 90.0),
            num("max_in_a_row", 2.0),
        ],
    ));
    assert_eq!(s.sessions, 5);
    assert_eq!(s.minutes, 30);
    assert_eq!(s.level, Some("Bloodbath".to_owned()));
    assert_eq!((s.window_start, s.window_end), (9 * 60 + 30, 20 * 60));
    assert_eq!(s.wind_down, 90);
    assert_eq!(s.max_in_a_row, 2);
}

#[test]
fn gd_practice_days_are_the_chosen_days() {
    let s = Settings::read(&ctx_with(
        vec![],
        vec![choices("practice_days", &["Mon", "Sat"])],
    ));
    assert_eq!(
        s.practice_days,
        [true, false, false, false, false, true, false]
    );
    // Nothing chosen is no answer: the defaults apply.
    let s = Settings::read(&ctx_with(vec![], vec![choices("practice_days", &[])]));
    assert_eq!(
        s.practice_days,
        [false, true, false, true, false, true, false]
    );
}

#[test]
fn gd_window_edges_are_read_one_at_a_time() {
    let s = Settings::read(&ctx_with(vec![], vec![time("window_start", 8 * 60 + 15)]));
    assert_eq!((s.window_start, s.window_end), (8 * 60 + 15, 22 * 60));
    // 24:00 is a valid end.
    let s = Settings::read(&ctx_with(vec![], vec![time("window_end", 1440)]));
    assert_eq!((s.window_start, s.window_end), (16 * 60, 1440));
}

#[test]
fn gd_out_of_range_or_mistyped_settings_count_as_unset() {
    let bad = vec![
        num("sessions_per_week", 9.0),
        num("session_minutes", 5.0),
        num("wind_down_minutes", f64::NAN),
        num("max_in_a_row", 0.0),
        Field::new("current_level", FieldValue::Ref(String::new())),
        Field::new("window_start", FieldValue::Text("early".into())),
        time("window_end", 1441),
    ];
    assert_eq!(
        Settings::read(&ctx_with(vec![], bad)),
        Settings::read(&ctx(vec![]))
    );
}

#[test]
fn gd_a_window_that_ends_before_it_starts_counts_as_unset() {
    let s = Settings::read(&ctx_with(
        vec![],
        vec![time("window_start", 20 * 60), time("window_end", 18 * 60)],
    ));
    assert_eq!((s.window_start, s.window_end), (16 * 60, 22 * 60));
}

#[test]
fn gd_settings_help_explains_the_defaults_that_are_not_declared() {
    let info = GeometryDash::manifest();
    let help = |key: &str| {
        info.settings
            .iter()
            .find(|s| s.key == key)
            .and_then(|s| s.help.clone())
            .expect(key)
    };
    assert!(help("practice_days").contains("Tue, Thu, Sat"));
    assert!(help("window_start").contains("16:00"));
    assert!(help("window_end").contains("22:00"));
    assert!(help("current_level").contains("latest session"));
}
