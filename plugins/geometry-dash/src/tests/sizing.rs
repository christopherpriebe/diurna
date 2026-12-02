//! How many sessions a week gets and how long, from the trend of the best
//! run from 0 on the current level.

use super::*;

/// Practice days Tue, Thu, Sat and Sun, so that a fourth session fits.
fn four_days() -> Vec<Field> {
    vec![choices("practice_days", &["Tue", "Thu", "Sat", "Sun"])]
}

/// The length of a proposal, in minutes.
fn minutes_of(p: &Proposal) -> i32 {
    p.planned.duration()
}

/// The `focus` a proposal fills in, if any.
fn focus_of(p: &Proposal) -> Option<&str> {
    match plan_field(p, "focus") {
        Some(FieldValue::Text(t)) => Some(t.as_str()),
        _ => None,
    }
}

#[test]
fn gd_without_any_session_played_the_usual_week_is_proposed() {
    let proposals = plan(&ctx(vec![]));
    let week = in_week(&proposals, "2026-W43");
    assert_eq!(week.len(), 3);
    assert!(week.iter().all(|p| minutes_of(p) == 45));
    assert!(
        week[0]
            .reason
            .contains("No sessions with a run from 0% logged yet"),
        "{}",
        week[0].reason
    );
}

#[test]
fn gd_while_progressing_the_target_week_is_kept() {
    let proposals = plan(&ctx_with(progressing(), four_days()));
    let week = in_week(&proposals, "2026-W43");
    assert_eq!(week.len(), 3, "the target, not more: {week:?}");
    assert!(week.iter().all(|p| minutes_of(p) == 45));
    assert!(week.iter().all(|p| focus_of(p).is_none()));
    assert!(
        week[0]
            .reason
            .starts_with("2 new bests in the last 4 sessions (best 52%)"),
        "{}",
        week[0].reason
    );
}

#[test]
fn gd_when_the_best_run_stalls_there_are_more_and_longer_sessions() {
    let proposals = plan(&ctx_with(stalled(), four_days()));
    let week = in_week(&proposals, "2026-W43");
    assert_eq!(week.len(), 4, "one more than the target of 3");
    // 45 minutes plus a quarter, to the nearest 5.
    assert!(week.iter().all(|p| minutes_of(p) == 55), "{week:?}");
    assert!(
        week[0].reason.starts_with(
            "Best run 52% on Bloodbath has not moved in the last 4 sessions: 4 sessions of 55 min"
        ),
        "{}",
        week[0].reason
    );
}

#[test]
fn gd_a_stalled_week_gives_its_first_session_a_focus_on_the_best_run() {
    let proposals = plan(&ctx_with(stalled(), four_days()));
    let week = in_week(&proposals, "2026-W43");
    assert_eq!(focus_of(week[0]), Some("Push past 52% on Bloodbath"));
    assert!(week[1..].iter().all(|p| focus_of(p).is_none()));
    assert!(
        week[0]
            .reason
            .ends_with("the first with the focus \"Push past 52% on Bloodbath\"."),
        "{}",
        week[0].reason
    );
    // Next week gets one too.
    let next = in_week(&proposals, "2026-W44");
    assert_eq!(focus_of(next[0]), Some("Push past 52% on Bloodbath"));
}

#[test]
fn gd_the_focus_goes_on_the_first_session_proposed_not_the_first_slot() {
    // Wednesday: Tuesday's slot is behind us, so Thursday's is the first.
    let c = ctx_on("2026-10-21", 480, stalled(), four_days());
    let proposals = plan(&c);
    let week = in_week(&proposals, "2026-W43");
    assert_eq!(week[0].key, "gd:2026-W43:2");
    assert!(focus_of(week[0]).is_some());
    assert!(week[1..].iter().all(|p| focus_of(p).is_none()));
}

