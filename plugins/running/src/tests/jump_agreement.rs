//! The weekly-jump rule against the planner's own output: it must stay quiet for
//! proposals accepted as proposed, as the host's check context (D41) shows it.

use super::*;

#[test]
fn running_accepting_the_planners_own_output_raises_no_jump_warning() {
    // A good week at 90.6% of its plan: 29 of 32 km.
    let last = vec![
        run("a", "2026-10-13", "tempo", 11.0, Some((9.0, 6.0, 54))),
        run("b", "2026-10-15", "easy", 11.0, Some((10.0, 6.0, 60))),
        run("c", "2026-10-18", "long", 10.0, Some((10.0, 6.0, 60))),
    ];
    let c = ctx(last.clone());
    let proposals = plan(&c);
    assert!(in_week(&proposals, "2026-W44").len() >= 3);
    let mut items = last;
    items.extend(proposals.iter().map(accepted));
    assert_eq!(host_check(&ctx(items)), []);
}

#[test]
fn running_the_jump_rule_ignores_the_logged_part_of_a_week_in_progress() {
    // Wednesday: 8 of this week's 32 accepted km are logged. Next week's
    // 32 km are measured against what this week can still reach, not its
    // 8 km so far.
    let mut items = last_week();
    items.push(from_key(
        run("t", "2026-10-20", "tempo", 8.0, Some((8.0, 5.0, 48))),
        "run:2026-W43:tempo",
    ));
    items.push(from_key(
        run("u", "2026-10-22", "easy", 14.0, None),
        "run:2026-W43:easy-1",
    ));
    items.push(from_key(
        run("w", "2026-10-25", "long", 10.0, None),
        "run:2026-W43:long",
    ));
    items.push(run("v", "2026-10-27", "easy", 32.0, None));
    let c = ctx_on("2026-10-21", 480, items.clone(), vec![]);
    assert_eq!(host_check(&c), []);
    // A real jump over the week in progress still warns.
    items[6] = run("v", "2026-10-27", "easy", 40.0, None);
    let c = ctx_on("2026-10-21", 480, items, vec![]);
    assert_eq!(
        host_check(&c),
        [Warning::item(
            "v",
            Severity::Warn,
            "Week 2026-W44 plans 40 km, +25% over the week before (32 km)."
        )]
    );
}

#[test]
fn running_no_jump_warning_for_the_week_after_a_cutback() {
    // W44 was a cutback (27 km); W45 is sized from the full week W43.
    let items = vec![
        run("a", "2026-10-20", "long", 34.0, Some((34.0, 6.0, 204))),
        run("b", "2026-10-27", "easy", 27.0, Some((27.0, 5.0, 162))),
    ];
    let c = ctx_on("2026-11-02", 480, items, vec![]);
    assert!(!plan(&c).is_empty());
    assert_eq!(host_check(&accept_all(&c, &[])), []);
}

#[test]
fn running_no_jump_warning_while_a_cutback_week_is_running() {
    let items = vec![run("a", "2026-10-20", "long", 34.0, Some((34.0, 6.0, 204)))];
    let c = ctx_on("2026-10-26", 480, items, vec![]);
    let proposals = plan(&c);
    assert!(!in_week(&proposals, "2026-W44").is_empty());
    assert!(!in_week(&proposals, "2026-W45").is_empty());
    assert_eq!(host_check(&accept_all(&c, &[])), []);
}

#[test]
fn running_no_jump_warning_when_opening_mid_week() {
    // Tuesday's ghost is behind us, so the accepted part of this week is
    // small; next week is still sized from the whole target.
    let c = ctx_on(
        "2026-10-21",
        480,
        last_week(),
        vec![num("cutback_every", 0.0)],
    );
    let after = accept_all(&c, &[]);
    assert!(in_week(&plan(&c), "2026-W43").len() < 3);
    assert_eq!(host_check(&after), []);
}

#[test]
fn running_no_jump_warning_after_dismissing_a_current_week_ghost() {
    let c = ctx_on(
        "2026-10-19",
        480,
        last_week(),
        vec![num("cutback_every", 0.0)],
    );
    let after = accept_all(&c, &["run:2026-W43:tempo"]);
    assert_eq!(host_check(&after), []);
}

