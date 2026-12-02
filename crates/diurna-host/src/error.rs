//! Error types of the host: [`CallError`] for one failed hook call and
//! [`HostError`] for loading and addressing plugins.

use diurna_sdk::ManifestError;
use thiserror::Error;

/// Why one hook call of a plugin failed.
///
/// Every variant counts as a failure of the plugin for health tracking (see
/// [`Health`](crate::Health)); none of them is ever allowed to take the host
/// down.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CallError {
    /// The plugin returned an error from `plan`; the message is meant for the
    /// user.
    #[error("{0}")]
    Plugin(String),
    /// The plugin panicked (native) or trapped (WASM). The message is the
    /// panic payload or trap description.
    #[error("plugin panicked: {0}")]
    Panicked(String),
    /// The call ran past its deadline. Reserved for the WASM runtime; the
    /// native runtime cannot interrupt a call and never returns it.
    #[error("plugin call timed out")]
    Timeout,
    /// The call used up its fuel budget. Reserved for the WASM runtime.
    #[error("plugin call ran out of fuel")]
    OutOfFuel,
    /// The call returned, but its output failed the host's sanity checks.
    #[error("invalid plugin output: {0}")]
    InvalidOutput(String),
}

/// Why a plugin could not be loaded into a runtime or the registry, or why a
/// registry request was refused.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum HostError {
    /// The plugin's manifest failed [`Info::validate`](diurna_sdk::Info::validate).
    #[error("invalid manifest: {0}")]
    InvalidManifest(#[from] ManifestError),
    /// `describe` panicked.
    #[error("describe panicked: {0}")]
    DescribePanicked(String),
    /// A plugin with this id is already registered.
    #[error("plugin `{0}` is already registered")]
    DuplicatePlugin(String),
    /// Another plugin already declares this item type or extension id.
    #[error("plugin `{plugin}` declares `{id}`, which plugin `{owner}` already declares")]
    IdClash {
        /// The plugin being registered.
        plugin: String,
        /// The clashing item type or extension id.
        id: String,
        /// The plugin that declared it first.
        owner: String,
    },
    /// The manifest names a collection that no plugin could serve: it
    /// `reads` a collection its owner (already registered) does not declare,
    /// or it has a `ref` field or cell into a collection it neither owns nor
    /// `reads`. A read whose owner is not registered yet is accepted (D54).
    #[error("plugin `{plugin}` refers to the collection `{collection}`, which it can't have")]
    UnknownCollection {
        /// The plugin being registered.
        plugin: String,
        /// The collection id.
        collection: String,
    },
    /// The plugin is protected (built in) and cannot be replaced.
    #[error("`{0}` is a built-in plugin and can't be replaced")]
    Protected(String),
    /// No plugin with this id is registered.
    #[error("no plugin `{0}` is registered")]
    UnknownPlugin(String),
    /// The plugin does not declare this extension.
    #[error("plugin `{plugin}` has no extension `{extension}`")]
    UnknownExtension {
        /// The plugin that was asked.
        plugin: String,
        /// The extension id.
        extension: String,
    },
}