#[test]
fn gd_a_stall_focus_already_in_the_week_is_not_given_twice() {
    let mut mine = session("mine", "2026-10-19", "Bloodbath");
    mine.data[0].plan.push(Field::new(
        "focus",
        FieldValue::Text("Push past 40% on Bloodbath".into()),
    ));
    let mut items = stalled();
    items.push(mine);
    let proposals = plan(&ctx_with(items, four_days()));
    assert!(in_week(&proposals, "2026-W43")
        .iter()
        .all(|p| focus_of(p).is_none()));
}

#[test]
fn gd_a_focus_the_user_reworded_on_an_accepted_session_still_counts() {
    let first = plan(&ctx_with(stalled(), four_days()));
    let mut taken = accepted(proposal(&first, "gd:2026-W43:1"));
    for field in &mut taken.data[0].plan {
        if field.key == "focus" {
            field.value = FieldValue::Text("The ship part".into());
        }
    }
    let mut items = stalled();
    items.push(taken);
    let again = plan(&ctx_with(items, four_days()));
    assert!(in_week(&again, "2026-W43")
        .iter()
        .all(|p| focus_of(p).is_none()));
}

#[test]
fn gd_an_unrelated_focus_on_a_session_by_hand_does_not_suppress_the_stall_focus() {
    let mut mine = session("mine", "2026-10-19", "Bloodbath");
    mine.data[0].plan.push(Field::new(
        "focus",
        FieldValue::Text("The ship part".into()),
    ));
    let mut items = stalled();
    items.push(mine);
    let proposals = plan(&ctx_with(items, four_days()));
    let week = in_week(&proposals, "2026-W43");
    assert_eq!(focus_of(week[0]), Some("Push past 52% on Bloodbath"));
}

#[test]
fn gd_sessions_without_a_run_from_zero_are_not_informative_for_the_trend() {
    // Four played sessions, no runs: not a stall, the usual week.
    let items: Vec<_> = (0..4)
        .map(|i| {
            let mut s = session(&format!("s{i}"), &format!("2026-10-1{i}"), "Bloodbath");
            s.actual = Some(Span::new(1020, 1065));
            s
        })
        .collect();
    let proposals = plan(&ctx_with(items, four_days()));
    let week = in_week(&proposals, "2026-W43");
    assert_eq!(week.len(), 3);
    assert!(week.iter().all(|p| minutes_of(p) == 45));
    assert!(week.iter().all(|p| focus_of(p).is_none()));
    // Likewise four sessions of start-position practice only.
    let items: Vec<_> = (0..4)
        .map(|i| {
            played(
                &format!("p{i}"),
                &format!("2026-10-1{i}"),
                "Bloodbath: 30-60",
            )
        })
        .collect();
    let proposals = plan(&ctx_with(items, four_days()));
    let week = in_week(&proposals, "2026-W43");
    assert_eq!(week.len(), 3);
    assert!(
        week[0].reason.contains("No sessions with a run from 0%"),
        "{}",
        week[0].reason
    );
}

#[test]
fn gd_a_start_position_session_after_four_flat_ones_does_not_hide_the_stall() {
    let mut items = vec![
        bloodbath("f1", "2026-10-08", 52.0),
        bloodbath("f2", "2026-10-10", 50.0),
        bloodbath("f3", "2026-10-13", 51.0),
        bloodbath("f4", "2026-10-14", 49.0),
    ];
    items.push(played("sec", "2026-10-15", "Bloodbath: 30-95"));
    let proposals = plan(&ctx_with(items, four_days()));
    assert_eq!(in_week(&proposals, "2026-W43").len(), 4);
}

#[test]
fn gd_more_sessions_are_capped_by_the_practice_days() {
    // Three practice days by default: a stalled week is still three sessions,
    // and the reason says why it is not four.
    let proposals = plan(&ctx(stalled()));
    let week = in_week(&proposals, "2026-W43");
    assert_eq!(week.len(), 3);
    assert!(
        week[0].reason.contains("every practice day"),
        "{}",
        week[0].reason
    );
}

