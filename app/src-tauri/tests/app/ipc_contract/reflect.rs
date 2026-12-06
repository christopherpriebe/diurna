//! The fixture's field types against the Rust types, not against values.
//!
//! A value check cannot tell `u32` from `Option<u32>` when the seed always
//! produces a value, so this module asks serde instead: `serde-reflection`
//! traces every result DTO (they all derive `Deserialize`) and reports each
//! field as `Option<..>`, a sequence, a number, a string, a bool or a named
//! container. [`problems`] holds that against the fixture's type expression of
//! the field:
//!
//! - the field names are exactly the fixture's (plus the tag, which a variant's
//!   enum adds and the struct does not have);
//! - `?` if and only if the Rust field is an `Option`, and `[]` if and only if
//!   it is a `Vec`;
//! - the base type agrees: `number` is an integer or float, `string` and `date`
//!   are strings (`Date` deserialises from a string), `boolean` is a bool, a
//!   string union is a string or the Rust enum of that name, and a type name is
//!   the container the root table below gives for it.
//!
//! Which Rust type stands for a fixture name is a table ([`roots`]); a fixture
//! type or enum named by a field but missing from it fails.
//!
//! # Not traced
//!
//! `serde-reflection` does not support `#[serde(tag = "...")]`, so the types
//! in [`UNTRACED`] are exempt as a whole, each with its reason: all of their
//! fields, not only the tagged one, are checked by the seed alone; a field
//! that names an untraced type is skipped. (`#[serde(flatten)]` is not
//! supported either; `WarningDto` and `ItemOccupancyDto` deserialise through
//! flat wire structs for that reason.)

use std::collections::{BTreeMap, BTreeSet};

use diurna_app::api::dto::{
    AcceptedDto, AddedTaskDto, AppliedDto, AssignmentDto, AttachmentDto, BlockLoadDto,
    CommandPreviewDto, CommandRunDto, CopiedDto, CoveringLinkDto, DataChangedDto, DataInfoDto,
    DayWarningDto, DismissedDto, ExtensionInfoDto, FieldRefDto, FillPlanDto, HealthDto,
    HealthState, InstalledPluginDto, ItemDeletedDto, ItemDto, ItemOccupancyDto, ItemTypeInfoDto,
    LogLineDto, NotPlacedDto, OccupancyDto, OccurrenceDto, OccurrenceEditedDto, OccurrenceRefDto,
    PluginDto, PluginStatsDto, PluginWarningDto, PluginsUpdateDto, ProposalDiffDto, ProposalDto,
    ProposalRefDto, ProvidesDto, QuickReadingDto, RunningDto, SlashCommandDto, SlashKind,
    SnippetDto, StaleHookDto, StalePluginDto, StaleTimingDto, StoppedTimerDto, TaskFieldsDto,
    TextRangeDto, TodoDto, TodoGroupsDto, TodoHitDto, TodoLinkDto, TodoNodeDto, TodoSettingsDto,
    TypeChangedDto, UndoneDto, UnloadedKind, UnloadedListDto, UnloadedPluginDto, WarningDto,
};
use diurna_app::api::ProblemDto;
use diurna_core::{Rule, Span};
use diurna_host::Level;
use diurna_sdk::{
    CellKind, CellValue, CollectionDef, CommandDef, CommandTarget, DurationPrecision, Entry, Field,
    FieldDef, FieldKind, FieldValue, Hook, Layer, Mode, Phase, PluginData, Severity, Stat,
};
use diurna_store::{Priority, Unplaced};
use serde_reflection::{ContainerFormat, Format, Registry, Tracer, TracerConfig};

use super::fixture::Contract;
use super::result_check::TypeExpr;

/// Types of the fixture that are not traced, with the reason.
pub const UNTRACED: &[(&str, &str)] = &[
    (
        "ItemSearchHit",
        "ItemHitDto has the internally tagged ItemHitKindDto in `kind`, which \
         serde-reflection cannot trace, so none of its fields is checked here: \
         `start_min` and `dur_min` (numbers), `title_match` and `note` \
         (nullable) and `has_actual` (a boolean) are held by the seed alone",
    ),
    (
        "SearchPage",
        "SearchPageDto holds `Vec<SearchHitDto>`, an internally tagged enum, \
         which serde-reflection cannot trace; `hits` and `total` (a number) \
         are held by the seed alone",
    ),
    ("OneOffKind", "an internally tagged enum"),
    ("SeriesKind", "an internally tagged enum"),
    ("DayNoteKind", "an internally tagged enum"),
];

/// A shared tracer's results: the containers by name, and the name of the
/// container of each fixture type or enum.
struct Traced {
    registry: Registry,
    roots: BTreeMap<&'static str, String>,
}

