//! The 0.2 field kinds: checking values (`FieldDef::check`) and declarations
//! (`Info::validate`) for rows, steps, durations, times, choices, defaults,
//! and the hook cross-checks.

use diurna_sdk::prelude::*;
use diurna_sdk::{
    FieldError, MAX_COLUMNS, MAX_ENTRIES, MAX_FIELD_STRING_BYTES, MAX_HELP_BYTES, MAX_ROWS,
    MAX_SEGMENTS, MAX_SEGMENT_MINUTES, MAX_VALUE_BYTES,
};

fn text(s: &str) -> CellValue {
    CellValue::Text(s.into())
}

fn num(n: f64) -> CellValue {
    CellValue::Number(n)
}

fn row(cells: &[(&str, CellValue)]) -> Row {
    cells
        .iter()
        .fold(Row::new(), |row, (k, v)| row.cell(*k, v.clone()))
}

/// A climbing-like rows field: grade required, status a choice, count 1..=99
/// by 1, and grade + status together are not unique, grade alone is.
fn climbs(unique: &[&str], max_rows: Option<u32>) -> FieldDef {
    let mut spec = Kind::rows()
        .column(ColumnDef::new("grade", CellKind::text()).required())
        .column(ColumnDef::new(
            "status",
            CellKind::choice(["sent", "project"]),
        ))
        .column(ColumnDef::new(
            "count",
            Kind::number().range(1.0, 99.0).step(1.0),
        ))
        .unique(unique.iter().copied());
    spec.max_rows = max_rows;
    FieldDef::new("climbs", spec, Phase::Actual)
}

fn rows(rows: Vec<Row>) -> FieldValue {
    FieldValue::Rows(rows)
}

fn manifest_with(field: FieldDef) -> Info {
    Info::new("p", "P", "1")
        .item_type(ItemType::new("t", "T", "#fff").field_def(field))
        .hooks(Hook::CLASSIC.iter().copied())
}

fn settings_manifest(field: FieldDef) -> Info {
    Info::new("p", "P", "1").setting(field)
}

// ---- rows ----

#[test]
fn sdk_rows_accept_a_valid_value() {
    let def = climbs(&["grade"], Some(5));
    let value = rows(vec![
        row(&[
            ("grade", text("6a")),
            ("status", CellValue::Choice("sent".into())),
            ("count", num(2.0)),
        ]),
        row(&[("grade", text("7a"))]),
    ]);
    assert_eq!(def.check(&value), Ok(()));
    assert_eq!(def.check(&rows(vec![])), Ok(()));
}

#[test]
fn sdk_rows_required_cell_must_be_present() {
    let def = climbs(&[], None);
    let value = rows(vec![
        row(&[("grade", text("6a"))]),
        row(&[("count", num(1.0))]),
    ]);
    assert_eq!(
        def.check(&value),
        Err(FieldError::MissingCell {
            row: 1,
            column: "grade".into()
        })
    );
}

#[test]
fn sdk_rows_unique_columns_must_differ() {
    let def = climbs(&["grade"], None);
    let value = rows(vec![
        row(&[("grade", text("6a"))]),
        row(&[("grade", text("6b"))]),
        row(&[("grade", text("6a"))]),
    ]);
    assert_eq!(
        def.check(&value),
        Err(FieldError::NotUnique {
            row: 2,
            column: "grade".into()
        })
    );
    // Rows without a cell in the column do not take part.
    let blanks = FieldDef::new(
        "r",
        Kind::rows()
            .column(ColumnDef::new("a", CellKind::text()))
            .unique(["a"]),
        Phase::Both,
    );
    assert_eq!(blanks.check(&rows(vec![Row::new(), Row::new()])), Ok(()));
}

#[test]
fn sdk_rows_max_rows_and_the_global_limit() {
    let def = climbs(&[], Some(2));
    let three = rows(
        (0..3)
            .map(|i| row(&[("grade", text(&i.to_string()))]))
            .collect(),
    );
    assert_eq!(def.check(&three), Err(FieldError::TooManyRows { max: 2 }));

    let unbounded = climbs(&[], None);
    let many = rows(
        (0..=MAX_ROWS)
            .map(|_| row(&[("grade", text("x"))]))
            .collect(),
    );
    assert_eq!(
        unbounded.check(&many),
        Err(FieldError::TooManyRows { max: MAX_ROWS })
    );

    // A max_rows above the SDK limit does not raise it.
    let generous = climbs(&[], Some(10_000));
    assert_eq!(
        generous.check(&many),
        Err(FieldError::TooManyRows { max: MAX_ROWS })
    );
}

#[test]
fn sdk_rows_unknown_column_is_kept_not_rejected() {
    let def = climbs(&[], None);
    let value = rows(vec![row(&[
        ("grade", text("6a")),
        ("old_column", text("kept")),
    ])]);
    assert_eq!(def.check(&value), Ok(()));
}

