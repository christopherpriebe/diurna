//! [`Snapshot`]: the plugin outputs the frontend should currently show.

use diurna_core::Date;
use diurna_host::{
    DayWarning, ItemOccupancy, ItemWarning, PluginStats, PluginWarning, RecomputeResult,
    StalePlugin, StaleTiming,
};
use diurna_sdk::Hook;

/// What the frontend should currently show of the outputs of `check`,
/// `summarize` and the extensions: the accumulation of the
/// [`RecomputeResult`]s so far.
///
/// A result replaces the warnings of the plugins it checked, the stats of the
/// plugins it summarized, and (when it read a window) the whole occupancy, and
/// keeps the rest, which is the merge rule the frontend applies to the event.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    /// The warnings about items of every plugin checked so far.
    pub warnings: Vec<ItemWarning>,
    /// The warnings about days of every plugin checked so far.
    pub day_warnings: Vec<DayWarning>,
    /// The warnings about plugins of every plugin checked so far.
    pub plugin_warnings: Vec<PluginWarning>,
    /// The stats of every plugin summarized so far.
    pub stats: Vec<PluginStats>,
    /// The plugins with stale output, with the hooks that are stale. A run
    /// makes the hooks it ran fresh again before adding what is stale in it.
    pub stale: Vec<StalePlugin>,
    /// Extensions served from their cache in the latest recompute.
    pub stale_timing: Vec<StaleTiming>,
    /// The window of the latest occupancy and the occupancy itself.
    pub occupancy: Option<((Date, Date), Vec<ItemOccupancy>)>,
}

impl Snapshot {
    /// Drops everything about plugin `plugin`, which was removed or switched
    /// off: its warnings, stats, stale markers, the occupancy entries of its
    /// proposals and the attachments it contributed to the other entries
    /// (whose occupied span shrinks back to what remains).
    pub(super) fn forget(&mut self, plugin: &str) {
        self.warnings.retain(|w| w.plugin != plugin);
        self.day_warnings.retain(|w| w.plugin != plugin);
        self.plugin_warnings.retain(|w| w.plugin != plugin);
        self.stats.retain(|s| s.plugin != plugin);
        self.stale.retain(|s| s.plugin != plugin);
        self.stale_timing.retain(|s| s.plugin != plugin);
        if let Some((_, items)) = &mut self.occupancy {
            items.retain(|item| !item.is_proposal_of(plugin));
            for item in items {
                item.without_attachments_of(plugin);
            }
        }
    }

    /// Merges `result` in; see the type docs.
    pub(super) fn absorb(&mut self, result: &RecomputeResult) {
        // Plugins that were checked again are replaced, the others kept.
        let kept = |plugin: &String| !result.checked.contains(plugin);
        self.warnings.retain(|w| kept(&w.plugin));
        self.warnings.extend(result.warnings.iter().cloned());
        self.day_warnings.retain(|w| kept(&w.plugin));
        self.day_warnings
            .extend(result.day_warnings.iter().cloned());
        self.plugin_warnings.retain(|w| kept(&w.plugin));
        self.plugin_warnings
            .extend(result.plugin_warnings.iter().cloned());
        self.stats
            .retain(|s| !result.summarized.contains(&s.plugin));
        self.stats.extend(result.stats.iter().cloned());

        // A hook that ran again is fresh unless the result says otherwise.
        for entry in &mut self.stale {
            entry.hooks.retain(|hook| match hook {
                Hook::Plan => !result.planned.contains(&entry.plugin),
                Hook::Summarize => !result.summarized.contains(&entry.plugin),
                Hook::Check => !result.checked.contains(&entry.plugin),
                // Only plan, check and summarize are ever reported stale; the
                // rest are listed so a new hook has to be placed here.
                Hook::Timing | Hook::Parse | Hook::Command | Hook::Validate | Hook::Upgrade => true,
            });
        }
        self.stale.retain(|entry| !entry.hooks.is_empty());
        for new in &result.stale {
            match self.stale.iter_mut().find(|e| e.plugin == new.plugin) {
                Some(entry) => {
                    entry.hooks.extend(new.hooks.iter().copied());
                    entry.hooks.sort();
                    entry.hooks.dedup();
                    entry.error.clone_from(&new.error);
                }
                None => self.stale.push(new.clone()),
            }
        }

        self.stale_timing.clone_from(&result.stale_timing);
        if let Some(window) = result.occupancy_window {
            self.occupancy = Some((window, result.occupancy.clone()));
        }
    }
}

#[cfg(test)]
mod tests {
    use diurna_host::{OccupancyAttachment, ProposalDiff};
    use diurna_sdk::{Severity, Span, Stat};

    use super::*;

    fn warning(plugin: &str, message: &str) -> ItemWarning {
        ItemWarning {
            plugin: plugin.into(),
            item_id: "i".into(),
            field: None,
            severity: Severity::Info,
            message: message.into(),
            stale: false,
        }
    }

    fn stats(plugin: &str, value: &str) -> PluginStats {
        PluginStats {
            plugin: plugin.into(),
            stats: vec![Stat::new("n", value)],
            stale: false,
        }
    }

    fn stale(plugin: &str, hooks: &[Hook]) -> StalePlugin {
        StalePlugin {
            plugin: plugin.into(),
            hooks: hooks.to_vec(),
            error: Some("boom".into()),
        }
    }