/// Traces one Rust type per fixture name. The fixture names a result type
/// (`types`, `unseen`), a string union or one of the SDK's two tagged enums.
fn roots() -> Traced {
    let mut tracer = Tracer::new(
        TracerConfig::default()
            // `Date` parses its string; any default fails.
            .default_string_value("2026-10-11".into())
            .default_borrowed_str_value("2026-10-11"),
    );
    let mut roots = BTreeMap::new();
    macro_rules! trace {
        ($($name:literal => $ty:ty),+ $(,)?) => {$(
            let (format, _) = tracer
                .trace_simple_type::<$ty>()
                .unwrap_or_else(|e| panic!("{}: {}", $name, e.explanation()));
            match format {
                Format::TypeName(container) => {
                    roots.insert($name, container);
                }
                other => panic!("{}: expected a container, got {other:?}", $name),
            }
        )+};
    }
    trace! {
        // Result types.
        "Span" => Span,
        "DataInfo" => DataInfoDto,
        "OccurrenceRef" => OccurrenceRefDto,
        "Occurrence" => OccurrenceDto,
        "Running" => RunningDto,
        "Item" => ItemDto,
        "StoppedTimer" => StoppedTimerDto,
        "TypeChanged" => TypeChangedDto,
        "OccurrenceEdited" => OccurrenceEditedDto,
        "ItemDeleted" => ItemDeletedDto,
        "Copied" => CopiedDto,
        "TodoLink" => TodoLinkDto,
        "Todo" => TodoDto,
        "CoveringLink" => CoveringLinkDto,
        "TodoNode" => TodoNodeDto,
        "TodoGroups" => TodoGroupsDto,
        "TodoSettings" => TodoSettingsDto,
        "Assignment" => AssignmentDto,
        "NotPlaced" => NotPlacedDto,
        "BlockLoad" => BlockLoadDto,
        "FillPlan" => FillPlanDto,
        "Applied" => AppliedDto,
        "TextRange" => TextRangeDto,
        "Snippet" => SnippetDto,
        "TodoSearchHit" => TodoHitDto,
        "Undone" => UndoneDto,
        "DataChanged" => DataChangedDto,
        "TaskFields" => TaskFieldsDto,
        "QuickReading" => QuickReadingDto,
        "SlashCommand" => SlashCommandDto,
        "AddedTask" => AddedTaskDto,
        "Field" => Field,
        "Entry" => Entry,
        "PluginData" => PluginData,
        "Proposal" => ProposalDto,
        "ProposalRef" => ProposalRefDto,
        "ProposalDiff" => ProposalDiffDto,
        "Accepted" => AcceptedDto,
        "Dismissed" => DismissedDto,
        "Warning" => WarningDto,
        "FieldRef" => FieldRefDto,
        "DayWarning" => DayWarningDto,
        "PluginWarning" => PluginWarningDto,
        "Stat" => Stat,
        "PluginStats" => PluginStatsDto,
        "Attachment" => AttachmentDto,
        "ItemOccupancy" => ItemOccupancyDto,
        "Occupancy" => OccupancyDto,
        "Health" => HealthDto,
        "FieldDef" => FieldDef,
        "ItemTypeInfo" => ItemTypeInfoDto,
        "ExtensionInfo" => ExtensionInfoDto,
        "CollectionDef" => CollectionDef,
        "CommandDef" => CommandDef,
        "CommandPreview" => CommandPreviewDto,
        "CommandRun" => CommandRunDto,
        "Provides" => ProvidesDto,
        "LogLine" => LogLineDto,
        "UnloadedPlugin" => UnloadedPluginDto,
        "UnloadedList" => UnloadedListDto,
        "Plugin" => PluginDto,
        "InstalledPlugin" => InstalledPluginDto,
        "PluginsUpdate" => PluginsUpdateDto,
        // Result types no command returns here.
        "StalePlugin" => StalePluginDto,
        "StaleTiming" => StaleTimingDto,
        "Problem" => ProblemDto,
        // Enums inside the SDK types, traced so that every variant is known.
        "CellKind" => CellKind,
        "CellValue" => CellValue,
        "DurationPrecision" => DurationPrecision,
        // String unions and the SDK's tagged enums.
        "Rule" => Rule,
        "Priority" => Priority,
        "UnplacedReason" => Unplaced,
        "ProposalMode" => Mode,
        "Severity" => Severity,
        "StaleHook" => StaleHookDto,
        "HealthState" => HealthState,
        "Layer" => Layer,
        "FieldPhase" => Phase,
        "CommandTargetKind" => CommandTarget,
        "PluginHook" => Hook,
        "LogLevel" => Level,
        "UnloadedKind" => UnloadedKind,
        "SlashKind" => SlashKind,
        "FieldValue" => FieldValue,
        "FieldKind" => FieldKind,
    }
    let registry = tracer.registry().expect("every traced type is complete");
    Traced { registry, roots }
}

