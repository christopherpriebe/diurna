//! The string unions and the SDK's tagged enums, as Rust serialises them.
//!
//! Every enum that reaches the UI as strings is listed with all its variants
//! through [`variants!`], whose `match` does not compile until a new variant
//! is listed. The names are produced the way the wire does it: serde, or the
//! `Display` the DTOs call (`TodoDto.priority`, `QuickReadingDto.recur`), or
//! the parser of an argument (`scope`, `phase`). The fixture's `enums` must
//! equal them.
//!
//! [`field_value_samples`] and [`field_kind_samples`] do the same for the two
//! SDK enums the UI's `FieldValue` and `FieldKind` mirror, with one sample per
//! variant that the fixture must show exactly.

use std::collections::BTreeMap;

use diurna_app::api::dto::{HealthState, SlashKind, StaleHookDto, UnloadedKind};
use diurna_app::api::{parse, ErrorCode};
use diurna_core::Rule;
use diurna_host::Level;
use diurna_sdk::{
    CellKind, CellValue, ColumnDef, CommandTarget, DurationPrecision, DurationSpec, FieldKind,
    FieldValue, Hook, Layer, Mode, NumberSpec, Phase, Row, RowsSpec, Segment, Severity, TextSpec,
};
use diurna_store::{EditScope, Priority, Unplaced};
use serde::Serialize;
use serde_json::Value;

/// All variants of a unit-variant enum. The `match` is exhaustive, so a
/// variant that is not listed is a compile error.
macro_rules! variants {
    ($ty:ty; $($variant:path),+ $(,)?) => {{
        #[allow(dead_code)]
        fn exhaustive(v: $ty) {
            match v {
                $($variant => ()),+
            }
        }
        vec![$($variant),+]
    }};
}

/// The serde name of each value, in order.
fn serde_names<T: Serialize>(values: &[T]) -> Vec<String> {
    values
        .iter()
        .map(|v| match serde_json::to_value(v) {
            Ok(Value::String(name)) => name,
            other => panic!("expected a unit variant, got {other:?}"),
        })
        .collect()
}

/// The names of each of the fixture's `enums`, as Rust produces them.
pub fn rust_enums() -> BTreeMap<String, Vec<String>> {
    let rules = variants!(Rule; Rule::Daily, Rule::Weekdays, Rule::Weekly);
    let priorities = variants!(Priority; Priority::Low, Priority::Normal, Priority::High);
    let phases = variants!(Phase; Phase::Plan, Phase::Actual, Phase::Both);
    let scopes = variants!(EditScope; EditScope::This, EditScope::Future, EditScope::All);
    // `Scope` and `Phase` are arguments, read by the parsers: the name of a
    // variant is the string that parses to it.
    let scope_names = ["this", "future", "all"];
    let parsed_scope: Vec<_> = scope_names.iter().map(|n| parse::scope(n).ok()).collect();
    let scope_of = |variant: EditScope| {
        let at = parsed_scope.iter().position(|p| *p == Some(variant));
        at.map(|at| scope_names[at].to_string())
            .unwrap_or_else(|| panic!("no name parses to {variant:?}"))
    };
    let phase_names = serde_names(&phases);
    let writable: Vec<String> = phase_names
        .iter()
        .filter(|name| parse::phase(name).is_ok())
        .cloned()
        .collect();
    [
        ("Rule", serde_names(&rules)),
        ("Scope", scopes.iter().copied().map(scope_of).collect()),
        ("Priority", serde_names(&priorities)),
        (
            "UnplacedReason",
            serde_names(&variants!(Unplaced;
                Unplaced::TooBig, Unplaced::NoSpaceBeforeDue, Unplaced::NoSpace)),
        ),
        ("Phase", writable),
        (
            "ProposalMode",
            serde_names(&variants!(Mode; Mode::Ghost, Mode::Standing)),
        ),
        (
            "Severity",
            serde_names(&variants!(Severity; Severity::Info, Severity::Warn, Severity::Conflict)),
        ),
        (
            "StaleHook",
            serde_names(&variants!(StaleHookDto;
                StaleHookDto::Plan, StaleHookDto::Check, StaleHookDto::Summarize)),
        ),
        (
            "HealthState",
            serde_names(&variants!(HealthState;
                HealthState::Healthy, HealthState::Degraded, HealthState::Paused)),
        ),
        (
            "Layer",
            serde_names(&variants!(Layer; Layer::Block, Layer::Background, Layer::Marker)),
        ),
        ("FieldPhase", phase_names),
        (
            "DurationPrecision",
            serde_names(&variants!(DurationPrecision;
                DurationPrecision::Seconds, DurationPrecision::Minutes)),
        ),
        (
            "CommandTargetKind",
            serde_names(&variants!(CommandTarget;
                CommandTarget::None, CommandTarget::Item, CommandTarget::Day)),
        ),
        ("PluginHook", serde_names(Hook::ALL)),
        (
            "LogLevel",
            serde_names(&variants!(Level;
                Level::Debug, Level::Info, Level::Warn, Level::Error)),
        ),
        (
            "UnloadedKind",
            serde_names(&variants!(UnloadedKind; UnloadedKind::Broken, UnloadedKind::Duplicate)),
        ),
        (
            "SlashKind",
            serde_names(&variants!(SlashKind; SlashKind::Type, SlashKind::Todo)),
        ),
        (
            "ErrorCode",
            serde_names(&variants!(ErrorCode;
                ErrorCode::NotFound, ErrorCode::NotAnOccurrence, ErrorCode::Invalid,
                ErrorCode::UndoFailed, ErrorCode::UndoSuperseded, ErrorCode::Internal)),
        ),
    ]
    .into_iter()
    .map(|(name, names)| (name.to_string(), names))
    .collect()
}

