//! Everything a plugin author usually needs, in one import:
//! `use diurna_sdk::prelude::*;`.
//!
//! Besides the SDK's own types it re-exports the small `diurna-core` pieces
//! plugins use: `Weekday`, `MINUTES_PER_DAY` and the time formatters
//! `fmt_time` and `fmt_dur` (the prototype's `fmtTime` and `fmtDur`).
//!
//! The `log` module is deliberately not included (a glob-imported `log` would
//! clash with the `log` crate); call `diurna_sdk::log::info!` and friends.
//!
//! The `export!` macro that registers a plugin with the host is a
//! `#[macro_export]` macro, so it is not re-exported here; call it as
//! `diurna_sdk::export!`.

pub use crate::{
    day_streaks, fmt_dur, fmt_time, merge_spans, night_clock, parse_entries, quoted, truncated,
    unreadable_entries_warning, unreadable_rows_warning, ActualEdit, Attachment, Cell, CellKind,
    CellValue, Collection, CollectionDef, ColumnDef, CommandDef, CommandTarget, Context,
    CoreReading, Date, DurationPrecision, DurationSpec, Edit, Entry, EntryDelete, EntryError,
    EntryPut, ExtensionDef, Field, FieldClear, FieldDef, FieldEdit, FieldKind, FieldRef,
    FieldValue, FreeSlot, HistoryRange, HistoryRequest, Hook, Info, Invocation, Item, ItemType,
    Kind, Layer, ManifestError, Minutes, Mode, NumberSpec, Owner, ParseInput, Phase, Plugin,
    PluginData, Prepared, Problem, Proposal, Reading, Row, RowsSpec, Segment, Severity,
    SlotOptions, Span, Stat, Stored, Subject, TextSpec, Totals, View, ViewKind, Warning, Week,
    Weekday, MINUTES_PER_DAY, NIGHT_CUTOFF, UPGRADE_COMMAND,
};