/// A rows field with one text column "a"; the cells below use other keys.
fn one_column() -> FieldDef {
    FieldDef::new(
        "r",
        Kind::rows().column(ColumnDef::new("a", CellKind::text())),
        Phase::Both,
    )
}

#[test]
fn sdk_rows_unknown_cell_nan_rejected() {
    let def = one_column();
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let value = rows(vec![row(&[("a", text("ok")), ("old", num(bad))])]);
        assert_eq!(
            def.check(&value),
            Err(FieldError::BadCell {
                row: 0,
                column: "old".into(),
                error: Box::new(FieldError::NotFinite),
            })
        );
    }
}

#[test]
fn sdk_rows_unknown_cell_over_long_string_rejected() {
    let def = one_column();
    let long = "x".repeat(MAX_FIELD_STRING_BYTES + 1);
    for cell in [
        text(&long),
        CellValue::Choice(long.clone()),
        CellValue::Choices(vec!["ok".into(), long.clone()]),
        CellValue::Ref(long.clone()),
    ] {
        let value = rows(vec![row(&[("old", cell)])]);
        assert!(
            matches!(
                def.check(&value),
                Err(FieldError::BadCell { ref column, ref error, .. })
                    if column == "old" && matches!(**error, FieldError::TooLong { .. })
            ),
            "{value:?}"
        );
    }
    // Exactly at the limit is fine.
    let at_limit = rows(vec![row(&[(
        "old",
        text(&"x".repeat(MAX_FIELD_STRING_BYTES)),
    )])]);
    assert_eq!(def.check(&at_limit), Ok(()));
}

#[test]
fn sdk_rows_unknown_cell_time_segments_and_ref_are_checked() {
    let def = one_column();
    let check = |cell| def.check(&rows(vec![row(&[("old", cell)])]));
    assert!(matches!(
        check(CellValue::Time(1441)),
        Err(FieldError::BadCell { error, .. }) if *error == FieldError::TimeOutOfRange(1441)
    ));
    assert!(matches!(
        check(CellValue::Time(-1)),
        Err(FieldError::BadCell { error, .. }) if *error == FieldError::TimeOutOfRange(-1)
    ));
    assert_eq!(check(CellValue::Time(1440)), Ok(()));
    let segment = |minutes| Segment {
        label: "s".into(),
        minutes,
    };
    assert!(matches!(
        check(CellValue::Segments(vec![segment(MAX_SEGMENT_MINUTES + 1)])),
        Err(FieldError::BadCell { error, .. }) if matches!(*error, FieldError::SegmentTooLong { .. })
    ));
    assert!(matches!(
        check(CellValue::Segments(vec![segment(1); MAX_SEGMENTS + 1])),
        Err(FieldError::BadCell { error, .. }) if matches!(*error, FieldError::TooManySegments { .. })
    ));
    assert_eq!(
        check(CellValue::Segments(vec![
            segment(MAX_SEGMENT_MINUTES);
            MAX_SEGMENTS
        ])),
        Ok(())
    );
    assert!(matches!(
        check(CellValue::Ref(String::new())),
        Err(FieldError::BadCell { error, .. }) if *error == FieldError::EmptyRef
    ));
    // The kinds without a limit pass.
    for ok in [
        CellValue::Flag(true),
        CellValue::Duration(u32::MAX),
        CellValue::Day(Date::new(2026, 10, 12).unwrap()),
        num(1e300),
    ] {
        assert_eq!(check(ok), Ok(()));
    }
}

#[test]
fn sdk_rows_repeated_undeclared_cell_key_is_rejected() {
    let def = one_column();
    let value = rows(vec![
        row(&[("a", text("1"))]),
        row(&[("a", text("1")), ("old", num(1.0)), ("old", num(2.0))]),
    ]);
    assert_eq!(
        def.check(&value),
        Err(FieldError::DuplicateCell {
            row: 1,
            column: "old".into()
        })
    );
}

#[test]
fn sdk_rows_normalise_orders_cells_by_column_then_unknown_last() {
    let spec = Kind::rows()
        .column(ColumnDef::new("a", CellKind::text()))
        .column(ColumnDef::new("b", CellKind::text()))
        .column(ColumnDef::new("c", CellKind::text()));
    let mut rows = vec![
        row(&[
            ("z_old", num(1.0)),
            ("c", text("3")),
            ("a_old", num(2.0)),
            ("a", text("1")),
        ]),
        row(&[("b", text("2"))]),
        Row::new(),
    ];
    spec.normalise(&mut rows);
    let keys = |r: &Row| r.cells.iter().map(|c| c.key.clone()).collect::<Vec<_>>();
    assert_eq!(keys(&rows[0]), ["a", "c", "z_old", "a_old"]);
    assert_eq!(keys(&rows[1]), ["b"]);
    assert!(rows[2].cells.is_empty());
    // Values travel with their keys.
    assert_eq!(rows[0].get("c"), Some(&text("3")));
    // Idempotent.
    let once = rows.clone();
    spec.normalise(&mut rows);
    assert_eq!(rows, once);
}

