//! Slicing a [`RecomputePass`] into the contexts of single hooks.
//!
//! Slicing only filters and clones; nothing is read or timed here, so asking
//! for more contexts out of one pass is cheap. The rules for what goes into
//! which context are in the `context` module docs.

use diurna_core::MINUTES_PER_DAY;
use diurna_sdk::{Collection, Context, Date, Field, Item};

use super::{BuiltChecks, BuiltContext, PassItem, Range, ReaderRequest, RecomputePass};
use crate::{AppliedAttachment, HostError, ItemOccupancy, OccupancyAttachment};

/// An inclusive range of start dates. Items starting in it belong to a
/// context; so do those that started the day before and, thanks to their
/// `occupied` span, still run into the first day (D24).
#[derive(Clone, Copy)]
struct DateRange {
    from: Date,
    to: Date,
}

impl DateRange {
    fn admits(&self, item: &Item) -> bool {
        (item.date >= self.from && item.date <= self.to)
            || (item.date == self.day_before() && runs_past_midnight(item))
    }

    /// The lookback day. Dates were checked when the pass was made, so the
    /// fallback to `from` (which then adds nothing new) is never used.
    fn day_before(&self) -> Date {
        self.from.add_days(-1).unwrap_or(self.from)
    }
}

/// Whether an item dated the day before a window starts runs into it.
/// `occupied` rather than `planned` decides: an attachment can carry an item
/// over midnight.
fn runs_past_midnight(item: &Item) -> bool {
    item.occupied.end > MINUTES_PER_DAY
}

impl RecomputePass {
    /// The context for `plan` of `plugin_id`: the items of the types in its
    /// history request starting in its history windows, and the standing
    /// proposals of *other* plugins of those types from today on, with the
    /// proposal keys it had dismissed in the window. See the `context` module
    /// docs for the exact rules.
    ///
    /// # Errors
    ///
    /// [`HostError::UnknownPlugin`] if the plugin was not in the `plan` list
    /// of the pass.
    pub fn plan_context(&self, plugin_id: &str) -> Result<BuiltContext, HostError> {
        let req = find(&self.plans, plugin_id)?;
        Ok(self.reader_context(req, true))
    }

    /// The context for `summarize` of `plugin_id`: what its `plan` context
    /// holds, and the items of the types its history names over the view
    /// given to the pass, so a statistic can be about any range on screen.
    /// There are no dismissed keys.
    ///
    /// # Errors
    ///
    /// [`HostError::UnknownPlugin`] if the plugin was not in the `summarize`
    /// list of the pass.
    pub fn summarize_context(&self, plugin_id: &str) -> Result<BuiltContext, HostError> {
        let req = find(&self.summaries, plugin_id)?;
        Ok(self.reader_context(req, false))
    }

    /// The items a history request admits, as a context.
    fn reader_context(&self, req: &ReaderRequest, with_dismissed: bool) -> BuiltContext {
        let chosen: Vec<&PassItem> = self
            .items
            .iter()
            .filter(|i| {
                !i.ghost
                    && history_admits(
                        &i.item,
                        i.proposer.as_deref(),
                        &req.ranges,
                        self.moment.today,
                        // A planner recomputes its own proposals from
                        // history; feeding them back would double count.
                        Some(&req.id),
                    )
            })
            .collect();
        let mut context = self.context(
            req.horizon_end,
            &chosen,
            req.settings.clone(),
            req.collections.clone(),
        );
        if with_dismissed {
            context.dismissed.clone_from(&req.dismissed);
        }
        BuiltContext {
            context,
            attachments: attachments_of(&chosen),
        }
    }

