//! Tests for `validate_field_write` and `validate_setting_write`: values are
//! checked against the owning plugin's field-defs.

use diurna_host::{validate_field_write, validate_setting_write, FieldWriteError};
use diurna_sdk::prelude::*;
use diurna_sdk::FieldError;

/// A plugin with its own type, an extension on another plugin's type and a
/// wildcard extension, plus settings.
fn info() -> Info {
    Info::new("running", "Running", "0.1.0")
        .item_type(
            ItemType::new("run", "Run", "#e8590c")
                .field("distance", Kind::number().range(0.0, 100.0), Phase::Plan)
                .field("felt", Kind::choice(["good", "bad"]), Phase::Actual)
                .field("notes", Kind::text(), Phase::Both),
        )
        .extension(ExtensionDef::new("shoes").applies_to(["core/event"]).field(
            "pair",
            Kind::text(),
            Phase::Both,
        ))
        .extension(ExtensionDef::new("weather").applies_to(["*"]).field(
            "rain",
            Kind::flag(),
            Phase::Actual,
        ))
        .setting(FieldDef::setting(
            "weekly_km",
            Kind::number().range(0.0, 300.0),
        ))
}

fn write(type_id: &str, key: &str, phase: Phase, value: FieldValue) -> Result<(), FieldWriteError> {
    validate_field_write(&info(), type_id, key, phase, &value).map(|_| ())
}

#[test]
fn fields_host_accepts_declared_fields_in_their_phase() {
    let n = FieldValue::Number(8.0);
    assert_eq!(write("running/run", "distance", Phase::Plan, n), Ok(()));
    assert_eq!(
        write(
            "running/run",
            "felt",
            Phase::Actual,
            FieldValue::Choice("good".into())
        ),
        Ok(())
    );
    // A field declared for both phases takes either.
    for phase in [Phase::Plan, Phase::Actual] {
        assert_eq!(
            write("running/run", "notes", phase, FieldValue::Text("x".into())),
            Ok(())
        );
    }
}

#[test]
fn fields_host_rejects_the_wrong_phase() {
    assert_eq!(
        write(
            "running/run",
            "distance",
            Phase::Actual,
            FieldValue::Number(1.0)
        ),
        Err(FieldWriteError::PhaseMismatch {
            key: "distance".into(),
            declared: Phase::Plan,
            written: Phase::Actual,
        })
    );
    assert!(matches!(
        write(
            "running/run",
            "felt",
            Phase::Plan,
            FieldValue::Choice("good".into())
        ),
        Err(FieldWriteError::PhaseMismatch { .. })
    ));
    assert_eq!(
        write(
            "running/run",
            "notes",
            Phase::Both,
            FieldValue::Text("x".into())
        ),
        Err(FieldWriteError::BothPhases)
    );
}

#[test]
fn fields_host_rejects_values_that_do_not_fit() {
    let invalid = |r: Result<(), FieldWriteError>| match r {
        Err(FieldWriteError::Invalid { source, .. }) => source,
        other => panic!("expected Invalid, got {other:?}"),
    };
    assert!(matches!(
        invalid(write(
            "running/run",
            "distance",
            Phase::Plan,
            FieldValue::Number(101.0)
        )),
        FieldError::AboveMax { .. }
    ));
    assert_eq!(
        invalid(write(
            "running/run",
            "distance",
            Phase::Plan,
            FieldValue::Number(f64::NAN)
        )),
        FieldError::NotFinite
    );
    assert!(matches!(
        invalid(write(
            "running/run",
            "distance",
            Phase::Plan,
            FieldValue::Text("far".into())
        )),
        FieldError::WrongKind { .. }
    ));
    assert!(matches!(
        invalid(write(
            "running/run",
            "felt",
            Phase::Actual,
            FieldValue::Choice("meh".into())
        )),
        FieldError::NotAnOption(_)
    ));
}

#[test]
fn fields_host_finds_extension_fields_for_the_types_they_apply_to() {
    let pair = FieldValue::Text("Nike".into());
    // Named type, other plugin's type.
    assert_eq!(
        write("core/event", "pair", Phase::Plan, pair.clone()),
        Ok(())
    );
    assert!(matches!(
        write("core/block", "pair", Phase::Plan, pair.clone()),
        Err(FieldWriteError::UnknownField { .. })
    ));
    // Wildcard: any type, including this plugin's own.
    for ty in ["core/block", "running/run", "other/thing"] {
        assert_eq!(
            write(ty, "rain", Phase::Actual, FieldValue::Flag(true)),
            Ok(()),
            "{ty}"
        );
    }
    assert!(matches!(
        write("core/block", "rain", Phase::Plan, FieldValue::Flag(true)),
        Err(FieldWriteError::PhaseMismatch { .. })
    ));
}

#[test]
fn fields_host_rejects_undeclared_keys_and_other_plugins_types_fields() {
    let v = FieldValue::Number(1.0);
    // A key the plugin does not declare (for example one it dropped).
    assert_eq!(
        write("running/run", "pace", Phase::Plan, v.clone()),
        Err(FieldWriteError::UnknownField {
            plugin: "running".into(),
            key: "pace".into(),
            type_id: "running/run".into(),
        })
    );
    // The type's own fields are not available on other types.
    assert!(matches!(
        write("core/event", "distance", Phase::Plan, v),
        Err(FieldWriteError::UnknownField { .. })
    ));
}

#[test]
fn fields_host_validates_settings_against_the_manifest() {
    let info = info();
    let forty = FieldValue::Number(40.0);
    let ok = validate_setting_write(&info, "weekly_km", &forty).unwrap();
    assert_eq!(
        (ok.plugin, ok.key, ok.value),
        ("running", "weekly_km", std::borrow::Cow::Borrowed(&forty))
    );
    assert!(matches!(
        validate_setting_write(&info, "weekly_km", &FieldValue::Number(-1.0)),
        Err(FieldWriteError::Invalid { .. })
    ));
    assert!(matches!(
        validate_setting_write(&info, "weekly_km", &FieldValue::Text("lots".into())),
        Err(FieldWriteError::Invalid { .. })
    ));
    assert!(matches!(
        validate_setting_write(&info, "distance", &FieldValue::Number(1.0)),
        Err(FieldWriteError::UnknownField { .. })
    ));
}

#[test]
fn fields_host_returns_the_namespace_to_store_under() {
    let info = info();
    let value = FieldValue::Number(8.0);
    let ok = validate_field_write(&info, "running/run", "distance", Phase::Plan, &value).unwrap();
    assert_eq!(
        (ok.plugin, ok.key, ok.phase, ok.value),
        (
            "running",
            "distance",
            Phase::Plan,
            std::borrow::Cow::Borrowed(&value)
        )
    );
}
