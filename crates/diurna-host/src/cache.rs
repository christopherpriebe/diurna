//! The [`ProposalCache`]: the proposals currently on offer, per plugin.
//!
//! See "Host architecture" (recompute loop, step 5) and "Accepting and
//! dismissing" in `docs/plugin-architecture.md`. The cache is where the plan
//! results of a recompute end up. It is plain data and pure: it reads
//! neither the store nor a clock. The caller says which keys the user
//! dismissed and which are already items (see [`CalendarSource`]), and the
//! cache says what changed.
//!
//! # Applying a plan result
//!
//! [`ProposalCache::apply`] replaces the proposals of one plugin:
//!
//! 1. **Fresh result.** The new proposals replace the old ones.
//! 2. **Stale result** ([`Outcome::stale`], the plugin failed or is paused).
//!    The proposals the cache already has stay and are marked stale
//!    (`stale = true`); nothing is added or removed because of the plugin.
//!    The outcome's own list is ignored: it is the registry's copy of the
//!    last good output, and the cache's is the same minus what the user
//!    decided since.
//! 3. **User decisions.** Whatever the result, proposals whose key was
//!    dismissed, or whose key is the `source` of an item of the proposal's
//!    own type, are dropped. Dismissed keys never come back, even if the
//!    plugin keeps proposing them; an accepted proposal is gone as soon as
//!    its item exists. Both are user decisions, so they also apply to a
//!    stale plugin's kept proposals.
//! 4. **Diff.** By key, per plugin: new keys are `added`, keys with a
//!    different [`CachedProposal`] (content, or the stale flag) are
//!    `updated`, keys that were there and are not any more are `removed`.
//!    Recomputing the same proposals gives an empty diff.
//!
//! A key identifies a proposal only together with its plugin: two plugins may
//! use the same key.
//!
//! # Ghost and standing
//!
//! Both modes are held alike. [`ProposalCache::standing`] returns the
//! standing ones, as the input of the next
//! [`ContextBuilder::pass`](crate::ContextBuilder::pass) (D22: other plugins
//! see them as planned items). A standing proposal becomes a real item when
//! the user logs an actual or edits it; the app does that by creating the
//! item with `source` set to the key, which makes the next
//! [`apply`](ProposalCache::apply) drop the proposal, or earlier by calling
//! [`ProposalCache::remove`].
//!
//! Order is deterministic: plugins by id, proposals by key.

use std::collections::{BTreeMap, HashSet};

use diurna_sdk::{Mode, Proposal};

use crate::{OfferedProposal, Outcome};

/// A proposal, who made it and whether it is out of date.
#[derive(Debug, Clone, PartialEq)]
pub struct CachedProposal {
    /// The proposing plugin's id.
    pub plugin: String,
    /// The proposal, as the plugin returned it.
    pub proposal: Proposal,
    /// True if the plugin failed (or is paused) since this was proposed; the
    /// UI marks it as stale (see "Failures" in the architecture doc).
    pub stale: bool,
}

/// Identifies a proposal: the plugin and its key.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProposalRef {
    /// The proposing plugin's id.
    pub plugin: String,
    /// The proposal's key.
    pub key: String,
}

/// What changed in the cache, by key.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProposalDiff {
    /// Keys that were not in the cache before.
    pub added: Vec<CachedProposal>,
    /// Keys whose proposal changed (content or stale flag); the new value.
    pub updated: Vec<CachedProposal>,
    /// Keys that are gone: not proposed any more, dismissed or accepted.
    pub removed: Vec<ProposalRef>,
}

impl ProposalDiff {
    /// Whether nothing changed.
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.updated.is_empty() && self.removed.is_empty()
    }

    /// Appends the changes of `other`. Meant for the diffs of different
    /// plugins; the result is not normalised if both touch the same key.
    pub fn merge(&mut self, other: ProposalDiff) {
        self.added.extend(other.added);
        self.updated.extend(other.updated);
        self.removed.extend(other.removed);
    }
}

/// The proposals currently on offer. See the module docs.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProposalCache {
    /// Plugin id to key to proposal. Plugins without proposals are absent.
    plugins: BTreeMap<String, BTreeMap<String, CachedProposal>>,
}