    /// The contexts for `check` of every registered plugin over the visible
    /// window given to [`ContextBuilder::pass`](super::ContextBuilder::pass):
    /// every plugin's items and standing proposals in it, plus the plugin's
    /// own history request as in its plan context (D41), each item once.
    /// Empty if the pass was made without a window.
    pub fn check_contexts(&self) -> BuiltChecks {
        let Some(req) = &self.check else {
            return BuiltChecks {
                contexts: Vec::new(),
                attachments: Vec::new(),
            };
        };
        let visible = DateRange {
            from: req.visible_from,
            to: req.visible_to,
        };
        let mut contexts = Vec::new();
        let mut attachments = Vec::new();
        for plugin in &req.plugins {
            // The window's items and the plugin's history, once each (D41).
            let chosen: Vec<&PassItem> = self
                .items
                .iter()
                .filter(|i| {
                    !i.ghost
                        && (visible.admits(&i.item)
                            || history_admits(
                                &i.item,
                                i.proposer.as_deref(),
                                &plugin.ranges,
                                self.moment.today,
                                None,
                            ))
                })
                .collect();
            contexts.push((
                plugin.id.clone(),
                self.context(
                    req.visible_to,
                    &chosen,
                    plugin.settings.clone(),
                    plugin.collections.clone(),
                ),
            ));
            attachments.push(attachments_of(&chosen));
        }
        BuiltChecks {
            contexts,
            attachments,
        }
    }

    /// The occupied time of every item of the visible window: the items of
    /// [`check_contexts`](RecomputePass::check_contexts), proposals included,
    /// and the ghost proposals, which are timed for this only (D39). Items
    /// are in the order of the pass (date, planned start, id). An attachment
    /// is `stale` if its extension is in [`stale`](RecomputePass::stale).
    /// Empty if the pass was made without a window.
    pub fn occupancy(&self) -> Vec<ItemOccupancy> {
        let Some(req) = &self.check else {
            return Vec::new();
        };
        let visible = DateRange {
            from: req.visible_from,
            to: req.visible_to,
        };
        let is_stale = |a: &AppliedAttachment| {
            self.stale
                .iter()
                .any(|s| s.plugin == a.plugin && s.extension == a.extension)
        };
        self.items
            .iter()
            .filter(|i| visible.admits(&i.item))
            .map(|i| ItemOccupancy {
                item_id: i.item.id.clone(),
                date: i.item.date,
                actual: i.item.actual,
                planned: i.item.planned,
                occupied: i.item.occupied,
                attachments: i
                    .attachments
                    .iter()
                    .map(|a| OccupancyAttachment {
                        plugin: a.plugin.clone(),
                        extension: a.extension.clone(),
                        label: a.label.clone(),
                        span: a.span,
                        stale: is_stale(a),
                    })
                    .collect(),
            })
            .collect()
    }

    /// A context over clones of `chosen`.
    fn context(
        &self,
        horizon_end: Date,
        chosen: &[&PassItem],
        settings: Vec<Field>,
        collections: Vec<Collection>,
    ) -> Context {
        Context {
            today: self.moment.today,
            now: self.moment.now,
            horizon_end,
            items: chosen.iter().map(|i| i.item.clone()).collect(),
            settings,
            dismissed: Vec::new(),
            collections,
        }
    }
}

/// Whether an item belongs to a history request: some range covers its type
/// and it is a real item starting in the range, or a standing proposal (of
/// `proposer`) dated from `today` to the range's end. `not_proposer` leaves
/// out that plugin's own proposals.
fn history_admits(
    item: &Item,
    proposer: Option<&str>,
    ranges: &[Range],
    today: Date,
    not_proposer: Option<&str>,
) -> bool {
    ranges.iter().any(|range| {
        range.covers(&item.type_id)
            && match proposer {
                None => DateRange {
                    from: range.start,
                    to: range.end,
                }
                .admits(item),
                Some(p) => {
                    Some(p) != not_proposer
                        && DateRange {
                            from: today,
                            to: range.end,
                        }
                        .admits(item)
                }
            }
    })
}

/// The request of plugin `id` among `requests`.
fn find<'a>(requests: &'a [ReaderRequest], id: &str) -> Result<&'a ReaderRequest, HostError> {
    requests
        .iter()
        .find(|p| p.id == id)
        .ok_or_else(|| HostError::UnknownPlugin(id.to_owned()))
}

fn attachments_of(chosen: &[&PassItem]) -> Vec<Vec<AppliedAttachment>> {
    chosen.iter().map(|i| i.attachments.clone()).collect()
}
