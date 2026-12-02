//! The manifest and the settings: declarations, defaults and labels.

use super::*;

#[test]
fn running_manifest_is_valid_and_matches_the_doc() {
    let info = Running::manifest();
    assert_eq!(info.validate(), Ok(()));
    assert_eq!(info.id, "running");
    let run = &info.item_types[0];
    assert_eq!(run.id, "running/run");
    assert_eq!(run.layer, Layer::Block);
    let keys: Vec<_> = run.fields.iter().map(|f| f.key.as_str()).collect();
    assert_eq!(keys, ["type", "distance", "pace", "effort"]);
    assert_eq!(run.fields[3].phase, Phase::Actual);
    assert_eq!(run.fields[0].phase, Phase::Plan);
    assert_eq!(run.fields[1].phase, Phase::Both);
    assert_eq!(info.history.ranges[0].days_back, 28);
    assert_eq!(info.history.ranges[0].days_ahead, 14);
    for t in [
        "running/run",
        "core-sleep/night",
        "core/event",
        "core/block",
    ] {
        assert!(
            info.history.ranges[0].type_ids.iter().any(|x| x == t),
            "{t}"
        );
    }
}

#[test]
fn running_extension_keys_differ_from_the_item_type_keys() {
    let info = Running::manifest();
    let prep = &info.extensions[0];
    assert_eq!(prep.id, "running/prep");
    assert_eq!(prep.applies_to, ["running/run"]);
    for f in &prep.fields {
        assert!(info.item_types[0].fields.iter().all(|t| t.key != f.key));
    }
}

#[test]
fn running_settings_are_declared_with_defaults_documented_in_the_manifest() {
    let info = Running::manifest();
    let keys: Vec<_> = info.settings.iter().map(|s| s.key.as_str()).collect();
    for want in [
        "run_days",
        "long_run_day",
        "weekly_increase",
        "cutback_every",
        "goal_race",
        "warmup_minutes",
        "cooldown_minutes",
    ] {
        assert!(keys.contains(&want), "{want} in {keys:?}");
    }
}

#[test]
fn running_out_of_range_settings_fall_back_to_the_defaults() {
    let bad = vec![
        num("weekly_increase", 400.0),
        num("cutback_every", -3.0),
        num("warmup_minutes", f64::NAN),
        Field::new("long_run_day", FieldValue::Text("someday".into())),
    ];
    let a = plan(&ctx_on("2026-10-19", 480, last_week(), bad));
    let b = plan(&ctx(last_week()));
    assert_eq!(a, b);
}

#[test]
fn running_manifest_bounds_warmup_and_cooldown() {
    let info = Running::manifest();
    for f in &info.extensions[0].fields {
        assert!(f.check(&FieldValue::Number(121.0)).is_err(), "{}", f.key);
        assert_eq!(f.check(&FieldValue::Number(120.0)), Ok(()), "{}", f.key);
    }
}

#[test]
fn running_run_days_help_names_the_defaults() {
    let info = Running::manifest();
    let help = info
        .settings
        .iter()
        .find(|s| s.key == "run_days")
        .and_then(|s| s.help.clone())
        .expect("help");
    assert!(help.contains("tue, thu, sun"), "{help}");
}

#[test]
fn running_pace_is_a_duration_per_km_in_seconds() {
    let info = Running::manifest();
    let pace = info.item_types[0]
        .fields
        .iter()
        .find(|f| f.key == "pace")
        .expect("pace");
    assert_eq!(
        pace.kind,
        FieldKind::from(
            Kind::duration()
                .unit("/km")
                .precision(DurationPrecision::Seconds)
        )
    );
}

#[test]
fn running_effort_and_prep_minutes_declare_their_steps() {
    let info = Running::manifest();
    let step = |kind: &FieldKind| match kind {
        FieldKind::Number(spec) => spec.step,
        other => panic!("not a number: {other:?}"),
    };
    let effort = info.item_types[0]
        .fields
        .iter()
        .find(|f| f.key == "effort")
        .expect("effort");
    assert_eq!(step(&effort.kind), Some(1.0));
    for f in &info.extensions[0].fields {
        assert_eq!(step(&f.kind), Some(1.0), "{}", f.key);
    }
    for key in ["warmup_minutes", "cooldown_minutes"] {
        let def = info.settings.iter().find(|s| s.key == key).expect(key);
        assert_eq!(step(&def.kind), Some(1.0), "{key}");
    }
}

#[test]
fn running_run_days_are_choices_without_a_default() {
    let info = Running::manifest();
    let days = info
        .settings
        .iter()
        .find(|s| s.key == "run_days")
        .expect("run_days");
    assert_eq!(
        days.kind,
        FieldKind::choices(["mon", "tue", "wed", "thu", "fri", "sat", "sun"])
    );
    // Unset has to stay visible for the old flags to stand in for it.
    assert_eq!(days.default, None);
}

#[test]
fn running_settings_declare_their_defaults() {
    let info = Running::manifest();
    let default = |key: &str| {
        info.settings
            .iter()
            .find(|s| s.key == key)
            .expect(key)
            .default
            .clone()
    };
    assert_eq!(
        default("long_run_day"),
        Some(FieldValue::Choice("sun".into()))
    );
    assert_eq!(default("weekly_increase"), Some(FieldValue::Number(10.0)));
    assert_eq!(default("cutback_every"), Some(FieldValue::Number(4.0)));
    assert_eq!(default("warmup_minutes"), Some(FieldValue::Number(10.0)));
    assert_eq!(default("cooldown_minutes"), Some(FieldValue::Number(5.0)));
    assert_eq!(default("goal_race"), None);
}

#[test]
fn running_run_days_are_the_chosen_days() {
    use crate::settings::Settings;
    let days = |settings: Vec<Field>| {
        Settings::read(&ctx_on("2026-10-19", 480, vec![], settings)).run_days
    };
    // Tue, Thu, Sun by default.
    let default = [false, true, false, true, false, false, true];
    assert_eq!(days(vec![]), default);
    // Chosen days; the long-run day (Sunday) is always a run day.
    assert_eq!(
        days(vec![choices("run_days", &["mon", "wed"])]),
        [true, false, true, false, false, false, true]
    );
    // Nothing chosen is no answer.
    assert_eq!(days(vec![choices("run_days", &[])]), default);
}
