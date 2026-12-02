//! The `runs` field as rows: the write check, play time and the stats that
//! read them.

use super::*;

/// The owner of the `runs` field.
fn runs_owner() -> Owner {
    Owner::ItemType("geometry-dash/practice".into())
}

#[test]
fn gd_rows_pass_the_hosts_checks() {
    let rows = shorthand_rows("Bloodbath (40m): 0-52, 34-100; Sonic Wave: 12");
    assert_eq!(rows.len(), 3);
    let def = GeometryDash::manifest().item_types[0].fields[2].clone();
    assert_eq!(def.check(&FieldValue::Rows(rows)), Ok(()));
}

#[test]
fn gd_a_run_that_ends_before_it_starts_is_a_problem_under_its_end_cell() {
    let field = Field::new(
        "runs",
        FieldValue::Rows(vec![
            run_row(("Bloodbath", 0.0, 52.0, None)),
            run_row(("Bloodbath", 60.0, 40.0, None)),
        ]),
    );
    let problems = GeometryDash::validate(&runs_owner(), &field);
    assert_eq!(
        problems,
        [Problem::cell(1, "end", "A run can't end before it starts.")]
    );
    // A run that ends where it starts, and other fields, are fine.
    let ok = Field::new(
        "runs",
        FieldValue::Rows(vec![run_row(("Bloodbath", 40.0, 40.0, None))]),
    );
    assert!(GeometryDash::validate(&runs_owner(), &ok).is_empty());
    let other = Field::new("focus", FieldValue::Text("x".into()));
    assert!(GeometryDash::validate(&runs_owner(), &other).is_empty());
    diurna_host::validate::problems(&problems).expect("the host accepts the problems");
}

#[test]
fn gd_the_field_check_requires_a_level_and_a_run() {
    let def = crate::rows::def();
    let check = |row: Row| def.check(&FieldValue::Rows(vec![row]));
    assert!(check(ref_row("k", 0.0, 52.0, Some(40))).is_ok());
    // A level named as text is not a ref.
    let named = Row::new().cell("level", CellValue::Text("Bloodbath".into()));
    assert!(check(named).is_err());
    assert!(check(Row::new().cell("start", CellValue::Number(0.0))).is_err());
    // A level with only time on it (no run) is a row too.
    let time_only = Row::new()
        .cell("level", CellValue::Ref("k".into()))
        .cell("played", CellValue::Duration(40 * 60));
    assert!(check(time_only).is_ok());
    assert!(check(ref_row("k", 0.0, 120.0, None)).is_err());
}

#[test]
fn gd_a_levels_time_is_the_sum_of_played_over_its_rows() {
    let item = played_rows(
        "a",
        "2026-10-15",
        60,
        &[
            ("Bloodbath", 0.0, 52.0, Some(25)),
            ("Bloodbath", 34.0, 100.0, Some(10)),
            ("Sonic Wave", 0.0, 12.0, Some(20)),
        ],
    );
    let s = summarize(&ctx(vec![item]));
    assert!(
        value_of(&s, "Level: Bloodbath").ends_with("35m played"),
        "{s:?}"
    );
    assert!(
        value_of(&s, "Level: Sonic Wave").ends_with("20m played"),
        "{s:?}"
    );
}

#[test]
fn gd_a_lone_level_without_played_has_the_whole_session() {
    let item = played_rows("a", "2026-10-15", 55, &[("Bloodbath", 0.0, 52.0, None)]);
    let s = summarize(&ctx(vec![item]));
    assert!(
        value_of(&s, "Level: Bloodbath").ends_with("55m played"),
        "{s:?}"
    );
    // With several levels and no time on a row it is shared.
    let item = played_rows(
        "b",
        "2026-10-16",
        55,
        &[
            ("Bloodbath", 0.0, 52.0, None),
            ("Sonic Wave", 0.0, 12.0, Some(10)),
        ],
    );
    let s = summarize(&ctx(vec![item]));
    assert!(
        value_of(&s, "Level: Bloodbath").ends_with("time shared with other levels"),
        "{s:?}"
    );
}

#[test]
fn gd_rows_the_plugin_cannot_read_are_skipped_not_fatal() {
    let nameless = Row::new()
        .cell("start", CellValue::Number(0.0))
        .cell("end", CellValue::Number(90.0));
    let backwards = run_row(("Bloodbath", 60.0, 40.0, Some(5)));
    let good = run_row(("Bloodbath", 0.0, 52.0, None));
    let mut item = played_for("a", "2026-10-15", "", 30);
    item.data[0].actual[0].value = FieldValue::Rows(vec![nameless, backwards, good]);
    let s = summarize(&ctx(vec![item]));
    // The backwards row has no run but still counts its time.
    assert_eq!(
        value_of(&s, "Level: Bloodbath"),
        "best from 0 52%, longest run 52% (0\u{2013}52%), not completed, 5m played"
    );
}

