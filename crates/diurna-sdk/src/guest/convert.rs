//! Conversions between the generated WIT bindings and the SDK's native types.
//!
//! Each WIT type has a `From<SdkType> for WitType` (plugin output) and a
//! `From<WitType> for SdkType` or `TryFrom<WitType> for SdkType` (host
//! input; fallible where the type holds a date). The only fallible step is
//! parsing a WIT `date` string, which the host is expected to send well
//! formed; [`ConvertError`] names the offending value if it does not.
//!
//! The conversions are plain Rust over the generated types, so they compile
//! and are tested on the host with the `guest` feature.
//!
//! The code itself is the macro `wit_convert!` (`src/wit_convert.rs`): the host
//! expands the same macro over the types `wasmtime::component::bindgen!`
//! generates (`diurna_host::wasm::convert::v02`, private to that crate). The
//! two binding generators emit distinct Rust types for the same WIT, so each
//! side needs its own expansion, but the code cannot drift apart. The parity
//! tests (`crates/diurna-host/tests/running_parity`) compare the two through a
//! real component.

use super::bindings::diurna::plugin::{host, types as wit_types};
use super::bindings::exports::diurna::plugin::{
    commands as wit_commands, extension as wit_ext, manifest as wit_manifest,
    migrate as wit_migrate, parser as wit_parser, planner as wit_planner, rules as wit_rules,
    stats as wit_stats, validator as wit_validator,
};
use crate::log::Level;
use crate::{
    ActualEdit, Attachment, Cell, CellKind, CellValue, Collection, CollectionDef, ColumnDef,
    CommandDef, CommandTarget, Context, CoreReading, Date, DurationPrecision, DurationSpec, Edit,
    Entry, EntryDelete, EntryPut, ExtensionDef, Field, FieldClear, FieldDef, FieldEdit, FieldKind,
    FieldRef, FieldValue, HistoryRange, HistoryRequest, Hook, Info, Invocation, Item, ItemType,
    Layer, Mode, NumberSpec, Owner, ParseInput, Phase, PluginData, Prepared, Problem, Proposal,
    Reading, Row, RowsSpec, Segment, Severity, Span, Stat, Stored, Subject, TextSpec, View,
    ViewKind, Warning,
};

/// The host sent a value that is not valid WIT-level data (today only: a date
/// string that is not `YYYY-MM-DD`).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid date {0:?} from the host")]
pub struct ConvertError(pub String);

// The conversions of every other type, shared with the host (see `wit_convert`).
crate::wit_convert!();

// ---- host ----

impl From<Level> for host::Level {
    fn from(l: Level) -> Self {
        match l {
            Level::Debug => Self::Debug,
            Level::Info => Self::Info,
            Level::Warn => Self::Warn,
            Level::Error => Self::Error,
        }
    }
}