#[test]
fn sdk_rows_exactly_at_the_limits_is_ok() {
    // max_rows rows and MAX_ROWS rows.
    let two = rows((0..2).map(|_| row(&[("grade", text("x"))])).collect());
    assert_eq!(climbs(&[], Some(2)).check(&two), Ok(()));
    let all = rows(
        (0..MAX_ROWS)
            .map(|_| row(&[("grade", text("x"))]))
            .collect(),
    );
    assert_eq!(climbs(&[], None).check(&all), Ok(()));
    assert_eq!(climbs(&[], Some(10_000)).check(&all), Ok(()));
    assert_eq!(climbs(&[], Some(MAX_ROWS as u32)).check(&all), Ok(()));
    // MAX_COLUMNS columns.
    let mut wide = Kind::rows();
    for i in 0..MAX_COLUMNS {
        wide = wide.column(ColumnDef::new(format!("c{i}"), CellKind::text()));
    }
    assert_eq!(
        manifest_with(FieldDef::new("r", wide, Phase::Both)).validate(),
        Ok(())
    );
    // max_rows of exactly MAX_ROWS in a manifest.
    assert_eq!(
        manifest_with(climbs(&[], Some(MAX_ROWS as u32))).validate(),
        Ok(())
    );
    // A 32-byte keyword.
    let base = || Info::new("p", "P", "1").hooks([Hook::Parse]);
    assert_eq!(base().parse_keywords(["x".repeat(32)]).validate(), Ok(()));
}

#[test]
fn sdk_rows_encoded_size_exactly_at_the_limit_is_ok() {
    let def = one_column();
    let build = |extra: usize| {
        let mut cells = vec!["x".repeat(3800); 17];
        let mut rest = MAX_VALUE_BYTES + extra - encoded_len(&cells);
        for cell in &mut cells {
            let pad = rest.min(MAX_FIELD_STRING_BYTES - cell.len());
            cell.push_str(&"x".repeat(pad));
            rest -= pad;
        }
        assert_eq!(rest, 0);
        cells
    };
    fn encoded_len(cells: &[String]) -> usize {
        let value = rows(cells.iter().map(|c| row(&[("a", text(c))])).collect());
        serde_json::to_vec(&value).unwrap().len()
    }
    let value = |cells: &[String]| rows(cells.iter().map(|c| row(&[("a", text(c))])).collect());

    let at_limit = build(0);
    assert_eq!(encoded_len(&at_limit), MAX_VALUE_BYTES);
    assert_eq!(def.check(&value(&at_limit)), Ok(()));

    let over = build(1);
    assert_eq!(encoded_len(&over), MAX_VALUE_BYTES + 1);
    assert_eq!(
        def.check(&value(&over)),
        Err(FieldError::ValueTooLarge {
            max: MAX_VALUE_BYTES
        })
    );
}

#[test]
fn sdk_rows_cells_are_checked_by_their_column() {
    let def = climbs(&[], None);
    let bad_choice = rows(vec![row(&[
        ("grade", text("6a")),
        ("status", CellValue::Choice("flash".into())),
    ])]);
    assert_eq!(
        def.check(&bad_choice),
        Err(FieldError::BadCell {
            row: 0,
            column: "status".into(),
            error: Box::new(FieldError::NotAnOption("flash".into())),
        })
    );
    let wrong_kind = rows(vec![row(&[("grade", num(6.0))])]);
    assert!(matches!(
        def.check(&wrong_kind),
        Err(FieldError::BadCell { row: 0, error, .. }) if matches!(*error, FieldError::WrongKind { .. })
    ));
    let off_step = rows(vec![row(&[("grade", text("6a")), ("count", num(1.5))])]);
    assert!(matches!(
        def.check(&off_step),
        Err(FieldError::BadCell { error, .. }) if matches!(*error, FieldError::OffStep { .. })
    ));
}

#[test]
fn sdk_rows_a_column_may_not_appear_twice_in_a_row() {
    let def = climbs(&[], None);
    let value = rows(vec![row(&[("grade", text("6a")), ("grade", text("6b"))])]);
    assert_eq!(
        def.check(&value),
        Err(FieldError::DuplicateCell {
            row: 0,
            column: "grade".into()
        })
    );
}