#[test]
fn gd_stats_follow_view() {
    let items = vec![
        played_rows("a", "2026-10-13", 40, &[("Bloodbath", 0.0, 40.0, None)]),
        played_rows("b", "2026-10-20", 30, &[("Sonic Wave", 0.0, 12.0, None)]),
        played_rows(
            "c",
            "2026-10-22",
            50,
            &[("Sonic Wave", 0.0, 30.0, Some(45))],
        ),
    ];
    let c = ctx(items);
    let labels = |v: &View| -> Vec<(String, String)> {
        GeometryDash::summarize(&c, v)
            .into_iter()
            .map(|s| (s.label, s.value))
            .collect()
    };
    let level_labels = |v: &View| -> Vec<String> {
        labels(v)
            .into_iter()
            .map(|(l, _)| l)
            .filter(|l| l.starts_with("Level: "))
            .collect()
    };

    // The week of today holds the two Sonic Wave sessions.
    let week = View::week_of(c.today);
    assert_eq!(level_labels(&week), ["Level: Sonic Wave"]);
    let (label, value) = labels(&week).remove(0);
    assert_eq!(label, "GD sessions, this week");
    assert_eq!(value, "1h 20m of 1h 30m");
    let sonic = labels(&week)
        .into_iter()
        .find(|(l, _)| l == "Level: Sonic Wave")
        .map(|(_, v)| v)
        .expect("level line");
    assert!(sonic.starts_with("best from 0 30%"), "{sonic}");

    // The week before holds Bloodbath only.
    let last = View::week_of(d("2026-10-13"));
    assert_eq!(level_labels(&last), ["Level: Bloodbath"]);
    assert_eq!(labels(&last)[0].0, "GD sessions, in the week of 12 Oct");
    assert_eq!(labels(&last)[0].1, "40m of 45m");

    // One day.
    let day = view(ViewKind::Day, "2026-10-22", "2026-10-22");
    assert_eq!(labels(&day)[0].0, "GD sessions, on Thu 22 Oct");
    assert_eq!(level_labels(&day), ["Level: Sonic Wave"]);
    let sonic = labels(&day)
        .into_iter()
        .find(|(l, _)| l == "Level: Sonic Wave")
        .map(|(_, v)| v)
        .expect("level line");
    assert!(
        sonic.starts_with("best from 0 30%") && sonic.ends_with("45m played"),
        "{sonic}"
    );

    // The month holds both levels, most recently played first.
    assert_eq!(
        level_labels(&october()),
        ["Level: Sonic Wave", "Level: Bloodbath"]
    );
    assert_eq!(labels(&october())[0].0, "GD sessions, this month");

    // The current level does not depend on the view: it is where you stand.
    let current = |v: &View| {
        labels(v)
            .into_iter()
            .find(|(l, _)| l == "Current level")
            .map(|(_, v)| v)
    };
    assert_eq!(current(&last), current(&week));
    assert_eq!(current(&week).as_deref(), Some("Sonic Wave, best run 30%"));

    // A view with no sessions has no level lines.
    let empty = view(ViewKind::Week, "2026-11-02", "2026-11-08");
    assert!(level_labels(&empty).is_empty());
}

#[test]
fn gd_a_run_needs_its_end_and_a_start_without_an_end_is_refused() {
    let owner = runs_owner();
    let start_only = Row::new()
        .cell("level", CellValue::Ref("Bloodbath".into()))
        .cell("start", CellValue::Number(30.0));
    let time_only = Row::new()
        .cell("level", CellValue::Ref("Bloodbath".into()))
        .cell("played", CellValue::Duration(600));
    let end_only = Row::new()
        .cell("level", CellValue::Ref("Bloodbath".into()))
        .cell("end", CellValue::Number(30.0));
    let field = Field::new(
        "runs",
        FieldValue::Rows(vec![start_only, time_only, end_only]),
    );
    let problems = GeometryDash::validate(&owner, &field);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(
        (problems[0].row, problems[0].column.as_deref()),
        (Some(0), Some("end"))
    );
    diurna_host::validate::problems(&problems).expect("the host accepts the problems");
}

#[test]
fn gd_time_only_rows_count_for_play_time_and_not_for_runs() {
    let timed = |end: Option<f64>, minutes: u32| {
        let mut row = Row::new().cell("level", CellValue::Ref("Bloodbath".into()));
        if let Some(end) = end {
            row = row
                .cell("start", CellValue::Number(0.0))
                .cell("end", CellValue::Number(end));
        }
        row.cell("played", CellValue::Duration(minutes * 60))
    };
    // One session with a run and a time-only row, no actual span.
    let mut a = played_for("a", "2026-10-15", "", 30);
    a.actual = None;
    a.data[0].actual[0].value = FieldValue::Rows(vec![timed(Some(52.0), 10), timed(None, 25)]);
    let s = summarize(&ctx(vec![a]));
    assert_eq!(
        value_of(&s, "Level: Bloodbath"),
        "best from 0 52%, longest run 52% (0\u{2013}52%), not completed, 35m played"
    );
    // A session of only time-only rows is played, and has no best run.
    let mut b = played_for("b", "2026-10-16", "", 30);
    b.actual = None;
    b.data[0].actual[0].value = FieldValue::Rows(vec![timed(None, 25)]);
    let s = summarize(&ctx(vec![b]));
    assert_eq!(
        value_of(&s, "Level: Bloodbath"),
        "no run from 0% yet, not completed, 25m played"
    );
}

#[test]
fn gd_a_row_with_an_end_and_no_start_runs_from_zero_and_nothing_prefills_the_start() {
    // A new row starts empty, so time with no run is a level and a time.
    let info = GeometryDash::manifest();
    let FieldKind::Rows(spec) = &info.item_types[0].fields[2].kind else {
        panic!("runs is not rows");
    };
    assert!(spec.columns.iter().all(|c| c.default.is_none()));
    // A run needs only its end: 0 to 52.
    let row = Row::new()
        .cell("level", CellValue::Ref("Bloodbath".into()))
        .cell("end", CellValue::Number(52.0));
    let mut item = played_for("a", "2026-10-15", "", 30);
    item.data[0].actual[0].value = FieldValue::Rows(vec![row.clone()]);
    let s = summarize(&ctx(vec![item]));
    assert!(
        value_of(&s, "Level: Bloodbath").starts_with("best from 0 52%"),
        "{s:?}"
    );
    // The write check accepts it.
    let field = Field::new("runs", FieldValue::Rows(vec![row]));
    assert!(GeometryDash::validate(&runs_owner(), &field).is_empty());
}
