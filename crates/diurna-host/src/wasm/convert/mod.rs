//! Conversions between the host's generated WIT bindings and the SDK types,
//! one module per contract the host binds.
//!
//! The SDK speaks 0.2. `v02` converts to and from the bindings of
//! `diurna:plugin@0.2.0`; the code is the SDK's `wit_convert!` macro, which
//! the guest side expands over its own generated types (the two generators
//! emit distinct Rust types for the same WIT). A future contract gets a module
//! next to it.
//!
//! Direction matters. The host sends items and contexts (SDK to WIT,
//! infallible) and receives manifests, attachments, proposals, warnings and
//! stats (WIT to SDK, where a `date` string from the plugin may be
//! malformed, which is [`ConvertError`]).

pub(super) mod v02;

/// The plugin returned a value that is not valid WIT-level data (today only:
/// a date that is not `YYYY-MM-DD`).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid date {0:?} from the plugin")]
pub struct ConvertError(pub String);
