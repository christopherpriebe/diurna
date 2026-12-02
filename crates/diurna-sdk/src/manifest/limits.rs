//! The limits of the contract: how much of anything the host accepts in a
//! manifest or in plugin output. Plugins can read them to stay within bounds.
//!
//! [`FieldDef::check`](crate::FieldDef::check) enforces the field-value limits,
//! [`Info::validate`](crate::Info::validate) the manifest ones, and the host's
//! output validation the rest.

/// Longest string, in bytes, accepted in a field value (text, choice and
/// segment labels, and strings in rows).
pub const MAX_FIELD_STRING_BYTES: usize = 4096;

/// Most segments accepted in one [`FieldValue::Segments`](crate::FieldValue::Segments).
pub const MAX_SEGMENTS: usize = 64;

/// Longest segment, in minutes, accepted in a [`FieldValue::Segments`](crate::FieldValue::Segments): one
/// day.
pub const MAX_SEGMENT_MINUTES: u32 = 24 * 60;

/// Most rows in one [`FieldValue::Rows`](crate::FieldValue::Rows).
pub const MAX_ROWS: usize = 200;

/// Most columns in a [`RowsSpec`](crate::RowsSpec).
pub const MAX_COLUMNS: usize = 16;

/// Largest encoded size of one field value, in bytes of its JSON form (the
/// form it is stored in).
pub const MAX_VALUE_BYTES: usize = 64 * 1024;

/// Longest help text or placeholder, in bytes.
pub const MAX_HELP_BYTES: usize = 512;

/// Most entries in any list a plugin returns from a hook, and in the lists
/// the host passes to one (dismissed keys): proposals, attachments, warnings,
/// stats. Readings and edits have their own, smaller limits
/// ([`MAX_READINGS`], [`MAX_EDITS`]).
pub const MAX_ENTRIES: usize = 1000;

/// Most edits in one [`Prepared`](crate::Prepared): a command is one action in
/// the palette, not a bulk import (D55).
pub const MAX_EDITS: usize = 200;

/// Most detail lines in one [`Prepared`](crate::Prepared).
pub const MAX_DETAILS: usize = 50;

/// Largest total size of the edits of one [`Prepared`](crate::Prepared), in
/// bytes of their JSON form (D55). One value is capped by
/// [`MAX_VALUE_BYTES`] already; this bounds the whole command.
pub const MAX_EDITS_BYTES: usize = 256 * 1024;

/// Most readings one plugin returns from one `parse` call (D55).
pub const MAX_READINGS: usize = 16;

/// Most ranges a [`HistoryRequest`](crate::HistoryRequest) may have.
pub const MAX_HISTORY_RANGES: usize = 8;

/// Most entries a [`CollectionDef`](crate::CollectionDef) may allow.
pub const MAX_COLLECTION_ENTRIES: u32 = 10_000;

/// Most entries of one collection the host puts in a plugin's context. A
/// longer collection is passed cut to this many entries, with
/// [`Collection::complete`](crate::Collection::complete) `false`.
pub const MAX_SNAPSHOT_ENTRIES: usize = 5000;