impl ProposalCache {
    /// An empty cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// Replaces the proposals of `plugin` with the result of its `plan` and
    /// returns what changed. `dismissed` are the keys the user dismissed for
    /// this plugin, `accepted` the `(type id, source)` pairs of existing items
    /// (see [`CalendarSource::accepted_sources`](crate::CalendarSource)).
    /// The rules are in the module docs.
    pub fn apply(
        &mut self,
        plugin: &str,
        outcome: Outcome<Vec<Proposal>>,
        dismissed: &HashSet<String>,
        accepted: &HashSet<(String, String)>,
    ) -> ProposalDiff {
        let old = self.plugins.remove(plugin).unwrap_or_default();
        let mut new: BTreeMap<String, CachedProposal> = if outcome.stale {
            old.iter()
                .map(|(key, c)| {
                    let stale = CachedProposal {
                        stale: true,
                        ..c.clone()
                    };
                    (key.clone(), stale)
                })
                .collect()
        } else {
            outcome
                .value
                .into_iter()
                .map(|proposal| {
                    let key = proposal.key.clone();
                    let cached = CachedProposal {
                        plugin: plugin.to_owned(),
                        proposal,
                        stale: false,
                    };
                    (key, cached)
                })
                .collect()
        };
        new.retain(|key, c| {
            !dismissed.contains(key)
                && !accepted.contains(&(c.proposal.type_id.clone(), key.clone()))
        });

        let mut diff = ProposalDiff::default();
        for (key, cached) in &new {
            match old.get(key) {
                None => diff.added.push(cached.clone()),
                Some(before) if before != cached => diff.updated.push(cached.clone()),
                Some(_) => {}
            }
        }
        for key in old.keys().filter(|k| !new.contains_key(*k)) {
            diff.removed.push(ProposalRef {
                plugin: plugin.to_owned(),
                key: key.clone(),
            });
        }
        if !new.is_empty() {
            self.plugins.insert(plugin.to_owned(), new);
        }
        diff
    }

    /// Takes one proposal out of the cache, e.g. right after the user
    /// dismissed or accepted it, without waiting for the next recompute.
    /// Returns the change, with the proposal in `removed` if it was there,
    /// ready to be sent as an event; empty if it was not.
    pub fn remove(&mut self, plugin: &str, key: &str) -> ProposalDiff {
        let mut diff = ProposalDiff::default();
        let Some(proposals) = self.plugins.get_mut(plugin) else {
            return diff;
        };
        if proposals.remove(key).is_some() {
            diff.removed.push(ProposalRef {
                plugin: plugin.to_owned(),
                key: key.to_owned(),
            });
        }
        if proposals.is_empty() {
            self.plugins.remove(plugin);
        }
        diff
    }

    /// One proposal, if it is on offer.
    pub fn get(&self, plugin: &str, key: &str) -> Option<&CachedProposal> {
        self.plugins.get(plugin)?.get(key)
    }

    /// The proposals of one plugin, by key.
    pub fn of_plugin<'a>(&'a self, plugin: &str) -> impl Iterator<Item = &'a CachedProposal> {
        self.plugins
            .get(plugin)
            .into_iter()
            .flat_map(|m| m.values())
    }

    /// The keys of the proposals of one plugin.
    pub fn keys_of<'a>(&'a self, plugin: &str) -> impl Iterator<Item = &'a str> {
        self.plugins
            .get(plugin)
            .into_iter()
            .flat_map(|m| m.keys().map(String::as_str))
    }

    /// Every proposal, by plugin id and key.
    pub fn all(&self) -> Vec<CachedProposal> {
        self.plugins
            .values()
            .flat_map(|m| m.values())
            .cloned()
            .collect()
    }

    /// Number of proposals.
    pub fn len(&self) -> usize {
        self.plugins.values().map(BTreeMap::len).sum()
    }

    /// Whether there are no proposals.
    pub fn is_empty(&self) -> bool {
        self.plugins.is_empty()
    }

    /// The standing proposals of all plugins, stale ones included, as
    /// [`OfferedProposal`]s.
    ///
    /// The recompute passes [`offered`](Self::offered) to the context builder
    /// instead; this is the standing subset, which the recompute uses to
    /// remember the types of standing proposals that go away (the name stays
    /// because that is what it selects, mode by mode).
    pub fn standing(&self) -> Vec<OfferedProposal> {
        self.plugins
            .values()
            .flat_map(|m| m.values())
            .filter(|c| c.proposal.mode == Mode::Standing)
            .map(|c| OfferedProposal {
                plugin: c.plugin.clone(),
                proposal: c.proposal.clone(),
            })
            .collect()
    }

    /// Every proposal of all plugins, ghosts included, in the form
    /// [`ContextBuilder::pass`](crate::ContextBuilder::pass) takes. The
    /// builder only times the ghosts, for the occupancy of the visible window
    /// (D39).
    pub fn offered(&self) -> Vec<OfferedProposal> {
        self.plugins
            .values()
            .flat_map(|m| m.values())
            .map(|c| OfferedProposal {
                plugin: c.plugin.clone(),
                proposal: c.proposal.clone(),
            })
            .collect()
    }
}