/// Where the DTOs and parsers spell a value another way than serde does, the
/// two spellings must agree: `Display` of `Rule` and `Priority` (what the
/// DTOs write), and what the parsers read back.
pub fn spellings_disagree() -> Vec<String> {
    let mut problems = Vec::new();
    for rule in variants!(Rule; Rule::Daily, Rule::Weekdays, Rule::Weekly) {
        let serde = serde_names(&[rule]).remove(0);
        if rule.to_string() != serde || parse::rule(&serde).ok() != Some(rule) {
            problems.push(format!(
                "{rule:?}: Display or parse differs from serde {serde}"
            ));
        }
    }
    for priority in variants!(Priority; Priority::Low, Priority::Normal, Priority::High) {
        let serde = serde_names(&[priority]).remove(0);
        if priority.to_string() != serde
            || parse::opt_priority(Some(&serde)).ok() != Some(Some(priority))
        {
            problems.push(format!(
                "{priority:?}: Display or parse differs from serde {serde}"
            ));
        }
    }
    for hook in Hook::ALL {
        let serde = serde_names(&[*hook]).remove(0);
        if hook.name() != serde {
            problems.push(format!("{hook:?}: name() differs from serde {serde}"));
        }
    }
    for phase in variants!(Phase; Phase::Plan, Phase::Actual, Phase::Both) {
        let serde = serde_names(&[phase]).remove(0);
        if let Ok(parsed) = parse::phase(&serde) {
            if parsed != phase {
                problems.push(format!("{phase:?}: parse reads {serde} as {parsed:?}"));
            }
        }
    }
    problems
}

/// The name of an externally tagged variant: the string of a unit variant, or
/// the key of the one-key object.
fn variant_name(json: &Value) -> String {
    match json {
        Value::String(name) => name.clone(),
        Value::Object(map) if map.len() == 1 => map.keys().cloned().collect(),
        other => panic!("not an externally tagged variant: {other}"),
    }
}

/// Serialises one sample per variant, keyed by the variant's serde name.
/// Fails if two samples are of the same variant.
fn by_variant<T: Serialize>(samples: Vec<T>) -> BTreeMap<String, Value> {
    let count = samples.len();
    let map: BTreeMap<String, Value> = samples
        .iter()
        .map(|s| {
            let json = serde_json::to_value(s).expect("a sample serialises");
            (variant_name(&json), json)
        })
        .collect();
    assert_eq!(map.len(), count, "two samples are of the same variant");
    map
}

/// One sample per `FieldValue` variant. The `match` makes a new variant a
/// compile error until it has a row.
pub fn field_value_samples() -> BTreeMap<String, Value> {
    macro_rules! rows {
        ($($pat:pat => $sample:expr),+ $(,)?) => {{
            #[allow(dead_code)]
            fn exhaustive(v: &FieldValue) {
                match v {
                    $($pat => ()),+
                }
            }
            by_variant(vec![$($sample),+])
        }};
    }
    rows! {
        FieldValue::Number(_) => FieldValue::Number(8.5),
        FieldValue::Text(_) => FieldValue::Text("Budget".into()),
        FieldValue::Duration(_) => FieldValue::Duration(340),
        FieldValue::Choice(_) => FieldValue::Choice("easy".into()),
        FieldValue::Choices(_) => FieldValue::Choices(vec!["a".into(), "b".into()]),
        FieldValue::Flag(_) => FieldValue::Flag(true),
        FieldValue::Day(_) => FieldValue::Day(diurna_sdk::Date::new(2026, 10, 20).expect("a date")),
        FieldValue::Time(_) => FieldValue::Time(1320),
        FieldValue::Segments(_) => FieldValue::Segments(vec![Segment::new("Pack bag", 10)]),
        FieldValue::Ref(_) => FieldValue::Ref("e1".into()),
        FieldValue::Rows(_) => FieldValue::Rows(vec![Row::new().cell("name", CellValue::Text("x".into()))]),
    }
}

/// One sample per `FieldKind` variant, like [`field_value_samples`].
pub fn field_kind_samples() -> BTreeMap<String, Value> {
    macro_rules! rows {
        ($($pat:pat => $sample:expr),+ $(,)?) => {{
            #[allow(dead_code)]
            fn exhaustive(v: &FieldKind) {
                match v {
                    $($pat => ()),+
                }
            }
            by_variant(vec![$($sample),+])
        }};
    }
    rows! {
        FieldKind::Number(_) => FieldKind::Number(NumberSpec::default().unit("km").range(0.5, 10.5).step(0.5)),
        FieldKind::Text(_) => FieldKind::Text(TextSpec::default().multiline()),
        FieldKind::Duration(_) => FieldKind::Duration(DurationSpec::default().unit("/km").range(120, 1200).minutes()),
        FieldKind::Choice(_) => FieldKind::choice(["a", "b"]),
        FieldKind::Choices(_) => FieldKind::choices(["a", "b"]),
        FieldKind::Flag => FieldKind::Flag,
        FieldKind::Day => FieldKind::Day,
        FieldKind::Time => FieldKind::Time,
        FieldKind::Segments => FieldKind::Segments,
        FieldKind::Ref(_) => FieldKind::Ref("lists/items".into()),
        FieldKind::Rows(_) => FieldKind::Rows(
            RowsSpec::new()
                .column(ColumnDef::new("name", CellKind::text()).label("Name").required())
                .max_rows(5)
                .unique(["name"]),
        ),
    }
}