#[test]
fn sdk_rows_value_is_limited_in_encoded_size() {
    let def = FieldDef::new(
        "r",
        Kind::rows().column(ColumnDef::new("a", CellKind::text())),
        Phase::Both,
    );
    // 50 rows of 2000 bytes: each cell is within 4096 bytes, the value is not
    // within 64 KiB.
    let big = "x".repeat(2000);
    let value = rows((0..50).map(|_| row(&[("a", text(&big))])).collect());
    assert_eq!(
        def.check(&value),
        Err(FieldError::ValueTooLarge {
            max: MAX_VALUE_BYTES
        })
    );
}

#[test]
fn sdk_rows_strings_in_cells_stay_within_4096_bytes() {
    let def = climbs(&[], None);
    let value = rows(vec![row(&[("grade", text(&"x".repeat(4097)))])]);
    assert!(matches!(
        def.check(&value),
        Err(FieldError::BadCell { error, .. }) if matches!(*error, FieldError::TooLong { .. })
    ));
}

#[test]
fn sdk_rows_manifest_limits() {
    let ok = manifest_with(climbs(&["grade"], Some(10)));
    assert_eq!(ok.validate(), Ok(()));

    let no_columns = manifest_with(FieldDef::new("r", Kind::rows(), Phase::Both));
    assert!(matches!(
        no_columns.validate(),
        Err(ManifestError::InvalidRows { .. })
    ));

    let mut wide = Kind::rows();
    for i in 0..=MAX_COLUMNS {
        wide = wide.column(ColumnDef::new(format!("c{i}"), CellKind::text()));
    }
    let too_wide = manifest_with(FieldDef::new("r", wide, Phase::Both));
    assert!(matches!(
        too_wide.validate(),
        Err(ManifestError::InvalidRows { .. })
    ));

    let duplicate = Kind::rows()
        .column(ColumnDef::new("a", CellKind::text()))
        .column(ColumnDef::new("a", CellKind::Day));
    assert!(matches!(
        manifest_with(FieldDef::new("r", duplicate, Phase::Both)).validate(),
        Err(ManifestError::InvalidRows { .. })
    ));

    let unknown_unique = Kind::rows()
        .column(ColumnDef::new("a", CellKind::text()))
        .unique(["b"]);
    assert!(matches!(
        manifest_with(FieldDef::new("r", unknown_unique, Phase::Both)).validate(),
        Err(ManifestError::InvalidRows { .. })
    ));

    assert!(matches!(
        manifest_with(climbs(&[], Some(0))).validate(),
        Err(ManifestError::InvalidRows { .. })
    ));
    assert!(matches!(
        manifest_with(climbs(&[], Some(MAX_ROWS as u32 + 1))).validate(),
        Err(ManifestError::InvalidRows { .. })
    ));
}

#[test]
fn sdk_rows_column_default_must_fit_the_column() {
    let spec = |default| {
        Kind::rows().column(
            ColumnDef::new("status", CellKind::choice(["sent", "project"])).default(default),
        )
    };
    let ok = manifest_with(FieldDef::new(
        "r",
        spec(CellValue::Choice("sent".into())),
        Phase::Both,
    ));
    assert_eq!(ok.validate(), Ok(()));
    let bad = manifest_with(FieldDef::new(
        "r",
        spec(CellValue::Choice("flash".into())),
        Phase::Both,
    ));
    assert!(matches!(
        bad.validate(),
        Err(ManifestError::InvalidRows { .. })
    ));
}

#[test]
fn sdk_rows_serialise_as_objects_keyed_by_column() {
    let value = rows(vec![row(&[
        ("level", text("Bloodbath")),
        ("level_id", num(10_565_740.0)),
        ("start", num(0.0)),
    ])]);
    let json = serde_json::to_string(&value).unwrap();
    assert_eq!(
        json,
        r#"{"rows":[{"level":{"text":"Bloodbath"},"level_id":{"number":10565740.0},"start":{"number":0.0}}]}"#
    );
    assert_eq!(serde_json::from_str::<FieldValue>(&json).unwrap(), value);
    // Cell order is the JSON order, not alphabetical.
    let reordered: Row = serde_json::from_str(r#"{"z":{"flag":true},"a":{"flag":false}}"#).unwrap();
    assert_eq!(reordered.cells[0].key, "z");
}

#[test]
fn sdk_rows_cell_values_convert_into_field_values() {
    assert_eq!(FieldValue::from(CellValue::Time(90)), FieldValue::Time(90));
    assert_eq!(
        FieldValue::from(CellValue::Choices(vec!["a".into()])),
        FieldValue::Choices(vec!["a".into()])
    );
}

// ---- number step ----

fn stepped(min: Option<f64>, step: f64) -> FieldDef {
    let mut spec = Kind::number().step(step);
    spec.min = min;
    FieldDef::new("n", spec, Phase::Both)
}

#[test]
fn sdk_step_values_lie_on_the_grid_from_min() {
    let def = stepped(Some(1.0), 0.5);
    for ok in [1.0, 1.5, 7.0, 10.5] {
        assert_eq!(def.check(&FieldValue::Number(ok)), Ok(()), "{ok}");
    }
    for bad in [1.25, 2.1] {
        assert!(
            matches!(
                def.check(&FieldValue::Number(bad)),
                Err(FieldError::OffStep { .. })
            ),
            "{bad}"
        );
    }
}

#[test]
fn sdk_step_without_min_counts_from_zero() {
    let def = stepped(None, 5.0);
    assert_eq!(def.check(&FieldValue::Number(-10.0)), Ok(()));
    assert_eq!(def.check(&FieldValue::Number(35.0)), Ok(()));
    assert!(matches!(
        def.check(&FieldValue::Number(3.0)),
        Err(FieldError::OffStep { .. })
    ));
}

#[test]
fn sdk_step_tolerates_floating_point_noise() {
    let def = stepped(Some(0.0), 0.1);
    assert_eq!(def.check(&FieldValue::Number(0.1 + 0.2)), Ok(()));
    assert_eq!(def.check(&FieldValue::Number(0.3 + 1e-12)), Ok(()));
    assert!(matches!(
        def.check(&FieldValue::Number(0.3 + 1e-6)),
        Err(FieldError::OffStep { .. })
    ));
}

#[test]
fn sdk_step_must_be_finite_and_positive_in_the_manifest() {
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let info = manifest_with(stepped(None, bad));
        assert!(
            matches!(info.validate(), Err(ManifestError::InvalidStep { .. })),
            "{bad}"
        );
    }
    assert_eq!(manifest_with(stepped(Some(1.0), 1.0)).validate(), Ok(()));
}

