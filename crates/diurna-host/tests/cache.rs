//! The proposal cache (`cache_*`): diffs by key, user decisions, stale
//! plugins and the standing set. The cache is pure, so these tests feed it
//! plan outcomes directly.

mod common;

use std::collections::HashSet;

use common::d;
use diurna_host::{CachedProposal, Outcome, ProposalCache, ProposalDiff, ProposalRef};
use diurna_sdk::prelude::*;

fn prop(key: &str, title: &str) -> Proposal {
    Proposal::new(
        key,
        "gym/workout",
        title,
        d(13),
        Span::new(480, 540),
        "because",
    )
}

fn fresh(proposals: Vec<Proposal>) -> Outcome<Vec<Proposal>> {
    Outcome {
        value: proposals,
        stale: false,
        error: None,
    }
}

fn stale(proposals: Vec<Proposal>) -> Outcome<Vec<Proposal>> {
    Outcome {
        value: proposals,
        stale: true,
        error: Some("boom".into()),
    }
}

fn no_dismissals() -> HashSet<String> {
    HashSet::new()
}

fn no_items() -> HashSet<(String, String)> {
    HashSet::new()
}

/// Applies `outcome` as the plan result of `plugin` when the user has
/// decided nothing.
fn apply_plain(
    cache: &mut ProposalCache,
    plugin: &str,
    outcome: Outcome<Vec<Proposal>>,
) -> ProposalDiff {
    cache.apply(plugin, outcome, &no_dismissals(), &no_items())
}

fn keys(list: &[CachedProposal]) -> Vec<&str> {
    list.iter().map(|c| c.proposal.key.as_str()).collect()
}

fn removed(list: &[ProposalRef]) -> Vec<(&str, &str)> {
    list.iter()
        .map(|r| (r.plugin.as_str(), r.key.as_str()))
        .collect()
}

#[test]
fn cache_first_result_is_all_added() {
    let mut cache = ProposalCache::new();
    let diff = apply_plain(
        &mut cache,
        "gym",
        fresh(vec![prop("b", "B"), prop("a", "A")]),
    );
    assert_eq!(keys(&diff.added), ["a", "b"]);
    assert!(diff.updated.is_empty() && diff.removed.is_empty());
    assert_eq!(cache.len(), 2);
    assert_eq!(cache.get("gym", "a").unwrap().plugin, "gym");
    assert!(!cache.get("gym", "a").unwrap().stale);
}

#[test]
fn cache_same_key_recomputed_gives_no_diff() {
    let mut cache = ProposalCache::new();
    let plan = vec![prop("a", "A"), prop("b", "B")];
    apply_plain(&mut cache, "gym", fresh(plan.clone()));
    let diff = apply_plain(&mut cache, "gym", fresh(plan));
    assert!(diff.is_empty());
    assert_eq!(cache.len(), 2);
}

#[test]
fn cache_changed_content_is_updated() {
    let mut cache = ProposalCache::new();
    apply_plain(
        &mut cache,
        "gym",
        fresh(vec![prop("a", "A"), prop("b", "B")]),
    );
    let mut moved = prop("a", "A");
    moved.planned = Span::new(500, 560);
    let diff = apply_plain(
        &mut cache,
        "gym",
        fresh(vec![moved.clone(), prop("b", "B")]),
    );
    assert_eq!(keys(&diff.updated), ["a"]);
    assert_eq!(diff.updated[0].proposal, moved);
    assert!(diff.added.is_empty() && diff.removed.is_empty());
    assert_eq!(cache.get("gym", "a").unwrap().proposal, moved);
}

#[test]
fn cache_disappeared_key_is_removed() {
    let mut cache = ProposalCache::new();
    apply_plain(
        &mut cache,
        "gym",
        fresh(vec![prop("a", "A"), prop("b", "B")]),
    );
    let diff = apply_plain(&mut cache, "gym", fresh(vec![prop("b", "B")]));
    assert_eq!(removed(&diff.removed), [("gym", "a")]);
    assert!(diff.added.is_empty() && diff.updated.is_empty());
    assert!(cache.get("gym", "a").is_none());

    let diff = apply_plain(&mut cache, "gym", fresh(vec![]));
    assert_eq!(removed(&diff.removed), [("gym", "b")]);
    assert!(cache.is_empty());
}

