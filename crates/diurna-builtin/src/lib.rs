//! The plugins Diurna ships with, linked natively into the app.
//!
//! Each built-in is an ordinary [`Plugin`](diurna_sdk::Plugin), so the host
//! treats it like any other plugin; the only difference is that it is compiled
//! into the app and run by a `NativeRuntime` instead of loaded from a wasm
//! file.
//!
//! # Built-ins
//!
//! | Plugin id | Module | Provides |
//! |-----------|--------|----------|
//! | `core` | [`items`] | the item types `core/event` and `core/block` |
//! | `core-sleep` | [`sleep`] | the item type `core-sleep/night`, the nightly sleep plan, the sleep conflict warning and the weekly sleep average |
//! | `core-overhead` | [`overhead`] | the extension `core-overhead/steps` (segments before and after any item, attached as occupied time) and the presets helpers |
//!
//! # Registering them
//!
//! `diurna-api`'s plugin host (shared by the app and the command line) makes
//! one call, `register_builtins`, at start-up, passing its
//! `Registry` and the sink for plugin log output. It registers every built-in
//! listed above. A new built-in is added by adding its module and one line to
//! that function.
//!
//! # Features
//!
//! - `host` (default): enables `register_builtins` and the dependency on
//!   `diurna-host`. Without it the crate contains only the plugin definitions
//!   and does not depend on the host, which keeps the door open for compiling
//!   the built-ins to `wasm32` later.

#![warn(missing_docs)]

pub mod items;
pub mod overhead;
pub mod sleep;

/// The ids of the built-in plugins. A plugin component may not use one of
/// them (`cargo xtask install` and the app refuse it).
pub const BUILTIN_IDS: [&str; 3] = [items::PLUGIN_ID, sleep::PLUGIN_ID, overhead::PLUGIN_ID];

#[cfg(feature = "host")]
pub use registration::register_builtins;

#[cfg(feature = "host")]
mod registration {
    use std::sync::Arc;

    use diurna_host::{HostError, LogSink, NativeRuntime, Registry};

    use crate::items::CoreItems;
    use crate::overhead::Overhead;
    use crate::sleep::Sleep;

    /// Registers every built-in plugin in `registry`, with their log output
    /// sent to `sink`.
    ///
    /// Available with the `host` feature (on by default).
    ///
    /// # Errors
    ///
    /// The first [`HostError`] from loading or registering a built-in, for
    /// example when a plugin with the same id or item type is already
    /// registered. Built-ins registered before the failing one stay registered.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::sync::Arc;
    ///
    /// use diurna_builtin::register_builtins;
    /// use diurna_host::{LogBuffer, Registry};
    ///
    /// let registry = Registry::new();
    /// register_builtins(&registry, Arc::new(LogBuffer::default()))?;
    /// assert!(registry.info("core").is_ok());
    /// # Ok::<(), diurna_host::HostError>(())
    /// ```
    pub fn register_builtins(registry: &Registry, sink: Arc<dyn LogSink>) -> Result<(), HostError> {
        registry.register(NativeRuntime::<CoreItems>::new(sink.clone())?)?;
        registry.register(NativeRuntime::<Sleep>::new(sink.clone())?)?;
        registry.register(NativeRuntime::<Overhead>::new(sink)?)?;
        Ok(())
    }
}