// ---- time ----

#[test]
fn sdk_time_is_minutes_from_midnight_up_to_24_00() {
    let def = FieldDef::new("t", Kind::time(), Phase::Both);
    for ok in [0, 1, 1439, 1440] {
        assert_eq!(def.check(&FieldValue::Time(ok)), Ok(()), "{ok}");
    }
    for bad in [-1, 1441, 5000] {
        assert_eq!(
            def.check(&FieldValue::Time(bad)),
            Err(FieldError::TimeOutOfRange(bad))
        );
    }
    assert!(matches!(
        def.check(&FieldValue::Number(5.0)),
        Err(FieldError::WrongKind { .. })
    ));
}

// ---- choices ----

#[test]
fn sdk_choices_must_be_a_distinct_subset_of_the_options() {
    let def = FieldDef::new("days", Kind::choices(["mon", "tue", "wed"]), Phase::Both);
    let v = |xs: &[&str]| FieldValue::Choices(xs.iter().map(|s| s.to_string()).collect());
    assert_eq!(def.check(&v(&[])), Ok(()));
    assert_eq!(def.check(&v(&["wed", "mon"])), Ok(()));
    assert_eq!(
        def.check(&v(&["mon", "sun"])),
        Err(FieldError::NotAnOption("sun".into()))
    );
    assert_eq!(
        def.check(&v(&["mon", "mon"])),
        Err(FieldError::DuplicateChoice("mon".into()))
    );
    assert!(matches!(
        def.check(&FieldValue::Choice("mon".into())),
        Err(FieldError::WrongKind {
            expected: "choices",
            found: "choice"
        })
    ));
}

#[test]
fn sdk_choices_options_are_validated_like_choice() {
    for options in [vec![], vec!["a", "a"], vec!["a", " "]] {
        let info = manifest_with(FieldDef::new("c", Kind::choices(options), Phase::Both));
        assert!(matches!(
            info.validate(),
            Err(ManifestError::InvalidChoice { .. })
        ));
    }
    assert_eq!(
        manifest_with(FieldDef::new("c", Kind::choices(["a", "b"]), Phase::Both)).validate(),
        Ok(())
    );
}

// ---- duration spec ----

#[test]
fn sdk_duration_spec_bounds_apply_in_seconds() {
    let def = FieldDef::new(
        "pace",
        Kind::duration().unit("/km").range(120, 1200),
        Phase::Both,
    );
    assert_eq!(def.check(&FieldValue::Duration(340)), Ok(()));
    assert!(matches!(
        def.check(&FieldValue::Duration(60)),
        Err(FieldError::BelowMin { .. })
    ));
    assert!(matches!(
        def.check(&FieldValue::Duration(1201)),
        Err(FieldError::AboveMax { .. })
    ));
    // No bounds: anything fits.
    let free = FieldDef::new("d", Kind::duration(), Phase::Both);
    assert_eq!(free.check(&FieldValue::Duration(u32::MAX)), Ok(()));
}

#[test]
fn sdk_duration_spec_min_must_not_exceed_max() {
    let info = manifest_with(FieldDef::new(
        "d",
        Kind::duration().range(10, 5),
        Phase::Both,
    ));
    assert!(matches!(
        info.validate(),
        Err(ManifestError::InvalidRange { .. })
    ));
    assert_eq!(
        manifest_with(FieldDef::new(
            "d",
            Kind::duration().range(5, 5),
            Phase::Both
        ))
        .validate(),
        Ok(())
    );
}