    fn result() -> RecomputeResult {
        RecomputeResult {
            proposals: ProposalDiff::default(),
            ..RecomputeResult::default()
        }
    }

    #[test]
    fn snapshot_replaces_the_warnings_of_checked_plugins_and_the_stats_of_planned_ones() {
        let mut snapshot = Snapshot::default();
        snapshot.absorb(&RecomputeResult {
            checked: vec!["a".into(), "b".into()],
            warnings: vec![warning("a", "a1"), warning("b", "b1")],
            planned: vec!["a".into(), "b".into()],
            summarized: vec!["a".into(), "b".into()],
            stats: vec![stats("a", "1"), stats("b", "1")],
            ..result()
        });

        // Only `a` is checked again, and now has no warnings; only `b` is
        // planned again.
        snapshot.absorb(&RecomputeResult {
            checked: vec!["a".into()],
            planned: vec!["b".into()],
            summarized: vec!["b".into()],
            stats: vec![stats("b", "2")],
            ..result()
        });

        let messages: Vec<&str> = snapshot
            .warnings
            .iter()
            .map(|w| w.message.as_str())
            .collect();
        assert_eq!(messages, ["b1"]);
        let values: Vec<(&str, &str)> = snapshot
            .stats
            .iter()
            .map(|s| (s.plugin.as_str(), s.stats[0].value.as_str()))
            .collect();
        assert_eq!(values, [("a", "1"), ("b", "2")]);
    }

    #[test]
    fn snapshot_keeps_the_stale_hooks_a_run_did_not_redo() {
        let mut snapshot = Snapshot::default();
        snapshot.absorb(&RecomputeResult {
            planned: vec!["a".into()],
            summarized: vec!["a".into()],
            checked: vec!["a".into()],
            stale: vec![stale("a", &[Hook::Plan, Hook::Check])],
            ..result()
        });

        // A plan-only run succeeds: plan is fresh, check is still stale.
        snapshot.absorb(&RecomputeResult {
            planned: vec!["a".into()],
            summarized: vec!["a".into()],
            ..result()
        });
        assert_eq!(snapshot.stale, [stale("a", &[Hook::Check])]);

        // A check-only run fails again for another hook set.
        snapshot.absorb(&RecomputeResult {
            checked: vec!["a".into()],
            stale: vec![stale("a", &[Hook::Check])],
            ..result()
        });
        assert_eq!(snapshot.stale, [stale("a", &[Hook::Check])]);

        // A full successful run clears it.
        snapshot.absorb(&RecomputeResult {
            planned: vec!["a".into()],
            summarized: vec!["a".into()],
            checked: vec!["a".into()],
            ..result()
        });
        assert!(snapshot.stale.is_empty());
    }

    #[test]
    fn snapshot_forgets_a_removed_plugin_and_keeps_the_others() {
        let mut snapshot = Snapshot::default();
        snapshot.absorb(&RecomputeResult {
            planned: vec!["a".into(), "b".into()],
            summarized: vec!["a".into(), "b".into()],
            checked: vec!["a".into(), "b".into()],
            warnings: vec![warning("a", "a1"), warning("b", "b1")],
            stats: vec![stats("a", "1"), stats("b", "1")],
            stale: vec![stale("a", &[Hook::Plan])],
            ..result()
        });
        snapshot.forget("a");
        assert_eq!(snapshot.warnings.len(), 1);
        assert_eq!(snapshot.warnings[0].plugin, "b");
        assert_eq!(snapshot.stats.len(), 1);
        assert!(snapshot.stale.is_empty());
    }

    #[test]
    fn snapshot_forget_shrinks_the_occupied_span_and_drops_the_plugins_proposal_entries() {
        let day = Date::new(2026, 10, 11).unwrap();
        let attachment = |plugin: &str, start, end| OccupancyAttachment {
            plugin: plugin.into(),
            extension: format!("{plugin}/travel"),
            label: "travel".into(),
            span: Span::new(start, end),
            stale: false,
        };
        let entry = |item_id: &str, attachments: Vec<OccupancyAttachment>| ItemOccupancy {
            item_id: item_id.into(),
            date: day,
            actual: None,
            planned: Span::new(600, 660),
            occupied: Span::new(540, 720),
            attachments,
        };
        let mut snapshot = Snapshot::default();
        snapshot.absorb(&RecomputeResult {
            occupancy_window: Some((day, day)),
            occupancy: vec![
                entry(
                    "item",
                    vec![attachment("a", 540, 600), attachment("b", 660, 720)],
                ),
                entry("proposal:a:run", vec![]),
                entry("proposal:b:run", vec![]),
            ],
            ..result()
        });

        snapshot.forget("a");

        let (_, items) = snapshot.occupancy.unwrap();
        let ids: Vec<&str> = items.iter().map(|i| i.item_id.as_str()).collect();
        assert_eq!(ids, ["item", "proposal:b:run"]);
        assert_eq!(items[0].attachments.len(), 1);
        assert_eq!(items[0].occupied, Span::new(600, 720));
    }

    #[test]
    fn snapshot_keeps_the_occupancy_of_runs_that_read_no_window() {
        let day = Date::new(2026, 10, 11).unwrap();
        let mut snapshot = Snapshot::default();
        snapshot.absorb(&RecomputeResult {
            occupancy_window: Some((day, day)),
            occupancy: vec![],
            ..result()
        });
        snapshot.absorb(&result());
        assert_eq!(snapshot.occupancy, Some(((day, day), vec![])));
    }
}