/// Whether `format` is a number.
fn is_number(format: &Format) -> bool {
    matches!(
        format,
        Format::I8
            | Format::I16
            | Format::I32
            | Format::I64
            | Format::I128
            | Format::U8
            | Format::U16
            | Format::U32
            | Format::U64
            | Format::U128
            | Format::F32
            | Format::F64
    )
}

/// Whether the base `format` (neither `Option` nor a sequence) is what the
/// fixture's type name `name` stands for.
fn base_matches(contract: &Contract, traced: &Traced, name: &str, format: &Format) -> bool {
    match name {
        "number" => is_number(format),
        "string" | "date" => matches!(format, Format::Str),
        "boolean" => matches!(format, Format::Bool),
        _ => {
            // A string union may travel as a plain string (`QuickReading.recur`).
            let as_string = contract.enums.contains_key(name) && matches!(format, Format::Str);
            let container = match format {
                Format::TypeName(container) => traced.roots.get(name) == Some(container),
                _ => false,
            };
            as_string || container
        }
    }
}

/// Compares the type expression `spec` of `at` with the Rust `format`.
fn compare(
    contract: &Contract,
    traced: &Traced,
    at: &str,
    spec: &str,
    format: &Format,
    problems: &mut Vec<String>,
) {
    let expr = TypeExpr::parse(spec);
    let (nullable, format) = match format {
        Format::Option(inner) => (true, &**inner),
        other => (false, other),
    };
    let (array, format) = match format {
        Format::Seq(inner) => (true, &**inner),
        other => (false, other),
    };
    if expr.nullable != nullable {
        problems.push(format!(
            "{at}: the fixture says `{spec}` but the Rust field is {}an Option",
            if nullable { "" } else { "not " }
        ));
    }
    if expr.array != array {
        problems.push(format!(
            "{at}: the fixture says `{spec}` but the Rust field is {}a Vec",
            if array { "" } else { "not " }
        ));
    }
    let untraced = |name: &&str| UNTRACED.iter().any(|(untraced, _)| untraced == name);
    if !expr.names.iter().any(untraced)
        && !expr
            .names
            .iter()
            .any(|name| base_matches(contract, traced, name, format))
    {
        problems.push(format!(
            "{at}: the fixture says `{spec}` but the Rust field is {format:?}"
        ));
    }
}

/// The fields of the traced struct `name`, by serialised name.
fn struct_fields<'a>(registry: &'a Registry, root: &str) -> Option<BTreeMap<&'a str, &'a Format>> {
    match registry.get(root)? {
        ContainerFormat::Struct(fields) => {
            Some(fields.iter().map(|f| (f.name.as_str(), &f.value)).collect())
        }
        _ => None,
    }
}

/// Everything the fixture's `types` and `unseen` say that the Rust types
/// disagree with: the set of types, the field names and the type of every
/// field.
pub fn problems(contract: &Contract) -> Vec<String> {
    let traced = roots();
    let mut problems = Vec::new();
    let untraced: BTreeSet<&str> = UNTRACED.iter().map(|(name, _)| *name).collect();
    let declared: BTreeSet<&str> = contract
        .all_types()
        .map(|(name, _)| name.as_str())
        .collect();
    for name in &untraced {
        if !declared.contains(name) {
            problems.push(format!("{name} is untraced but not a fixture type"));
        }
        if traced.roots.contains_key(name) {
            problems.push(format!("{name} is untraced but has a root"));
        }
    }
    for (name, spec) in contract.all_types() {
        if untraced.contains(name.as_str()) {
            continue;
        }
        let Some(root) = traced.roots.get(name.as_str()) else {
            problems.push(format!("{name}: no Rust type in the root table"));
            continue;
        };
        let Some(rust) = struct_fields(&traced.registry, root) else {
            problems.push(format!("{name}: {root} is not a struct"));
            continue;
        };
        let fixture = &spec.fields;
        let (fixture_names, rust_names): (BTreeSet<_>, BTreeSet<_>) = (
            fixture.keys().map(String::as_str).collect(),
            rust.keys().copied().collect(),
        );
        if fixture_names != rust_names {
            problems.push(format!(
                "{name}: the fixture has fields {fixture_names:?}, {root} has {rust_names:?}"
            ));
        }
        for (field, expr) in fixture {
            if let Some(format) = rust.get(field.as_str()) {
                let at = format!("{name}.{field}");
                compare(contract, &traced, &at, expr, format, &mut problems);
            }
        }
    }
    // Every name a field mentions has a Rust type.
    let primitives = ["string", "number", "boolean", "date"];
    for (name, spec) in contract.all_types() {
        for (field, expr) in &spec.fields {
            for used in TypeExpr::parse(expr).names {
                if !primitives.contains(&used)
                    && !traced.roots.contains_key(used)
                    && !untraced.contains(used)
                {
                    problems.push(format!("{name}.{field}: {used} has no Rust type"));
                }
            }
        }
    }
    problems
}