#[test]
fn sdk_duration_spec_defaults_to_seconds_and_switches_to_minutes() {
    assert_eq!(Kind::duration().precision, DurationPrecision::Seconds);
    assert_eq!(
        Kind::duration().minutes().precision,
        DurationPrecision::Minutes
    );
}

#[test]
fn sdk_ref_and_text_kinds() {
    let r = FieldDef::new("r", Kind::reference("gd/levels"), Phase::Both);
    assert_eq!(r.check(&FieldValue::Ref("abc".into())), Ok(()));
    assert_eq!(
        r.check(&FieldValue::Ref(String::new())),
        Err(FieldError::EmptyRef)
    );
    let t = FieldDef::new("t", Kind::text().multiline(), Phase::Both);
    assert_eq!(t.check(&FieldValue::Text("a\nb".into())), Ok(()));
    assert_eq!(
        Kind::from(Kind::text().multiline()),
        Kind::Text(TextSpec { multiline: true })
    );
}

// ---- defaults, help ----

#[test]
fn sdk_default_only_on_settings() {
    let with_default = |def: FieldDef| def.default(FieldValue::Number(3.0));
    let setting = FieldDef::setting("n", Kind::number().range(1.0, 5.0));
    assert_eq!(
        settings_manifest(with_default(setting.clone())).validate(),
        Ok(())
    );

    // On an item type, an extension or a collection it is refused.
    let item_field = with_default(FieldDef::new("n", Kind::number(), Phase::Both));
    assert!(matches!(
        manifest_with(item_field.clone()).validate(),
        Err(ManifestError::InvalidDefault { .. })
    ));
    let ext = Info::new("p", "P", "1")
        .extension(
            ExtensionDef::new("e")
                .applies_to(["*"])
                .field_def(item_field.clone()),
        )
        .hooks([Hook::Timing]);
    assert!(matches!(
        ext.validate(),
        Err(ManifestError::InvalidDefault { .. })
    ));
    let coll = Info::new("p", "P", "1")
        .collection(CollectionDef::new("c", "C", "n").field_def(item_field));
    assert!(matches!(
        coll.validate(),
        Err(ManifestError::InvalidDefault { .. })
    ));

    // A default must pass the field's check.
    let out_of_range =
        FieldDef::setting("n", Kind::number().range(1.0, 5.0)).default(FieldValue::Number(9.0));
    assert!(matches!(
        settings_manifest(out_of_range).validate(),
        Err(ManifestError::InvalidDefault { .. })
    ));
    let wrong_kind = FieldDef::setting("n", Kind::number()).default(FieldValue::Text("x".into()));
    assert!(matches!(
        settings_manifest(wrong_kind).validate(),
        Err(ManifestError::InvalidDefault { .. })
    ));
}

#[test]
fn sdk_help_and_placeholder_are_limited() {
    let ok = FieldDef::setting("n", Kind::number())
        .help("h".repeat(MAX_HELP_BYTES))
        .placeholder("p");
    assert_eq!(settings_manifest(ok).validate(), Ok(()));
    let long_help = FieldDef::setting("n", Kind::number()).help("h".repeat(MAX_HELP_BYTES + 1));
    assert!(matches!(
        settings_manifest(long_help).validate(),
        Err(ManifestError::HelpTooLong { .. })
    ));
    let long_ph =
        FieldDef::setting("n", Kind::number()).placeholder("p".repeat(MAX_HELP_BYTES + 1));
    assert!(matches!(
        settings_manifest(long_ph).validate(),
        Err(ManifestError::HelpTooLong { .. })
    ));
    let col = Kind::rows()
        .column(ColumnDef::new("a", CellKind::text()).help("h".repeat(MAX_HELP_BYTES + 1)));
    assert!(matches!(
        settings_manifest(FieldDef::setting("r", col)).validate(),
        Err(ManifestError::HelpTooLong { .. })
    ));
}

// ---- number range in manifests ----

#[test]
fn sdk_number_range_is_validated() {
    let bad = FieldDef::new("n", Kind::number().range(5.0, 1.0), Phase::Both);
    assert!(matches!(
        manifest_with(bad).validate(),
        Err(ManifestError::InvalidRange { .. })
    ));
    let nan = FieldDef::new("n", Kind::number().min(f64::NAN), Phase::Both);
    assert!(matches!(
        manifest_with(nan).validate(),
        Err(ManifestError::InvalidRange { .. })
    ));
}

// ---- hooks, collections, commands, history ----

