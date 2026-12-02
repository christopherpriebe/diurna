//! Finding time: practice days, free slots, bedtime, today, keys and what is
//! already accepted.

use super::*;

/// The start of the proposal with `key`, in minutes from midnight.
fn start_of(proposals: &[Proposal], key: &str) -> i32 {
    proposal(proposals, key).planned.start
}

#[test]
fn gd_sessions_go_on_the_practice_days_from_the_start_of_the_window() {
    let proposals = plan(&ctx(vec![]));
    let at = |key: &str| {
        let p = proposal(&proposals, key);
        (p.date.to_string(), p.planned.start)
    };
    // Default practice days Tue, Thu, Sat; the window opens at 16:00.
    assert_eq!(at("gd:2026-W43:1"), ("2026-10-20".to_owned(), 960));
    assert_eq!(at("gd:2026-W43:2"), ("2026-10-22".to_owned(), 960));
    assert_eq!(at("gd:2026-W43:3"), ("2026-10-24".to_owned(), 960));
}

#[test]
fn gd_keys_are_stable_and_cover_this_week_and_next() {
    let proposals = plan(&ctx(vec![]));
    let keys: Vec<_> = proposals.iter().map(|p| p.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "gd:2026-W43:1",
            "gd:2026-W43:2",
            "gd:2026-W43:3",
            "gd:2026-W44:1",
            "gd:2026-W44:2",
            "gd:2026-W44:3",
        ]
    );
    // Planning again gives the same keys, dates and times.
    assert_eq!(plan(&ctx(vec![])), proposals);
}

#[test]
fn gd_practice_day_settings_choose_the_days() {
    let proposals = plan(&ctx_with(
        vec![],
        vec![
            choices("practice_days", &["Mon", "Fri"]),
            num("sessions_per_week", 2.0),
        ],
    ));
    let days: Vec<_> = in_week(&proposals, "2026-W43")
        .iter()
        .map(|p| p.date.to_string())
        .collect();
    // Today is Monday 08:00: the 16:00 slot is still ahead.
    assert_eq!(days, ["2026-10-19", "2026-10-23"]);
}

#[test]
fn gd_fewer_sessions_than_practice_days_are_spread_over_the_week() {
    let proposals = plan(&ctx_with(vec![], vec![num("sessions_per_week", 2.0)]));
    let days: Vec<_> = in_week(&proposals, "2026-W43")
        .iter()
        .map(|p| p.date.to_string())
        .collect();
    assert_eq!(
        days,
        ["2026-10-20", "2026-10-24"],
        "Tue and Sat, not Tue and Thu"
    );
}

#[test]
fn gd_sessions_start_in_the_first_free_slot_that_fits() {
    // Tuesday: a meeting 16:00-17:30 pushes the session to 17:30.
    let proposals = plan(&ctx(vec![event("m", "2026-10-20", 960, 1050)]));
    assert_eq!(start_of(&proposals, "gd:2026-W43:1"), 1050);
}

#[test]
fn gd_sessions_leave_a_wind_down_before_bedtime() {
    // Tuesday night starts at 21:00, so the session must end by 20:00; a
    // meeting until 19:30 leaves 30 minutes, too little for 45. The session
    // moves to Wednesday, the nearest day that is not a practice day (it is
    // Tuesday morning, so Monday is behind us).
    let items = vec![
        event("m", "2026-10-20", 960, 1170),
        night("2026-10-20", 1260, 1860),
    ];
    let proposals = plan(&ctx_on("2026-10-20", 480, items, vec![]));
    let p = proposal(&proposals, "gd:2026-W43:1");
    assert_eq!(p.date, d("2026-10-21"));
    assert!(
        p.reason.ends_with("Moved from Tue: no room."),
        "{}",
        p.reason
    );
}

#[test]
fn gd_a_session_that_fits_before_the_wind_down_stays_on_its_day() {
    let items = vec![night("2026-10-20", 1260, 1860)];
    let proposals = plan(&ctx(items));
    let p = proposal(&proposals, "gd:2026-W43:1");
    assert_eq!(p.date, d("2026-10-20"));
    assert!(p.planned.end <= 1260 - 60);
}

#[test]
fn gd_the_wind_down_setting_is_respected() {
    // Bedtime 17:30 and a window from 16:00: without a wind-down 90 minutes
    // are left; with the default hour only 30, too little for 45.
    let items = vec![night("2026-10-20", 1050, 1860)];
    let tight = ctx_with(items.clone(), vec![num("wind_down_minutes", 0.0)]);
    let p = plan(&tight);
    assert_eq!(proposal(&p, "gd:2026-W43:1").date, d("2026-10-20"));
    let roomy = plan(&ctx(items));
    assert_ne!(proposal(&roomy, "gd:2026-W43:1").date, d("2026-10-20"));
}