#[test]
fn gd_fewer_than_four_played_sessions_is_a_baseline_not_a_stall() {
    let items = vec![
        bloodbath("a", "2026-10-13", 40.0),
        bloodbath("b", "2026-10-15", 40.0),
        bloodbath("c", "2026-10-17", 40.0),
    ];
    let proposals = plan(&ctx(items));
    let week = in_week(&proposals, "2026-W43");
    assert_eq!(week.len(), 3);
    assert!(week.iter().all(|p| minutes_of(p) == 45));
    assert!(
        week[0].reason.contains("3 of 4 sessions"),
        "{}",
        week[0].reason
    );
}

#[test]
fn gd_four_flat_sessions_are_a_stall_the_oldest_is_a_baseline_not_a_record() {
    let items = vec![
        bloodbath("f1", "2026-10-08", 52.0),
        bloodbath("f2", "2026-10-10", 50.0),
        bloodbath("f3", "2026-10-13", 51.0),
        bloodbath("f4", "2026-10-15", 49.0),
    ];
    let proposals = plan(&ctx_with(items, four_days()));
    assert_eq!(in_week(&proposals, "2026-W43").len(), 4, "stalled");
}

#[test]
fn gd_a_better_run_from_zero_in_a_session_is_a_record() {
    let mut items = stalled();
    items[4] = played("s5", "2026-10-10", "Bloodbath: 0-49, 0-60");
    let proposals = plan(&ctx_with(items, four_days()));
    assert_eq!(in_week(&proposals, "2026-W43").len(), 3, "progressing");
}

#[test]
fn gd_runs_that_start_above_zero_are_practice_not_progress() {
    let mut items = stalled();
    items[4] = played("s5", "2026-10-10", "Bloodbath: 30-95");
    let proposals = plan(&ctx_with(items, four_days()));
    let week = in_week(&proposals, "2026-W43");
    assert_eq!(week.len(), 4, "still stalled");
    assert!(week[0].reason.contains("Best run 52%"));
}

#[test]
fn gd_only_sessions_on_the_current_level_count() {
    let mut items = stalled();
    items.push(played("other", "2026-10-15", "Sonic Wave: 0-99"));
    let proposals = plan(&ctx_with(
        items,
        [vec![current_level("Bloodbath")], four_days()].concat(),
    ));
    let week = in_week(&proposals, "2026-W43");
    assert_eq!(week.len(), 4, "Sonic Wave is not the current level");
    assert!(week[0].reason.contains("Best run 52% on Bloodbath"));
}

#[test]
fn gd_the_current_level_is_the_one_in_the_latest_sessions_runs() {
    let mut items = stalled();
    items.push(played("new", "2026-10-17", "Sonic Wave: 0-10"));
    let proposals = plan(&ctx(items));
    let p = &in_week(&proposals, "2026-W43")[0];
    assert_eq!(p.title, "Practice: Sonic Wave");
    assert_eq!(
        plan_field(p, "level"),
        Some(&FieldValue::Ref("Sonic Wave".into()))
    );
    assert!(p.reason.contains("1 of 4 sessions"), "{}", p.reason);
}

#[test]
fn gd_a_session_without_runs_counts_for_its_planned_level() {
    let mut s = session("p", "2026-10-17", "Bloodbath");
    s.actual = Some(Span::new(1020, 1065));
    let proposals = plan(&ctx(vec![s]));
    let p = &in_week(&proposals, "2026-W43")[0];
    assert_eq!(p.title, "Practice: Bloodbath");
    // ... but says nothing about progress.
    assert!(
        p.reason.contains("No sessions with a run from 0%"),
        "{}",
        p.reason
    );
}

#[test]
fn gd_without_any_level_proposals_carry_none() {
    let proposals = plan(&ctx(vec![]));
    let p = &in_week(&proposals, "2026-W43")[0];
    assert_eq!(plan_field(p, "level"), None);
    assert_eq!(p.title, "GD session");
}