#[test]
fn cache_plugins_are_independent_and_share_keys() {
    let mut cache = ProposalCache::new();
    apply_plain(&mut cache, "gym", fresh(vec![prop("a", "Gym A")]));
    let diff = apply_plain(&mut cache, "yoga", fresh(vec![prop("a", "Yoga A")]));
    assert_eq!(keys(&diff.added), ["a"]);
    assert_eq!(cache.get("gym", "a").unwrap().proposal.title, "Gym A");
    assert_eq!(cache.get("yoga", "a").unwrap().proposal.title, "Yoga A");

    apply_plain(&mut cache, "gym", fresh(vec![]));
    assert!(cache.get("gym", "a").is_none());
    assert!(cache.get("yoga", "a").is_some());
    assert_eq!(cache.of_plugin("yoga").count(), 1);
}

#[test]
fn cache_dismissed_key_is_dropped_and_never_returned() {
    let mut cache = ProposalCache::new();
    apply_plain(
        &mut cache,
        "gym",
        fresh(vec![prop("a", "A"), prop("b", "B")]),
    );
    let dismissed: HashSet<String> = ["a".to_string()].into();

    // Dismissed while on offer: removed.
    let diff = cache.apply(
        "gym",
        fresh(vec![prop("a", "A"), prop("b", "B")]),
        &dismissed,
        &no_items(),
    );
    assert_eq!(removed(&diff.removed), [("gym", "a")]);
    assert!(cache.get("gym", "a").is_none());

    // The plugin keeps proposing it: it stays away, with no diff.
    for _ in 0..3 {
        let diff = cache.apply(
            "gym",
            fresh(vec![prop("a", "A"), prop("b", "B")]),
            &dismissed,
            &no_items(),
        );
        assert!(diff.is_empty());
    }
    assert_eq!(cache.all().len(), 1);

    // A dismissal of another plugin's key does not matter here.
    let first = apply_plain(&mut cache, "yoga", fresh(vec![prop("a", "A")]));
    assert_eq!(keys(&first.added), ["a"]);
}

#[test]
fn cache_accepted_key_is_dropped() {
    let mut cache = ProposalCache::new();
    apply_plain(
        &mut cache,
        "gym",
        fresh(vec![prop("a", "A"), prop("b", "B")]),
    );
    let accepted: HashSet<(String, String)> = [("gym/workout".to_string(), "a".to_string())].into();
    let diff = cache.apply(
        "gym",
        fresh(vec![prop("a", "A"), prop("b", "B")]),
        &no_dismissals(),
        &accepted,
    );
    assert_eq!(removed(&diff.removed), [("gym", "a")]);
    assert!(cache.get("gym", "a").is_none());
    assert!(cache.get("gym", "b").is_some());
}

#[test]
fn cache_accepted_needs_the_same_type() {
    // An item of another type that happens to have the key as source (say
    // from another plugin) does not accept this proposal.
    let mut cache = ProposalCache::new();
    let accepted: HashSet<(String, String)> = [("yoga/class".to_string(), "a".to_string())].into();
    let diff = cache.apply(
        "gym",
        fresh(vec![prop("a", "A")]),
        &no_dismissals(),
        &accepted,
    );
    assert_eq!(keys(&diff.added), ["a"]);
}

