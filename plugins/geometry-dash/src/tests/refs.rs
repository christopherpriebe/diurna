//! Levels as entries of the level list: the manifest, stats, the planner and
//! the commands.

use super::*;

/// The Bloodbath and Sonic Wave entries of the level list.
fn two_levels(items: Vec<Item>) -> Context {
    with_levels(
        ctx(items),
        &[
            ("b", "Bloodbath", Some(10565740)),
            ("s", "Sonic Wave", None),
        ],
    )
}

#[test]
fn gd_manifest_levels_collection_and_ref_columns() {
    let info = GeometryDash::manifest();
    assert_eq!(info.validate(), Ok(()));
    let levels = &info.collections[0];
    assert_eq!(levels.id, LEVELS);
    assert_eq!(levels.label, "Levels");
    assert_eq!(levels.title, "name");
    assert_eq!(levels.unique, ["level_id"]);
    assert_eq!(levels.max_entries, 5000);
    let fields: Vec<_> = levels.fields.iter().map(|f| f.key.as_str()).collect();
    assert_eq!(fields, ["name", "level_id", "notes"]);
    assert_eq!(
        levels.fields[1].kind,
        FieldKind::from(Kind::number().min(1.0).max(1e12).step(1.0))
    );
    assert_eq!(
        levels.fields[1].help.as_deref(),
        Some("The ID shown in the game")
    );
    assert_eq!(
        levels.fields[2].kind,
        FieldKind::from(Kind::text().multiline())
    );

    // The run's level, the planned level and the current level are refs.
    let reference = Kind::reference(LEVELS);
    let session = &info.item_types[0];
    assert_eq!(session.fields[0].kind, reference);
    let FieldKind::Rows(spec) = &session.fields[2].kind else {
        panic!("runs is not rows");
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
            ("played", false)
        ]
    );
    assert_eq!(spec.columns[0].kind, CellKind::reference(LEVELS));
    let current = info
        .settings
        .iter()
        .find(|s| s.key == "current_level")
        .unwrap();
    assert_eq!(current.kind, reference);
    assert_eq!(current.default, None);

    // The one command: make a session's level the current one.
    let commands: Vec<_> = info
        .commands
        .iter()
        .map(|c| (c.id.as_str(), c.target))
        .collect();
    assert_eq!(commands, [("set_current_level", CommandTarget::Item)]);
    assert!(info.provides(Hook::Command) && !info.provides(Hook::Upgrade));
}

#[test]
fn gd_stats_by_level_ref() {
    // Two levels of one name told apart by their IDs, a ref to an entry that
    // is gone.
    let c = with_levels(
        ctx(vec![
            played_refs("a", "2026-10-13", 45, vec![ref_row("x", 0.0, 20.0, None)]),
            played_refs("b", "2026-10-14", 45, vec![ref_row("y", 0.0, 30.0, None)]),
            played_refs("c", "2026-10-15", 30, vec![ref_row("gone", 0.0, 9.0, None)]),
            played_refs("d", "2026-10-16", 45, vec![ref_row("y", 0.0, 40.0, None)]),
        ]),
        &[("x", "Bloodbath", Some(1)), ("y", "Bloodbath", Some(2))],
    );
    let stats = summarize(&c);
    let value = |label: &str| value_of(&stats, label);
    assert!(value("Level: Bloodbath #2").starts_with("best from 0 40%"));
    assert!(value("Level: Missing level").starts_with("best from 0 9%"));
    // The most recent three: #2, Missing level and the other Bloodbath.
    assert!(value("Level: Bloodbath #1").starts_with("best from 0 20%"));
    assert_eq!(
        value_of(&stats, "Current level"),
        "Bloodbath #2, best run 40%"
    );
}

#[test]
fn gd_planner_proposes_level_ref() {
    let mut items = Vec::new();
    for (i, (date, best)) in [
        ("2026-10-01", 52.0),
        ("2026-10-03", 50.0),
        ("2026-10-06", 51.0),
        ("2026-10-08", 52.0),
        ("2026-10-10", 49.0),
    ]
    .iter()
    .enumerate()
    {
        items.push(played_refs(
            &format!("s{i}"),
            date,
            45,
            vec![ref_row("b", 0.0, *best, None)],
        ));
    }
    let proposals = plan(&two_levels(items));
    let first = proposal(&proposals, "gd:2026-W43:1");
    assert_eq!(first.title, "Practice: Bloodbath");
    assert_eq!(
        plan_field(first, "level"),
        Some(&FieldValue::Ref("b".into()))
    );
    assert_eq!(
        plan_field(first, "focus"),
        Some(&FieldValue::Text("Push past 52% on Bloodbath".into()))
    );
    // The host accepts a ref to an entry of the list.
    assert_eq!(
        diurna_host::validate::proposals(&GeometryDash::manifest(), &proposals),
        Ok(())
    );
    // A level whose entry is gone cannot be referred to: the proposal has no level.
    let gone: Vec<Item> = (0..5)
        .map(|i| bloodbath(&format!("l{i}"), &format!("2026-10-{:02}", 1 + i), 40.0))
        .collect();
    let proposals = plan(&with_levels(ctx(gone), &[]));
    let first = proposal(&proposals, "gd:2026-W43:1");
    assert_eq!(plan_field(first, "level"), None);
}

