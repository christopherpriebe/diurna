//! The manifest: item type, fields, history request and settings.

use super::*;

#[test]
fn gd_manifest_is_valid_and_declares_the_session_type() {
    let info = GeometryDash::manifest();
    assert_eq!(info.validate(), Ok(()));
    assert_eq!(info.id, "geometry-dash");
    assert_eq!(info.name, "Geometry Dash");
    let session = &info.item_types[0];
    assert_eq!(session.id, "geometry-dash/practice");
    assert_eq!(session.label, "GD session");
    assert_eq!(session.layer, Layer::Block);
    assert_eq!(session.default_minutes, 45);
    let fields: Vec<_> = session
        .fields
        .iter()
        .map(|f| (f.key.as_str(), f.phase))
        .collect();
    assert_eq!(
        fields,
        [
            ("level", Phase::Plan),
            ("focus", Phase::Plan),
            ("runs", Phase::Actual),
        ]
    );
}

#[test]
fn gd_runs_are_rows_with_level_ref_run_and_time_columns() {
    let info = GeometryDash::manifest();
    let runs = &info.item_types[0].fields[2];
    assert_eq!(runs.key, "runs");
    assert_eq!(runs.phase, Phase::Actual);
    let FieldKind::Rows(spec) = &runs.kind else {
        panic!("runs is not rows: {:?}", runs.kind);
    };
    let columns: Vec<_> = spec
        .columns
        .iter()
        .map(|c| (c.key.as_str(), c.required))
        .collect();
    assert_eq!(
        columns,
        [
            ("level", true),
            ("start", false),
            ("end", false),
            ("played", false),
        ]
    );
    let kind = |key: &str| &spec.columns.iter().find(|c| c.key == key).expect(key).kind;
    assert_eq!(kind("level"), &CellKind::reference("geometry-dash/levels"));
    assert_eq!(
        kind("start"),
        &CellKind::from(Kind::number().unit("%").range(0.0, 100.0))
    );
    assert_eq!(kind("start"), kind("end"));
    assert_eq!(
        kind("played"),
        &CellKind::from(Kind::duration().minutes().max(24 * 3600))
    );
}

#[test]
fn gd_focus_is_multiline_and_the_planned_level_is_a_ref() {
    let info = GeometryDash::manifest();
    let fields = &info.item_types[0].fields;
    assert_eq!(fields[1].key, "focus");
    assert_eq!(fields[1].kind, FieldKind::from(Kind::text().multiline()));
    assert_eq!(fields[0].kind, Kind::reference("geometry-dash/levels"));
}

#[test]
fn gd_hooks_are_the_ones_it_implements() {
    assert_eq!(
        GeometryDash::manifest().hooks,
        [
            Hook::Plan,
            Hook::Check,
            Hook::Summarize,
            Hook::Validate,
            Hook::Command
        ]
    );
}

#[test]
fn gd_history_asks_for_sessions_sleep_and_calendar_items() {
    let info = GeometryDash::manifest();
    assert_eq!(info.history.ranges[0].days_back, 90);
    assert_eq!(info.history.ranges[0].days_ahead, 14);
    for t in [
        "geometry-dash/practice",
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
fn gd_asks_for_no_permissions() {
    assert!(GeometryDash::manifest().permissions.is_empty());
}