#[test]
fn gd_the_window_settings_move_the_sessions() {
    let proposals = plan(&ctx_with(
        vec![],
        vec![time("window_start", 9 * 60), time("window_end", 12 * 60)],
    ));
    assert_eq!(start_of(&proposals, "gd:2026-W43:1"), 9 * 60);
}

#[test]
fn gd_today_only_gets_a_slot_after_now() {
    // Tuesday 17:12 is rounded up to 17:15.
    let c = ctx_on("2026-10-20", 17 * 60 + 12, vec![], vec![]);
    let proposals = plan(&c);
    let p = proposal(&proposals, "gd:2026-W43:1");
    assert_eq!(p.date, d("2026-10-20"));
    assert_eq!(p.planned.start, 17 * 60 + 15);
}

#[test]
fn gd_days_before_today_and_after_the_horizon_get_no_session() {
    // Friday: this week's Tue and Thu are behind us, Saturday is left.
    let c = ctx_on("2026-10-23", 480, vec![], vec![]);
    let proposals = plan(&c);
    let this_week: Vec<_> = in_week(&proposals, "2026-W43")
        .iter()
        .map(|p| p.key.clone())
        .collect();
    assert_eq!(
        this_week,
        ["gd:2026-W43:3"],
        "ordinals stay with their days"
    );
    // With the horizon on Thursday the 29th, next week's Saturday is out of
    // reach, and the session moves to the nearest day inside it.
    let mut c = c;
    c.horizon_end = d("2026-10-29");
    let proposals = plan(&c);
    let last = proposal(&proposals, "gd:2026-W44:3");
    assert_eq!(last.date, d("2026-10-28"));
    assert!(last.reason.ends_with("Moved from Sat: no room."));
    assert!(proposals.iter().all(|p| p.date <= c.horizon_end));
}

#[test]
fn gd_a_today_session_that_no_longer_fits_moves_to_a_later_day_of_the_week() {
    // Tuesday 21:30: nothing fits today any more.
    let c = ctx_on("2026-10-20", 21 * 60 + 30, vec![], vec![]);
    let proposals = plan(&c);
    let p = proposal(&proposals, "gd:2026-W43:1");
    assert_eq!(p.date, d("2026-10-21"));
}

#[test]
fn gd_accepted_sessions_are_not_proposed_again_and_the_others_keep_their_keys() {
    let first = plan(&ctx(vec![]));
    let mut items = vec![accepted(proposal(&first, "gd:2026-W43:1"))];
    items.push(accepted(proposal(&first, "gd:2026-W43:3")));
    let again = plan(&ctx(items));
    let keys: Vec<_> = in_week(&again, "2026-W43")
        .iter()
        .map(|p| p.key.clone())
        .collect();
    assert_eq!(keys, ["gd:2026-W43:2"]);
    assert_eq!(
        proposal(&again, "gd:2026-W43:2"),
        proposal(&first, "gd:2026-W43:2")
    );
}

#[test]
fn gd_a_moved_session_never_lands_on_a_day_with_an_accepted_session() {
    // Tuesday is full from 16:00 to 22:00, so Tuesday's session has to move.
    // Wednesday and Thursday hold accepted sessions at 16:00; the move must
    // not stack a second session on either.
    let first = plan(&ctx(vec![]));
    let mut wed = accepted(proposal(&first, "gd:2026-W43:2"));
    wed.date = d("2026-10-21");
    let items = vec![
        event("full", "2026-10-20", 960, 1320),
        wed,
        accepted(proposal(&first, "gd:2026-W43:3")),
    ];
    let again = plan(&ctx_on("2026-10-20", 480, items, vec![]));
    let moved = proposal(&again, "gd:2026-W43:1");
    assert_ne!(moved.date, d("2026-10-21"), "Wednesday has a session");
    assert_ne!(moved.date, d("2026-10-24"), "Saturday has a session");
    assert!(moved.reason.ends_with("Moved from Tue: no room."));
}