#[test]
fn running_a_manual_week_over_the_planner_base_still_warns_after_a_cutback() {
    let items = vec![
        run("a", "2026-10-20", "long", 34.0, Some((34.0, 6.0, 204))),
        run("b", "2026-10-27", "easy", 27.0, Some((27.0, 5.0, 162))),
        run("m", "2026-11-03", "easy", 40.0, None),
    ];
    let c = ctx_on("2026-11-02", 480, items, vec![]);
    assert_eq!(
        host_check(&c),
        [Warning::item(
            "m",
            Severity::Warn,
            "Week 2026-W45 plans 40 km, +18% over the last logged week (34 km)."
        )]
    );
}

#[test]
fn running_an_increase_over_15_percent_trips_the_rule_by_design() {
    let c = ctx_on(
        "2026-10-19",
        480,
        last_week(),
        vec![num("weekly_increase", 20.0)],
    );
    let warnings = host_check(&accept_all(&c, &[]));
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0]
        .message
        .starts_with("Week 2026-W43 plans 37.2 km, +20% over"));
}

#[test]
fn running_week_view_check_context_carries_the_history_the_rule_needs() {
    // Week view: Monday the 19th to the next Monday. Last week's logged km
    // are outside it but in the history request; a manual 36 km week is +16%.
    let mut items = last_week();
    items.push(run("n1", "2026-10-20", "easy", 18.0, None));
    items.push(run("n2", "2026-10-23", "easy", 18.0, None));
    let calendar = ctx(items);
    let warnings = host_check_window(&calendar, d("2026-10-19"), d("2026-10-26"));
    assert_eq!(
        warnings,
        [Warning::item(
            "n1",
            Severity::Warn,
            "Week 2026-W43 plans 36 km, +16% over the last logged week (31 km)."
        )]
    );
    // Without the history the rule has nothing to compare against, which is
    // why the host adds it.
    let mut window_only = check_context(&calendar, d("2026-10-19"), d("2026-10-26"));
    window_only.items.retain(|i| i.date >= d("2026-10-19"));
    assert_eq!(Running::check(&window_only), []);
}

#[test]
fn running_check_context_helper_mirrors_the_host_window_and_history() {
    let mut calendar = ctx(last_week());
    calendar.items.push(Item::new(
        "far",
        "core/event",
        "Far",
        d("2026-12-01"),
        Span::new(540, 600),
    ));
    calendar.items.push(Item::new(
        "other",
        "other/thing",
        "Other",
        d("2026-10-01"),
        Span::new(540, 600),
    ));
    let c = check_context(&calendar, d("2026-10-19"), d("2026-10-25"));
    let ids: Vec<_> = c.items.iter().map(|i| i.id.as_str()).collect();
    // The history (last week's runs) comes along; an event far ahead and an
    // unrequested type outside the window do not.
    assert_eq!(ids, ["a", "b", "c"]);
}

/// Logs `item` exactly as planned: the planned km and span, effort 6.
fn log_exactly(item: &mut Item) {
    let km = distance_of(item);
    item.actual = Some(item.planned);
    if let Some(data) = item.data.iter_mut().find(|d| d.plugin == "running") {
        data.actual = vec![num("distance", km), num("effort", 6.0)];
    }
}

fn distance_of(item: &Item) -> f64 {
    item.data
        .iter()
        .flat_map(|d| &d.plan)
        .find_map(|f| match (&f.key[..], &f.value) {
            ("distance", FieldValue::Number(n)) => Some(*n),
            _ => None,
        })
        .unwrap_or(0.0)
}