#[test]
fn sdk_hooks_cross_check() {
    let ext = ExtensionDef::new("e").applies_to(["*"]);
    let base = || Info::new("p", "P", "1");

    let missing = base().extension(ext.clone());
    assert_eq!(
        missing.validate(),
        Err(ManifestError::MissingHook {
            hook: Hook::Timing,
            because: "an extension"
        })
    );
    assert_eq!(
        base().extension(ext).hooks([Hook::Timing]).validate(),
        Ok(())
    );

    let command = CommandDef::new("c", "Do it");
    assert_eq!(
        base().command(command.clone()).validate(),
        Err(ManifestError::MissingHook {
            hook: Hook::Command,
            because: "a command"
        })
    );
    assert_eq!(
        base().command(command).hooks([Hook::Command]).validate(),
        Ok(())
    );

    assert_eq!(
        base().parse_keywords(["gd"]).validate(),
        Err(ManifestError::MissingHook {
            hook: Hook::Parse,
            because: "parse keywords"
        })
    );
    assert_eq!(
        base()
            .parse_keywords(["gd"])
            .hooks([Hook::Parse])
            .validate(),
        Ok(())
    );

    // A plugin with no extensions needs no hooks at all.
    assert_eq!(base().validate(), Ok(()));
}

#[test]
fn sdk_repeated_hooks_are_rejected() {
    let info = Info::new("p", "P", "1").hooks([Hook::Check, Hook::Plan, Hook::Check]);
    assert_eq!(
        info.validate(),
        Err(ManifestError::DuplicateId {
            what: "hook",
            id: "Check".into()
        })
    );
    assert_eq!(
        Info::new("p", "P", "1")
            .hooks([Hook::Check, Hook::Plan])
            .validate(),
        Ok(())
    );
}

#[test]
fn sdk_hooks_manifest_copies_the_trait_const() {
    struct P;
    impl Plugin for P {
        const HOOKS: &'static [Hook] = &[Hook::Timing, Hook::Check];
        fn describe() -> Info {
            Info::new("p", "P", "1")
                .extension(ExtensionDef::new("e").applies_to(["*"]))
                .hooks([Hook::Upgrade])
        }
    }
    assert_eq!(P::manifest().hooks, [Hook::Timing, Hook::Check]);
    assert_eq!(P::manifest().validate(), Ok(()));
    // Defaults contribute nothing.
    let day = Date::new(2026, 10, 12).unwrap();
    let ctx = Context::new(day, 0, day, vec![], vec![]);
    assert!(P::check(&ctx).is_empty());
    assert!(P::summarize(&ctx, &View::week_of(day)).is_empty());
    assert!(P::parse(&ParseInput {
        text: String::new(),
        today: day,
        now: 0,
        selected: day,
        core: CoreReading {
            date: day,
            planned: None,
            words: vec![]
        },
        settings: vec![],
    })
    .is_empty());
    let stored = Stored {
        owner: Owner::Setting,
        key: "k".into(),
        value: FieldValue::Flag(true),
    };
    assert_eq!(P::upgrade(&[stored.clone(), stored]), [None, None]);
    let inv = Invocation {
        command: "x".into(),
        item: None,
        day: None,
        ctx,
    };
    assert!(P::prepare(&inv).is_err());
}

#[test]
fn sdk_collections_are_validated() {
    let collection = || {
        CollectionDef::new("levels", "Levels", "name")
            .field("name", Kind::text())
            .field("level_id", Kind::number().min(1.0).step(1.0))
            .unique(["level_id"])
    };
    let base = || Info::new("gd", "GD", "1");
    let info = base().collection(collection());
    assert_eq!(info.collections[0].id, "gd/levels");
    assert_eq!(info.validate(), Ok(()));

    let bad_title =
        base().collection(CollectionDef::new("l", "L", "missing").field("name", Kind::text()));
    assert!(matches!(
        bad_title.validate(),
        Err(ManifestError::InvalidCollection { .. })
    ));
    let bad_unique = base().collection(collection().unique(["nope"]));
    assert!(matches!(
        bad_unique.validate(),
        Err(ManifestError::InvalidCollection { .. })
    ));
    let zero = base().collection(collection().max_entries(0));
    assert!(matches!(
        zero.validate(),
        Err(ManifestError::InvalidCollection { .. })
    ));
    let huge = base().collection(collection().max_entries(10_001));
    assert!(matches!(
        huge.validate(),
        Err(ManifestError::InvalidCollection { .. })
    ));
    let twice = base().collection(collection()).collection(collection());
    assert!(matches!(
        twice.validate(),
        Err(ManifestError::DuplicateId { .. })
    ));
    let foreign = base().collection(collection().tap_id("other/levels"));
    assert!(matches!(
        foreign.validate(),
        Err(ManifestError::ForeignId { .. })
    ));

    assert_eq!(base().reads("other/levels").validate(), Ok(()));
    assert!(matches!(
        base().reads("levels").validate(),
        Err(ManifestError::InvalidTypeRef { .. })
    ));
}

