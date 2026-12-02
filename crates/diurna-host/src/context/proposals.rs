//! Proposals as items (D22, D39).
//!
//! Plugins see the standing proposals of other plugins as if they were
//! planned items, so that next week's planned sleep blocks free time before
//! it is logged. Ghost proposals are timed the same way, so that extensions
//! can attach overhead to them, but only for the occupancy of the visible
//! window; plugins never see them in a context. This module turns the
//! [`OfferedProposal`]s the caller passes into [`PassItem`]s and decides
//! which of them take part in a pass.

use std::collections::HashMap;

use diurna_sdk::{Item, Mode, PluginData, Proposal};

use super::windows::{Wanted, Windows};
use super::{CheckRequest, ContextError, OfferedProposal, PassItem, RecomputePass};
use crate::occupied::occupy;
use crate::{item_id, Registry};

/// Adds the proposals of `offered` to `items` (the real items of the pass),
/// unless already accepted.
///
/// Standing proposals inside `wanted` become pass items that plan and check
/// contexts may use. Ghost proposals inside `ghost_range` (the visible
/// window, if the pass has one) become ghost items, which are timed but
/// only used for occupancy (D39).
///
/// A proposal counts as accepted when a real item of the same type has its
/// key as `source`. Only the items of the pass are checked, see the
/// "Accepted proposals" note of the `context` module docs.
pub(super) fn add_proposals(
    items: &mut Vec<PassItem>,
    offered: &[OfferedProposal],
    wanted: &[Wanted<'_>],
    ghost_range: Option<Wanted<'_>>,
) {
    let accepted: Vec<(String, String)> = items
        .iter()
        .filter_map(|i| Some((i.item.type_id.clone(), i.item.source.clone()?)))
        .collect();
    for offer in offered {
        let p = &offer.proposal;
        if accepted.iter().any(|(t, k)| *t == p.type_id && *k == p.key) {
            continue;
        }
        match p.mode {
            Mode::Standing if wanted.iter().any(|w| w.wants(p.date, &p.type_id)) => {
                items.push(PassItem::proposal(
                    proposal_item(&offer.plugin, p),
                    &offer.plugin,
                ));
            }
            Mode::Ghost if ghost_range.is_some_and(|w| w.wants(p.date, &p.type_id)) => {
                items.push(PassItem::ghost(
                    proposal_item(&offer.plugin, p),
                    &offer.plugin,
                ));
            }
            _ => {}
        }
    }
}

/// A proposal as an item: id `proposal:<plugin>:<key>`, `source` = the key, the plan fields as the proposing plugin's `data`, no actual.
fn proposal_item(plugin: &str, p: &Proposal) -> Item {
    let mut item = Item::new(
        item_id::proposal(plugin, &p.key),
        &p.type_id,
        &p.title,
        p.date,
        p.planned,
    );
    item.source = Some(p.key.clone());
    if !p.plan.is_empty() {
        item.data.push(PluginData {
            plugin: plugin.to_owned(),
            plan: p.plan.clone(),
            actual: Vec::new(),
        });
    }
    item
}

impl RecomputePass {
    /// This pass with another set of proposals (standing and ghost), without
    /// reading the calendar or timing the items again. Used when a recompute's `plan`
    /// calls changed the standing proposals and the check contexts must show
    /// the new ones (D25) and the occupancy the new ghosts.
    ///
    /// The real items and the proposal items that did not change keep their
    /// `occupied` span and attachments. Added and changed proposals are
    /// timed in one extra batch per extension, which is not a health event
    /// (see [`Registry::timing_batch_unrecorded`]), so the recompute stays
    /// one timing event per extension. Extensions that fall back to the
    /// cache in that batch are added to [`RecomputePass::stale`].
    ///
    /// # Errors
    ///
    /// [`ContextError::Date`] if the windows of the pass cannot be rebuilt
    /// (never, for a pass that was built), [`ContextError::Host`] if a
    /// plugin is unknown.
    pub fn with_offered(
        &self,
        registry: &Registry,
        offered: &[OfferedProposal],
    ) -> Result<RecomputePass, ContextError> {
        let windows = Windows::new(
            self.moment.today,
            &self.plans,
            &self.summaries,
            self.check.as_ref(),
        )?;
        let mut items: Vec<PassItem> = self
            .items
            .iter()
            .filter(|i| i.proposer.is_none())
            .cloned()
            .collect();
        let first_proposal = items.len();
        let ghost_range = self.check.as_ref().map(CheckRequest::ghost_range);
        add_proposals(&mut items, offered, &windows.proposals, ghost_range);

        let before: HashMap<&str, &PassItem> = self
            .items
            .iter()
            .filter(|i| i.proposer.is_some())
            .map(|i| (i.item.id.as_str(), i))
            .collect();
        let mut fresh = Vec::new();
        for (at, slot) in items.iter_mut().enumerate().skip(first_proposal) {
            // The old item was timed; compare it as it was before.
            let same = before.get(slot.item.id.as_str()).filter(|old| {
                let mut untimed = old.item.clone();
                untimed.occupied = untimed.planned;
                // The mode is not in the item: a key can flip between
                // standing and ghost, and then the old entry is wrong.
                old.ghost == slot.ghost && untimed == slot.item
            });
            match same {
                Some(old) => *slot = (*old).clone(),
                None => fresh.push(at),
            }
        }

        let mut stale = self.stale.clone();
        if !fresh.is_empty() {
            let mut plain: Vec<Item> = fresh.iter().map(|&at| items[at].item.clone()).collect();
            let occupancy = occupy(
                registry,
                self.moment.now_ms,
                &mut plain,
                &self.timing_settings,
                false,
            )?;
            for ((&at, item), attachments) in fresh.iter().zip(plain).zip(occupancy.attachments) {
                items[at].item = item;
                items[at].attachments = attachments;
            }
            for timing in occupancy.stale {
                if !stale.contains(&timing) {
                    stale.push(timing);
                }
            }
        }
        items.sort_by(|a, b| {
            let key = |i: &PassItem| (i.item.date, i.item.planned.start);
            (key(a), &a.item.id).cmp(&(key(b), &b.item.id))
        });
        Ok(RecomputePass {
            moment: self.moment,
            items,
            plans: self.plans.clone(),
            summaries: self.summaries.clone(),
            timing_settings: self.timing_settings.clone(),
            check: self.check.clone(),
            stale,
        })
    }
}