#[test]
fn cache_degraded_plugin_keeps_previous_proposals_marked_stale() {
    let mut cache = ProposalCache::new();
    apply_plain(
        &mut cache,
        "gym",
        fresh(vec![prop("a", "A"), prop("b", "B")]),
    );
    apply_plain(&mut cache, "yoga", fresh(vec![prop("y", "Y")]));

    // The registry hands out its last good output; the cache does not rely
    // on it, so even an empty list removes nothing.
    let diff = apply_plain(&mut cache, "gym", stale(vec![]));
    assert!(diff.added.is_empty() && diff.removed.is_empty());
    assert_eq!(keys(&diff.updated), ["a", "b"]);
    assert!(diff.updated.iter().all(|c| c.stale));
    assert!(cache.of_plugin("gym").all(|c| c.stale));
    assert!(!cache.get("yoga", "y").unwrap().stale);

    // Still failing: nothing new to report.
    let diff = apply_plain(&mut cache, "gym", stale(vec![prop("a", "A")]));
    assert!(diff.is_empty());

    // Recovered with the same proposals: only the stale flag changes back.
    let diff = apply_plain(
        &mut cache,
        "gym",
        fresh(vec![prop("a", "A"), prop("b", "B")]),
    );
    assert_eq!(keys(&diff.updated), ["a", "b"]);
    assert!(diff.updated.iter().all(|c| !c.stale));
    assert!(cache.of_plugin("gym").all(|c| !c.stale));
}

#[test]
fn cache_stale_plugin_still_honours_decisions() {
    let mut cache = ProposalCache::new();
    apply_plain(
        &mut cache,
        "gym",
        fresh(vec![prop("a", "A"), prop("b", "B"), prop("c", "C")]),
    );
    let dismissed: HashSet<String> = ["a".to_string()].into();
    let accepted: HashSet<(String, String)> = [("gym/workout".to_string(), "b".to_string())].into();
    let diff = cache.apply("gym", stale(vec![]), &dismissed, &accepted);
    assert_eq!(removed(&diff.removed), [("gym", "a"), ("gym", "b")]);
    assert_eq!(keys(&cache.all()), ["c"]);
    assert!(cache.get("gym", "c").unwrap().stale);
}

#[test]
fn cache_standing_proposals_feed_the_next_pass() {
    let mut cache = ProposalCache::new();
    apply_plain(
        &mut cache,
        "gym",
        fresh(vec![
            prop("ghost", "Ghost"),
            prop("night", "Night").mode(Mode::Standing),
        ]),
    );
    apply_plain(&mut cache, "yoga", stale(vec![]));
    let standing = cache.standing();
    assert_eq!(standing.len(), 1);
    assert_eq!(standing[0].plugin, "gym");
    assert_eq!(standing[0].proposal.key, "night");

    // Stale standing proposals stay in the set; accepted ones leave it.
    apply_plain(&mut cache, "gym", stale(vec![]));
    assert_eq!(cache.standing().len(), 1);
    let accepted: HashSet<(String, String)> =
        [("gym/workout".to_string(), "night".to_string())].into();
    cache.apply(
        "gym",
        fresh(vec![prop("night", "Night").mode(Mode::Standing)]),
        &no_dismissals(),
        &accepted,
    );
    assert!(cache.standing().is_empty());
}

#[test]
fn cache_remove_takes_one_proposal_out() {
    let mut cache = ProposalCache::new();
    apply_plain(
        &mut cache,
        "gym",
        fresh(vec![prop("a", "A"), prop("b", "B")]),
    );
    let diff = cache.remove("gym", "a");
    assert_eq!(removed(&diff.removed), [("gym", "a")]);
    assert!(diff.added.is_empty() && diff.updated.is_empty());
    assert!(cache.remove("gym", "a").is_empty());
    assert!(cache.remove("nobody", "a").is_empty());
    assert_eq!(keys(&cache.all()), ["b"]);
    assert_eq!(cache.keys_of("gym").collect::<Vec<_>>(), ["b"]);
    cache.remove("gym", "b");
    assert!(cache.is_empty());
}

#[test]
fn cache_diff_merge_and_is_empty() {
    let mut a = ProposalDiff::default();
    assert!(a.is_empty());
    let mut other = ProposalCache::new();
    let b = apply_plain(&mut other, "gym", fresh(vec![prop("a", "A")]));
    a.merge(b);
    assert!(!a.is_empty());
    assert_eq!(keys(&a.added), ["a"]);
}
