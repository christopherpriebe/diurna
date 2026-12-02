//! The manifest: item type, fields, history request and settings.

use super::*;

#[test]
fn climb_manifest_is_valid_and_declares_the_session_type() {
    let info = Climbing::manifest();
    assert_eq!(info.validate(), Ok(()));
    assert_eq!(info.id, "climbing");
    assert_eq!(info.name, "Climbing");
    assert_eq!(info.item_types.len(), 1);
    let session = &info.item_types[0];
    assert_eq!(session.id, "climbing/session");
    assert_eq!(session.label, "Climbing session");
    assert_eq!(session.layer, Layer::Block);
    assert_eq!(session.default_minutes, 90);
    let fields: Vec<_> = session
        .fields
        .iter()
        .map(|f| (f.key.as_str(), f.phase))
        .collect();
    assert_eq!(
        fields,
        [
            ("focus", Phase::Plan),
            ("target", Phase::Plan),
            ("climbs", Phase::Actual),
        ]
    );
    assert_eq!(session.fields[0].kind, FieldKind::from(Kind::text()));
    assert_eq!(session.fields[1].kind, FieldKind::from(Kind::text()));
}

#[test]
fn climb_climbs_are_rows_of_grade_status_and_count() {
    let info = Climbing::manifest();
    let climbs = &info.item_types[0].fields[2];
    let FieldKind::Rows(spec) = &climbs.kind else {
        panic!("climbs is not rows: {:?}", climbs.kind);
    };
    let columns: Vec<_> = spec
        .columns
        .iter()
        .map(|c| (c.key.as_str(), c.required))
        .collect();
    assert_eq!(
        columns,
        [("grade", true), ("status", true), ("count", false)]
    );
    let column = |key: &str| spec.columns.iter().find(|c| c.key == key).expect(key);
    assert_eq!(column("grade").kind, CellKind::text());
    assert!(column("grade")
        .help
        .as_deref()
        .is_some_and(|h| h.contains("6A is Font")));
    assert_eq!(column("status").kind, CellKind::choice(["sent", "project"]));
    assert_eq!(
        column("status").default,
        Some(CellValue::Choice("sent".into()))
    );
    assert_eq!(
        column("count").kind,
        CellKind::from(Kind::number().range(1.0, 99.0).step(1.0))
    );
}

#[test]
fn climb_hooks_are_the_ones_it_implements() {
    assert_eq!(
        Climbing::manifest().hooks,
        [Hook::Check, Hook::Summarize, Hook::Validate]
    );
}

#[test]
fn climb_the_target_label_shows_the_syntax() {
    let info = Climbing::manifest();
    let fields = &info.item_types[0].fields;
    assert!(fields[1].label.contains("V5"), "{}", fields[1].label);
}

#[test]
fn climb_history_asks_for_sessions_only_ninety_days_back_and_two_weeks_ahead() {
    let info = Climbing::manifest();
    assert_eq!(info.history.ranges[0].type_ids, ["climbing/session"]);
    assert_eq!(info.history.ranges[0].days_back, 90);
    assert_eq!(info.history.ranges[0].days_ahead, 14);
}

#[test]
fn climb_asks_for_no_permissions_and_provides_no_extensions() {
    let info = Climbing::manifest();
    assert!(info.permissions.is_empty());
    assert!(info.extensions.is_empty());
}

#[test]
fn climb_plan_proposes_nothing() {
    assert_eq!(Climbing::plan(&ctx(vec![])), Ok(vec![]));
}