#[test]
fn gd_set_current_level_command() {
    let c = two_levels(vec![played_refs(
        "a",
        "2026-10-13",
        45,
        vec![ref_row("b", 0.0, 20.0, None), ref_row("s", 0.0, 5.0, None)],
    )]);
    let run = |item: Option<Item>, c: &Context| {
        GeometryDash::prepare(&Invocation {
            command: "set_current_level".into(),
            item,
            day: None,
            ctx: c.clone(),
        })
    };
    // The session's last level becomes the current one.
    let prepared = run(Some(c.items[0].clone()), &c).unwrap();
    assert_eq!(prepared.summary, "Make Sonic Wave the current level");
    assert_eq!(
        prepared.edits,
        [Edit::SetSetting(Field::new(
            "current_level",
            FieldValue::Ref("s".into())
        ))]
    );
    // Nothing selected, another type, no level, a level whose entry is gone.
    assert_eq!(run(None, &c).unwrap_err(), "Select a GD session first.");
    assert_eq!(
        run(Some(night("2026-10-13", 1380, 1860)), &c).unwrap_err(),
        "Select a GD session first."
    );
    let none = session("p", "2026-10-20", "x");
    assert_eq!(
        run(Some(none), &c).unwrap_err(),
        "This session has no level yet."
    );
    let gone = with_levels(
        ctx(vec![played_rows(
            "l",
            "2026-10-13",
            45,
            &[("Bloodbath", 0.0, 20.0, None)],
        )]),
        &[],
    );
    let message = run(Some(gone.items[0].clone()), &gone).unwrap_err();
    assert!(
        message.contains("no longer in your level list"),
        "{message}"
    );
    // A session planned on a level with no runs counts by its plan.
    let mut planned = session("q", "2026-10-20", "x");
    planned.data[0].plan[0].value = FieldValue::Ref("b".into());
    planned.actual = Some(Span::new(1020, 1065));
    let with_plan = two_levels(vec![planned.clone()]);
    let prepared = run(Some(planned), &with_plan).unwrap();
    assert_eq!(prepared.summary, "Make Bloodbath the current level");
}

#[test]
fn gd_levels_share_one_label_rule_in_stats_and_proposals() {
    // Two Bloodbaths; only one is played in the view. Stats and the proposal
    // for the current level both say which one.
    let c = with_levels(
        ctx_with(
            vec![played_refs(
                "a",
                "2026-10-13",
                45,
                vec![ref_row("y", 0.0, 30.0, None)],
            )],
            vec![Field::new("current_level", FieldValue::Ref("y".into()))],
        ),
        &[("x", "Bloodbath", Some(1)), ("y", "Bloodbath", Some(2))],
    );
    let stats = summarize(&c);
    assert!(
        stats.iter().any(|s| s.label == "Level: Bloodbath #2"),
        "{stats:?}"
    );
    assert_eq!(
        value_of(&stats, "Current level"),
        "Bloodbath #2, best run 30%"
    );
    let proposals = plan(&c);
    assert_eq!(
        proposal(&proposals, "gd:2026-W43:1").title,
        "Practice: Bloodbath #2"
    );
}

#[test]
fn gd_levels_with_the_same_name_and_no_id_get_a_number() {
    let c = with_levels(
        ctx(vec![
            played_refs("a", "2026-10-13", 45, vec![ref_row("u2", 0.0, 30.0, None)]),
            played_refs("b", "2026-10-14", 45, vec![ref_row("u1", 0.0, 20.0, None)]),
            played_refs("c", "2026-10-15", 45, vec![ref_row("s", 0.0, 9.0, None)]),
        ]),
        &[
            ("u1", "Deadlocked", None),
            ("u2", "Deadlocked", None),
            ("s", "Sonic Wave", None),
        ],
    );
    let stats = summarize(&c);
    let labels: Vec<_> = stats.iter().map(|s| s.label.as_str()).collect();
    assert!(labels.contains(&"Level: Deadlocked (1)"), "{labels:?}");
    assert!(labels.contains(&"Level: Deadlocked (2)"), "{labels:?}");
    assert!(labels.contains(&"Level: Sonic Wave"), "{labels:?}");
}