trait TapId {
    fn tap_id(self, id: &str) -> Self;
}

impl TapId for CollectionDef {
    fn tap_id(mut self, id: &str) -> Self {
        self.id = id.to_owned();
        self
    }
}

#[test]
fn sdk_parse_keywords_and_commands_are_validated() {
    let base = || Info::new("p", "P", "1").hooks([Hook::Parse, Hook::Command]);
    assert_eq!(base().parse_keywords(["gd", "geometry"]).validate(), Ok(()));
    assert_eq!(base().parse_keywords(["gd2", "42"]).validate(), Ok(()));
    // Lower case letters and digits only: no spaces, punctuation or capitals.
    for bad in [
        "GD",
        " ",
        &"x".repeat(33),
        "two words",
        "tag-x",
        "a.b",
        "go!",
        "Ünï",
    ] {
        assert!(matches!(
            base().parse_keywords([bad]).validate(),
            Err(ManifestError::InvalidKeyword(_))
        ));
    }
    let dup = base()
        .command(CommandDef::new("a", "A"))
        .command(CommandDef::new("a", "B"));
    assert!(matches!(
        dup.validate(),
        Err(ManifestError::DuplicateId { .. })
    ));
    let blank = base().command(CommandDef::new("a", " "));
    assert!(matches!(blank.validate(), Err(ManifestError::Empty { .. })));
    // A bad command keyword is reported by the keyword, not the command id.
    for bad in [" ", "Go", "two words", "x-y"] {
        let info = base().command(CommandDef::new("cmd", "C").keywords(["fine", bad]));
        assert_eq!(
            info.validate(),
            Err(ManifestError::InvalidKeyword(bad.into()))
        );
    }
    let ok = base().command(
        CommandDef::new("a", "A")
            .keywords(["go"])
            .target(CommandTarget::Day),
    );
    assert_eq!(ok.validate(), Ok(()));
}

#[test]
fn info_validate_upgrade_command_target_none() {
    let base = || Info::new("p", "P", "1").hooks([Hook::Command]);
    assert_eq!(UPGRADE_COMMAND, "upgrade");
    // The reserved command acts on nothing in particular.
    let ok = base().command(CommandDef::new(UPGRADE_COMMAND, "Migrate"));
    assert_eq!(ok.validate(), Ok(()));
    for target in [CommandTarget::Item, CommandTarget::Day] {
        let bad = base().command(CommandDef::new(UPGRADE_COMMAND, "Migrate").target(target));
        assert_eq!(bad.validate(), Err(ManifestError::UpgradeCommandTarget));
    }
    // Other commands keep their targets.
    let other = base().command(CommandDef::new("other", "Other").target(CommandTarget::Item));
    assert_eq!(other.validate(), Ok(()));
}

#[test]
fn sdk_history_ranges_append_or_replace() {
    let info = Info::new("p", "P", "1")
        .history(["a/b"], 7, 0)
        .history_range(["*"], 1, 1);
    assert_eq!(info.history.ranges.len(), 2);
    assert_eq!(info.validate(), Ok(()));
    let replaced = info.history(["c/d"], 3, 3);
    assert_eq!(replaced.history.ranges, [HistoryRange::new(["c/d"], 3, 3)]);

    let mut many = Info::new("p", "P", "1");
    for _ in 0..9 {
        many = many.history_range(["a/b"], 1, 1);
    }
    assert!(matches!(
        many.validate(),
        Err(ManifestError::TooManyHistoryRanges { .. })
    ));
    let bad = Info::new("p", "P", "1").history(["nonsense"], 1, 1);
    assert!(matches!(
        bad.validate(),
        Err(ManifestError::InvalidTypeRef { .. })
    ));
}

#[test]
fn sdk_limits_and_contract_version() {
    assert_eq!(diurna_sdk::CONTRACT_VERSION, "0.2.0");
    assert_eq!(
        (
            MAX_ROWS,
            MAX_COLUMNS,
            MAX_VALUE_BYTES,
            MAX_HELP_BYTES,
            MAX_ENTRIES
        ),
        (200, 16, 64 * 1024, 512, 1000)
    );
}

#[test]
fn sdk_warning_builders() {
    let day = Date::new(2026, 10, 12).unwrap();
    let w = Warning::item("i1", Severity::Warn, "m").at(FieldRef::row("climbs", 2));
    assert_eq!(w.item_id(), Some("i1"));
    assert_eq!(
        w.field,
        Some(FieldRef {
            key: "climbs".into(),
            row: Some(2)
        })
    );
    assert_eq!(
        Warning::day(day, Severity::Info, "m").subject,
        Subject::Day(day)
    );
    assert_eq!(Warning::plugin(Severity::Info, "m").item_id(), None);
}
