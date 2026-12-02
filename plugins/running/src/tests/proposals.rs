//! The shape of the proposals: keys, fields, pace and length.

use super::*;

#[test]
fn running_keys_are_stable_and_unique_and_proposals_are_ghosts() {
    let a = plan(&ctx(last_week()));
    let b = plan(&ctx_on("2026-10-19", 500, last_week(), vec![]));
    let keys = |ps: &[Proposal]| ps.iter().map(|p| p.key.clone()).collect::<Vec<_>>();
    assert_eq!(keys(&a), keys(&b));
    let mut sorted = keys(&a);
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), a.len());
    assert!(a.iter().all(|p| p.mode == Mode::Ghost));
    assert!(a.iter().all(|p| p.type_id == "running/run"));
    assert!(keys(&a).contains(&"run:2026-W43:long".to_owned()));
}

#[test]
fn running_proposals_fit_the_manifest() {
    // The checks the host applies to proposals: every plan field is declared
    // for the plan phase by the run type or the extension, and fits its kind.
    let info = Running::manifest();
    let defs = info.item_types[0]
        .fields
        .iter()
        .chain(&info.extensions[0].fields);
    let defs: Vec<_> = defs.filter(|d| d.phase != Phase::Actual).collect();
    let proposals = plan(&ctx(last_week()));
    assert!(!proposals.is_empty());
    for p in proposals {
        for f in &p.plan {
            let def = defs.iter().find(|d| d.key == f.key).expect(&f.key);
            assert_eq!(def.check(&f.value), Ok(()), "{}", f.key);
        }
    }
}

#[test]
fn running_proposal_pace_comes_from_the_logged_runs() {
    // 31 km in 186 minutes: 6:00 per km. The easy run is 11.9 km: 71 minutes.
    let proposals = plan(&ctx(last_week()));
    let easy = proposals
        .iter()
        .find(|p| p.key == "run:2026-W43:easy-1")
        .expect("easy");
    assert_eq!(plan_text(easy, "pace"), Some(&FieldValue::Duration(360)));
    assert_eq!(easy.planned.duration(), 71);
    assert_eq!(
        plan_text(easy, "type"),
        Some(&FieldValue::Choice("easy".into()))
    );
    let long = proposals
        .iter()
        .find(|p| p.key == "run:2026-W43:long")
        .expect("long");
    assert_eq!(plan_text(long, "pace"), Some(&FieldValue::Duration(378)));
}

#[test]
fn running_without_logged_runs_the_pace_defaults_to_six_minutes_a_km() {
    let items = vec![run("a", "2026-10-13", "easy", 20.0, None)];
    let proposals = plan(&ctx(items));
    let easy = proposals
        .iter()
        .find(|p| p.key == "run:2026-W43:easy-1")
        .expect("easy");
    assert_eq!(plan_text(easy, "pace"), Some(&FieldValue::Duration(360)));
}

#[test]
fn running_an_absurd_logged_distance_proposes_only_runs_that_fit_the_day() {
    let items = vec![run(
        "a",
        "2026-10-13",
        "long",
        10.0,
        Some((1.0e12, 6.0, 60)),
    )];
    for p in plan(&ctx(items)) {
        assert!(p.planned.is_valid());
        assert!(p.planned.duration() <= 900, "{:?}", p.planned);
        assert!(p.planned.start >= 360 && p.planned.end <= 1260);
    }
    // A run too long for a day is dropped while shorter ones stay.
    let items = vec![run(
        "a",
        "2026-10-13",
        "long",
        1500.0,
        Some((1500.0, 6.0, 600)),
    )];
    let proposals = plan(&ctx(items));
    assert!(proposals.iter().all(|p| p.planned.duration() <= 900));
    assert!(in_week(&proposals, "2026-W43")
        .iter()
        .all(|p| !p.key.ends_with(":long")));
}
