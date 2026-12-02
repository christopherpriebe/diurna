//! The slash table of the quick-add line, cached per plugin epoch (D65).
//!
//! [`diurna_core::slash::table`] builds the commands from the item types and
//! parse keywords of the plugins that are on and not paused. The host keeps
//! the result as a [`SlashSet`] and builds it again only when
//! [`PluginHost::plugins_epoch`] moves, or when the set of plugins that count
//! changes without the epoch (a plugin that pauses). So a quick-add parse
//! reads the table without a store lock and without building anything, like
//! the preset names.
//!
//! Parse keywords that did not become names are written to their plugin's log
//! once per epoch.

use std::collections::HashMap;
use std::sync::Arc;

use diurna_core::quick::QuickType;
use diurna_core::slash::{self, PluginKeywords, Table, TypeInfo};
use diurna_core::{Minutes, MINUTES_PER_DAY};
use diurna_host::{Level, LogSink, Registry};
use diurna_sdk::{Hook, Info, Layer};

use super::PluginHost;

/// What the host knows about one item type that has a slash command.
#[derive(Debug, Clone)]
pub struct SlashType {
    /// The type as the quick-add parser reads a line: label, default length
    /// and whether it is a night (its layer is background, D52).
    pub quick: QuickType,
    /// The manifest colour of the type; empty for `/event` and `/block` while
    /// the `core` plugin is off.
    pub color: String,
    /// The name of the plugin that provides the type.
    pub plugin_name: String,
}

/// The slash table with what is needed to read a line against it.
#[derive(Debug)]
pub struct SlashSet {
    table: Table,
    types: HashMap<String, SlashType>,
}

impl SlashSet {
    /// The commands.
    pub fn table(&self) -> &Table {
        &self.table
    }

    /// The type `type_id`, if a plugin that counts provides it.
    pub fn type_of(&self, type_id: &str) -> Option<&SlashType> {
        self.types.get(type_id)
    }

    /// Builds the set from the manifests of `plugins`, in the order given
    /// (registration order). A plugin whose manifest cannot be read is left
    /// out.
    fn build(registry: &Registry, plugins: &[String]) -> SlashSet {
        let infos: Vec<Info> = plugins
            .iter()
            .filter_map(|id| registry.info(id).ok())
            .collect();
        let type_infos: Vec<TypeInfo<'_>> = infos
            .iter()
            .flat_map(|info| {
                info.item_types.iter().map(|ty| TypeInfo {
                    id: &ty.id,
                    label: &ty.label,
                    plugin: &info.id,
                })
            })
            .collect();
        let words: Vec<Vec<&str>> = infos
            .iter()
            .map(|info| info.parse_keywords.iter().map(String::as_str).collect())
            .collect();
        let keywords: Vec<PluginKeywords<'_>> = infos
            .iter()
            .zip(&words)
            .map(|(info, words)| PluginKeywords {
                plugin: &info.id,
                keywords: words,
                parse: info.provides(Hook::Parse),
            })
            .collect();
        let mut types: HashMap<String, SlashType> = infos
            .iter()
            .flat_map(|info| {
                info.item_types.iter().map(|ty| {
                    let minutes = Minutes::try_from(ty.default_minutes).unwrap_or(MINUTES_PER_DAY);
                    let night = ty.layer == Layer::Background;
                    let data = SlashType {
                        quick: QuickType::new(&ty.id, &ty.label, minutes, night),
                        color: ty.color.clone(),
                        plugin_name: info.name.clone(),
                    };
                    (ty.id.clone(), data)
                })
            })
            .collect();
        // `/event` and `/block` are built in: they work even if the `core`
        // plugin that provides the types is switched off.
        for quick in [QuickType::event(), QuickType::block()] {
            types.entry(quick.type_id.clone()).or_insert(SlashType {
                quick,
                color: String::new(),
                plugin_name: diurna_core::builtin::CORE_PLUGIN_ID.to_owned(),
            });
        }
        SlashSet {
            table: slash::table(&type_infos, &keywords),
            types,
        }
    }
}

/// The cached set, with what it was built for.
pub(super) struct SlashCache {
    epoch: u64,
    /// The plugins that counted (on and not paused), in registration order.
    plugins: Vec<String>,
    set: Arc<SlashSet>,
    /// The epoch whose dropped keywords have been logged.
    logged_epoch: Option<u64>,
}

impl PluginHost {
    /// The slash table now: the item types and parse keywords of the plugins
    /// that are on and not paused. It is built again when the plugin epoch
    /// moved or a plugin was paused or resumed, and reused otherwise.
    ///
    /// Takes only the host mutex, for a moment, and never the store lock.
    pub fn slash_set(&self) -> Arc<SlashSet> {
        let epoch = self.plugins_epoch();
        let plugins = self.counting_plugins();
        if let Some(cache) = &self.lock().slash {
            if cache.epoch == epoch && cache.plugins == plugins {
                return Arc::clone(&cache.set);
            }
        }
        // Built outside the host mutex: it reads the registry. Two threads
        // may build the same set; the result is the same.
        let set = Arc::new(SlashSet::build(&self.registry, &plugins));
        let log_now = {
            let mut shared = self.lock();
            let logged_epoch = shared.slash.as_ref().and_then(|c| c.logged_epoch);
            let log_now = logged_epoch != Some(epoch);
            shared.slash = Some(SlashCache {
                epoch,
                plugins,
                set: Arc::clone(&set),
                logged_epoch: if log_now { Some(epoch) } else { logged_epoch },
            });
            log_now
        };
        if log_now {
            for dropped in &set.table.dropped_keywords {
                self.logs
                    .log(&dropped.plugin, Level::Warn, &dropped.message());
            }
        }
        set
    }

    /// The ids of the plugins that are on and not paused, in registration
    /// order.
    fn counting_plugins(&self) -> Vec<String> {
        self.registry
            .list()
            .into_iter()
            .filter(|status| status.enabled && !status.health.is_paused())
            .map(|status| status.id)
            .collect()
    }
}
