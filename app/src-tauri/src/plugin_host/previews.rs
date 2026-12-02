//! The previews of commands, remembered until the data changes (D55).
//!
//! `preview_command` stores what `prepare` answered under the command, its
//! target and a token fingerprinting the data it saw; `run_command` takes it
//! back if the token still matches, instead of asking the plugin again.

use diurna_sdk::Prepared;

use super::PluginHost;

/// How many previews are kept; the oldest goes first.
const KEPT: usize = 8;

/// What a preview was for: the plugin, the command and its target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewKey {
    /// The plugin id.
    pub plugin: String,
    /// The command id.
    pub command: String,
    /// The stored item id of the target, if the command acts on an item.
    pub item_id: Option<String>,
    /// The date of the target occurrence or day.
    pub date: Option<String>,
}

/// One remembered preview.
pub(super) struct CachedPreview {
    key: PreviewKey,
    token: String,
    prepared: Prepared,
}

impl PluginHost {
    /// A number that changes whenever a plugin is registered, replaced,
    /// removed, switched on or off or re-enabled: part of a command token, so
    /// that a preview of a plugin that has since changed is never reused.
    pub fn plugins_epoch(&self) -> u64 {
        self.epoch.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Marks the set of running plugins as changed, see
    /// [`PluginHost::plugins_epoch`].
    pub(super) fn bump_epoch(&self) {
        self.epoch.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }

    /// Remembers `prepared` as the preview for `key` at `token`, replacing
    /// the earlier one for the same key.
    pub fn remember_preview(&self, key: PreviewKey, token: String, prepared: Prepared) {
        let mut previews = self.previews.lock().unwrap_or_else(|e| e.into_inner());
        previews.retain(|p| p.key != key);
        if previews.len() >= KEPT {
            previews.remove(0);
        }
        previews.push(CachedPreview {
            key,
            token,
            prepared,
        });
    }

    /// The remembered preview for `key`, if it was made at `token`.
    pub fn recall_preview(&self, key: &PreviewKey, token: &str) -> Option<Prepared> {
        let previews = self.previews.lock().unwrap_or_else(|e| e.into_inner());
        previews
            .iter()
            .find(|p| p.key == *key && p.token == token)
            .map(|p| p.prepared.clone())
    }

    /// Every proposal on offer, with its plugin, as contexts take them.
    pub fn offered(&self) -> Vec<diurna_host::OfferedProposal> {
        self.lock().cache.offered()
    }
}