/// Starts on `start` with last week's runs, then day by day: logs what is
/// behind us exactly, accepts every proposal except those in `dismissed`
/// (the planner keeps making dismissed ones; the host hides them), and
/// checks. With `accept_ahead` the next week's proposals are accepted too,
/// otherwise only the current week's. Returns the warnings of every day.
fn step_through(
    start: &str,
    days: usize,
    settings: Vec<Field>,
    dismissed: &[&str],
    accept_ahead: bool,
) -> Vec<(String, Vec<Warning>)> {
    let mut items = last_week();
    let mut found = Vec::new();
    let mut today = d(start);
    for _ in 0..days {
        for item in &mut items {
            if item.date < today && item.actual.is_none() && item.source.is_some() {
                log_exactly(item);
            }
        }
        let c = ctx_on(&today.to_string(), 480, items.clone(), settings.clone());
        let this_week = format!("run:{}:", Week::containing(&today).key());
        let fresh: Vec<Item> = plan(&c)
            .iter()
            .filter(|p| !dismissed.contains(&p.key.as_str()))
            .filter(|p| accept_ahead || p.key.starts_with(&this_week))
            .map(accepted)
            .collect();
        items.extend(fresh);
        let c = ctx_on(&today.to_string(), 480, items.clone(), settings.clone());
        let warnings = host_check(&c);
        if !warnings.is_empty() {
            found.push((today.to_string(), warnings));
        }
        today = today.add_days(1).expect("date");
    }
    found
}

#[test]
fn running_stepping_through_two_week_ends_never_trips_the_rule() {
    // Start on a Wednesday, accept everything (next week ahead of time),
    // log it exactly. With the default cutback (W44) and without.
    assert_eq!(step_through("2026-10-21", 16, vec![], &[], true), []);
    let no_cutback = vec![num("cutback_every", 0.0)];
    assert_eq!(step_through("2026-10-21", 16, no_cutback, &[], true), []);
}

#[test]
fn running_dismissing_a_current_week_ghost_does_not_trip_the_rule() {
    let no_cutback = vec![num("cutback_every", 0.0)];
    let dismissed = ["run:2026-W43:easy-1"];
    // While the dismissed ghost's day (Thursday) is still ahead, next week
    // is sized as if it happened and accepting it ahead is consistent.
    assert_eq!(
        step_through("2026-10-21", 2, no_cutback.clone(), &dismissed, true),
        []
    );
    // Accepting each week as it comes, nothing ever trips.
    assert_eq!(
        step_through("2026-10-21", 16, no_cutback, &dismissed, false),
        []
    );
}

#[test]
fn running_accepting_ahead_a_week_sized_from_a_run_that_did_not_happen_is_reported() {
    // The planner cannot know a ghost was dismissed. Once its day has passed
    // the week can no longer reach the km next week was sized from, and the
    // rule reports the gap.
    let no_cutback = vec![num("cutback_every", 0.0)];
    let dismissed = ["run:2026-W43:easy-1"];
    let found = step_through("2026-10-21", 6, no_cutback, &dismissed, true);
    assert_eq!(
        found.first().map(|(day, _)| day.as_str()),
        Some("2026-10-23")
    );
}

#[test]
fn running_with_a_cutback_every_week_the_rule_still_agrees_with_the_planner() {
    // N = 1: every week is a cutback, so there is no full week to look past
    // to. Wednesday start (Monday and Tuesday never offered), accept
    // everything, log it exactly, through four week ends.
    let settings = vec![num("cutback_every", 1.0)];
    assert_eq!(step_through("2026-10-21", 29, settings, &[], true), []);
}

#[test]
fn running_day_view_check_context_does_not_warn_about_runs_accepted_ahead() {
    // The Day view's window is today and tomorrow, but the planner places
    // this week's ghosts up to the end of its history range: the Sunday long
    // run, not accepted yet, still counts towards next week's size.
    let settings = vec![num("cutback_every", 0.0)];
    // Today is booked solid, so the long run cannot move to it from Sunday.
    let mut items = last_week();
    items.push(event("busy", "2026-10-21", 360, 1260));
    let c = ctx_on("2026-10-21", 480, items, settings);
    let after = accept_all(&c, &["run:2026-W43:long"]);
    assert!(after.items.iter().any(|i| i.date >= d("2026-10-26")));
    let day_view = host_check_window(&after, after.today, d("2026-10-22"));
    assert_eq!(day_view, []);
    let week_view = host_check(&after);
    assert_eq!(week_view, []);
}