#[test]
fn gd_proposals_name_the_current_level() {
    let calendar = with_levels(
        ctx_with(
            vec![],
            vec![Field::new("current_level", FieldValue::Ref("b".into()))],
        ),
        &[("b", "Bloodbath", None)],
    );
    let proposals = plan(&calendar);
    let p = &in_week(&proposals, "2026-W43")[0];
    assert_eq!(p.title, "Practice: Bloodbath");
    assert_eq!(plan_field(p, "level"), Some(&FieldValue::Ref("b".into())));
    assert_eq!(p.type_id, "geometry-dash/practice");
    assert_eq!(p.mode, Mode::Ghost);
    assert_eq!(p.plan.len(), 1, "no focus unless stalled");
}

#[test]
fn gd_nothing_is_proposed_once_the_level_is_completed() {
    let mut items = progressing();
    items.push(played("win", "2026-10-17", "Bloodbath: 12-30, 0-100"));
    assert!(plan(&ctx(items.clone())).is_empty());
    // Another level in the settings keeps the planner going.
    assert!(!plan(&ctx_with(items, vec![current_level("Sonic Wave")])).is_empty());
}

#[test]
fn gd_a_run_to_100_that_starts_above_zero_is_not_a_completion() {
    let mut items = progressing();
    items.push(played("w", "2026-10-17", "Bloodbath: 34-100"));
    assert!(!plan(&ctx(items)).is_empty());
}

#[test]
fn gd_the_next_level_takes_over_after_a_completion() {
    let mut items = progressing();
    items.push(played("win", "2026-10-15", "Bloodbath: 0-100"));
    items.push(played("next", "2026-10-17", "Sonic Wave: 0-12"));
    let proposals = plan(&ctx(items));
    assert_eq!(
        in_week(&proposals, "2026-W43")[0].title,
        "Practice: Sonic Wave"
    );
}

#[test]
fn gd_sessions_per_week_and_minutes_settings_set_the_baseline() {
    let proposals = plan(&ctx_with(
        vec![],
        vec![num("sessions_per_week", 2.0), num("session_minutes", 30.0)],
    ));
    let week = in_week(&proposals, "2026-W43");
    assert_eq!(week.len(), 2);
    assert!(week.iter().all(|p| minutes_of(p) == 30));
}

#[test]
fn gd_a_stalled_session_is_never_longer_than_two_hours() {
    let proposals = plan(&ctx_with(stalled(), vec![num("session_minutes", 120.0)]));
    assert!(in_week(&proposals, "2026-W43")
        .iter()
        .all(|p| minutes_of(p) == 120));
}

#[test]
fn gd_a_stalled_week_is_stretched_to_two_hours_unless_the_usual_length_is_longer() {
    // A usual 150 min is already over two hours: the stalled sessions keep it
    // (not 187.5 stretched, not cut to 120).
    let proposals = plan(&ctx_with(
        stalled(),
        [vec![num("session_minutes", 150.0)], four_days()].concat(),
    ));
    let week = in_week(&proposals, "2026-W43");
    assert_eq!(week.len(), 4, "{week:?}");
    assert!(week.iter().all(|p| minutes_of(p) == 150), "{week:?}");
    assert!(
        week[0].reason.starts_with(
            "Best run 52% on Bloodbath has not moved in the last 4 sessions: 4 sessions of 150 min"
        ),
        "{}",
        week[0].reason
    );
}

#[test]
fn gd_a_record_older_than_the_latest_four_sessions_does_not_hide_a_stall() {
    // 40, 52 (a record, the fifth latest), then 50, 51, 49, 50: none of the
    // latest four is a record.
    let items = vec![
        bloodbath("t1", "2026-10-01", 40.0),
        bloodbath("t2", "2026-10-03", 52.0),
        bloodbath("t3", "2026-10-06", 50.0),
        bloodbath("t4", "2026-10-08", 51.0),
        bloodbath("t5", "2026-10-10", 49.0),
        bloodbath("t6", "2026-10-13", 50.0),
    ];
    let proposals = plan(&ctx_with(items, four_days()));
    let week = in_week(&proposals, "2026-W43");
    assert_eq!(week.len(), 4, "stalled: {week:?}");
    assert!(
        week[0].reason.starts_with(
            "Best run 52% on Bloodbath has not moved in the last 4 sessions: 4 sessions of 55 min"
        ),
        "{}",
        week[0].reason
    );
}