#[test]
fn gd_an_accepted_session_moved_to_another_day_keeps_its_slot_and_frees_its_day() {
    // Slot 1 (Tuesday) accepted and moved to Thursday. Thursday's own slot
    // now has a session on its day and goes to the freed Tuesday.
    let first = plan(&ctx(vec![]));
    let mut moved = accepted(proposal(&first, "gd:2026-W43:1"));
    moved.date = d("2026-10-22");
    let again = plan(&ctx(vec![moved]));
    let week = in_week(&again, "2026-W43");
    let at: Vec<_> = week
        .iter()
        .map(|p| (p.key.as_str(), p.date.to_string()))
        .collect();
    assert_eq!(
        at,
        [
            ("gd:2026-W43:2", "2026-10-20".to_owned()),
            ("gd:2026-W43:3", "2026-10-24".to_owned())
        ]
    );
    assert!(week[0]
        .reason
        .ends_with("Moved from Thu: a session is already there."));
}

#[test]
fn gd_a_session_by_hand_stands_in_for_a_missed_slot() {
    // Thursday; Tuesday's session never happened but Monday's was made by
    // hand. Monday covers Tuesday: Thursday and Saturday are still proposed.
    let items = vec![session("mine", "2026-10-19", "Bloodbath")];
    let proposals = plan(&ctx_on("2026-10-22", 480, items, vec![]));
    let keys: Vec<_> = in_week(&proposals, "2026-W43")
        .iter()
        .map(|p| p.key.clone())
        .collect();
    assert_eq!(keys, ["gd:2026-W43:2", "gd:2026-W43:3"]);
}

#[test]
fn gd_bedtime_after_midnight_still_limits_the_session() {
    // A night starting at 00:30 (1470 minutes after Tuesday's midnight) with a
    // four hour wind-down: sessions end by 20:30. A meeting until 20:00 leaves
    // 30 minutes, so Tuesday's session moves.
    let items = vec![
        night("2026-10-20", 1470, 1860),
        event("m", "2026-10-20", 960, 1200),
    ];
    let c = ctx_with(items, vec![num("wind_down_minutes", 240.0)]);
    let proposals = plan(&c);
    let p = proposal(&proposals, "gd:2026-W43:1");
    assert_ne!(p.date, d("2026-10-20"));
    assert!(
        p.reason.ends_with("Moved from Tue: no room."),
        "{}",
        p.reason
    );
}

#[test]
fn gd_a_night_filed_under_the_next_day_early_in_the_morning_is_tuesdays_bedtime() {
    // The sleep plugin may date a night 00:30 to 08:00 under Wednesday.
    let items = vec![
        night("2026-10-21", 30, 480),
        event("m", "2026-10-20", 960, 1200),
    ];
    let c = ctx_with(items, vec![num("wind_down_minutes", 240.0)]);
    let proposals = plan(&c);
    let p = proposal(&proposals, "gd:2026-W43:1");
    assert_ne!(p.date, d("2026-10-20"));
    assert!(
        p.reason.ends_with("Moved from Tue: no room."),
        "{}",
        p.reason
    );
}

#[test]
fn gd_a_session_made_by_hand_takes_that_days_slot() {
    let items = vec![session("mine", "2026-10-22", "Bloodbath")];
    let proposals = plan(&ctx(items));
    let days: Vec<_> = in_week(&proposals, "2026-W43")
        .iter()
        .map(|p| p.key.clone())
        .collect();
    assert_eq!(days, ["gd:2026-W43:1", "gd:2026-W43:3"]);
}

#[test]
fn gd_a_session_by_hand_on_another_day_counts_towards_the_week() {
    // Wednesday is no planned day, but it is a session of the week: one
    // fewer is proposed, the last slot goes.
    let items = vec![session("mine", "2026-10-21", "Bloodbath")];
    let proposals = plan(&ctx(items));
    let keys: Vec<_> = in_week(&proposals, "2026-W43")
        .iter()
        .map(|p| p.key.clone())
        .collect();
    assert_eq!(keys, ["gd:2026-W43:1", "gd:2026-W43:2"]);
}

#[test]
fn gd_logged_sessions_this_week_count_towards_it() {
    let items = vec![bloodbath("done", "2026-10-19", 30.0)];
    let proposals = plan(&ctx(items));
    assert_eq!(in_week(&proposals, "2026-W43").len(), 2);
    assert_eq!(in_week(&proposals, "2026-W44").len(), 3);
}

#[test]
fn gd_no_practice_days_in_reach_means_no_proposals_for_that_week() {
    let c = ctx_on("2026-10-25", 22 * 60, vec![], vec![]);
    let proposals = plan(&c);
    assert!(in_week(&proposals, "2026-W43").is_empty());
}
