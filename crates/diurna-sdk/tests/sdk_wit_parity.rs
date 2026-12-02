//! Keeps the SDK's native types in step with `wit/diurna-plugin.wit`: every
//! WIT record, enum and variant must have an SDK counterpart whose JSON form
//! uses the WIT field and case names (kebab-case written as snake_case).

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use diurna_sdk::log;
use diurna_sdk::prelude::*;
use serde::Serialize;
use serde_json::Value;
use wit_parser::{Resolve, TypeDefKind};

fn snake(name: &str) -> String {
    name.replace('-', "_")
}

fn keys<T: Serialize>(sample: &T) -> BTreeSet<String> {
    match serde_json::to_value(sample).unwrap() {
        Value::Object(map) => map.keys().cloned().collect(),
        other => panic!("expected a record, got {other}"),
    }
}

/// The case name an enum or variant value serialises under.
fn case<T: Serialize>(value: &T) -> String {
    match serde_json::to_value(value).unwrap() {
        Value::String(s) => s,
        Value::Object(map) if map.len() == 1 => map.keys().next().cloned().unwrap(),
        other => panic!("not a case: {other}"),
    }
}

fn cases<T: Serialize>(all: &[T]) -> BTreeSet<String> {
    all.iter().map(case).collect()
}

fn sdk_shapes() -> BTreeMap<&'static str, BTreeSet<String>> {
    let date = Date::parse("2026-10-11").unwrap();
    let span = Span::new(0, 60);
    let item = Item::new("i", "p/t", "T", date, span);
    let field_def = FieldDef::new("k", Kind::text(), Phase::Both);
    let proposal = Proposal::new("k", "p/t", "T", date, span, "r");
    let core = CoreReading {
        date,
        planned: None,
        words: vec![],
    };
    let ctx = Context::new(date, 0, date, vec![], vec![]);

    let mut m = BTreeMap::new();
    m.insert("span", keys(&span));
    // A row serialises as an object keyed by column, not as `{cells: [..]}`
    // (see `Row`), so its WIT field is named here. That the JSON shape is
    // right is covered by `sdk_rows_serialise_as_objects_keyed_by_column`
    // (tests/sdk_kinds.rs).
    m.insert("row", BTreeSet::from(["cells".to_owned()]));
    m.insert(
        "cell",
        keys(&Cell {
            key: "k".into(),
            value: CellValue::Flag(true),
        }),
    );
    m.insert(
        "entry",
        keys(&Entry {
            key: "k".into(),
            fields: vec![],
        }),
    );
    m.insert(
        "collection",
        keys(&Collection {
            id: "p/c".into(),
            entries: vec![],
            complete: true,
        }),
    );
    m.insert("segment", keys(&Segment::new("l", 1)));
    m.insert("field", keys(&Field::new("k", FieldValue::Flag(true))));
    m.insert(
        "plugin-data",
        keys(&PluginData {
            plugin: "p".into(),
            plan: vec![],
            actual: vec![],
        }),
    );
    m.insert("item", keys(&item));
    m.insert("number-spec", keys(&NumberSpec::default()));
    m.insert("duration-spec", keys(&DurationSpec::default()));
    m.insert("text-spec", keys(&TextSpec::default()));
    m.insert("column-def", keys(&ColumnDef::new("k", CellKind::Flag)));
    m.insert("rows-spec", keys(&RowsSpec::new()));
    m.insert("history-range", keys(&HistoryRange::default()));
    m.insert("collection-def", keys(&CollectionDef::new("c", "C", "t")));
    m.insert("command-def", keys(&CommandDef::new("c", "C")));
    m.insert("view", keys(&View::week_of(date)));
    m.insert("field-ref", keys(&FieldRef::new("k")));
    m.insert("problem", keys(&Problem::new("m")));
    m.insert(
        "stored",
        keys(&Stored {
            owner: Owner::Setting,
            key: "k".into(),
            value: FieldValue::Flag(true),
        }),
    );
    m.insert("core-reading", keys(&core));
    m.insert(
        "parse-input",
        keys(&ParseInput {
            text: String::new(),
            today: date,
            now: 0,
            selected: date,
            core,
            settings: vec![],
        }),
    );
    m.insert(
        "reading",
        keys(&Reading {
            score: 1.0,
            type_id: "p/t".into(),
            title: "T".into(),
            date,
            planned: None,
            plan: vec![],
            summary: String::new(),
        }),
    );
    m.insert(
        "invocation",
        keys(&Invocation {
            command: "c".into(),
            item: None,
            day: None,
            ctx: ctx.clone(),
        }),
    );
    m.insert(
        "field-edit",
        keys(&FieldEdit {
            item_id: "i".into(),
            phase: Phase::Plan,
            field: Field::new("k", FieldValue::Flag(true)),
        }),
    );
    m.insert(
        "field-clear",
        keys(&FieldClear {
            item_id: "i".into(),
            phase: Phase::Plan,
            key: "k".into(),
        }),
    );
    m.insert(
        "entry-put",
        keys(&EntryPut {
            collection: "p/c".into(),
            key: None,
            fields: vec![],
        }),
    );
    m.insert(
        "entry-delete",
        keys(&EntryDelete {
            collection: "p/c".into(),
            key: "k".into(),
        }),
    );
    m.insert(
        "actual-edit",
        keys(&ActualEdit {
            item_id: "i".into(),
            actual: span,
        }),
    );
    m.insert("prepared", keys(&Prepared::new("s")));
    m.insert("field-def", keys(&field_def));
    m.insert("item-type", keys(&ItemType::new("t", "T", "#000")));
    m.insert("extension-def", keys(&ExtensionDef::new("e")));
    m.insert("history-request", keys(&HistoryRequest::default()));
    m.insert("info", keys(&Info::new("p", "P", "1")));
    m.insert("attachment", keys(&Attachment::new("l", span)));
    m.insert("context", keys(&ctx));
    m.insert("proposal", keys(&proposal));
    m.insert("warning", keys(&Warning::item("i", Severity::Info, "m")));
    m.insert("stat", keys(&Stat::new("l", "v")));

    m.insert(
        "layer",
        cases(&[Layer::Block, Layer::Background, Layer::Marker]),
    );
    m.insert("phase", cases(&[Phase::Plan, Phase::Actual, Phase::Both]));
    m.insert(
        "hook",
        cases(&[
            Hook::Timing,
            Hook::Plan,
            Hook::Check,
            Hook::Summarize,
            Hook::Parse,
            Hook::Command,
            Hook::Validate,
            Hook::Upgrade,
        ]),
    );
    m.insert(
        "duration-precision",
        cases(&[DurationPrecision::Seconds, DurationPrecision::Minutes]),
    );
    m.insert(
        "command-target",
        cases(&[CommandTarget::None, CommandTarget::Item, CommandTarget::Day]),
    );
    m.insert(
        "view-kind",
        cases(&[ViewKind::Day, ViewKind::Week, ViewKind::Month]),
    );
    m.insert(
        "subject",
        cases(&[
            Subject::Item(String::new()),
            Subject::Day(date),
            Subject::Plugin,
        ]),
    );
    m.insert(
        "owner",
        cases(&[
            Owner::ItemType(String::new()),
            Owner::Extension(String::new()),
            Owner::Setting,
            Owner::Collection(String::new()),
        ]),
    );
    m.insert(
        "edit",
        cases(&[
            Edit::SetField(FieldEdit {
                item_id: String::new(),
                phase: Phase::Plan,
                field: Field::new("k", FieldValue::Flag(true)),
            }),
            Edit::ClearField(FieldClear {
                item_id: String::new(),
                phase: Phase::Plan,
                key: String::new(),
            }),
            Edit::SetSetting(Field::new("k", FieldValue::Flag(true))),
            Edit::ClearSetting(String::new()),
            Edit::PutEntry(EntryPut {
                collection: String::new(),
                key: None,
                fields: vec![],
            }),
            Edit::DeleteEntry(EntryDelete {
                collection: String::new(),
                key: String::new(),
            }),
            Edit::CreateItem(proposal.clone()),
            Edit::LogActual(ActualEdit {
                item_id: String::new(),
                actual: span,
            }),
        ]),
    );
    m.insert("mode", cases(&[Mode::Ghost, Mode::Standing]));
    m.insert(
        "severity",
        cases(&[Severity::Info, Severity::Warn, Severity::Conflict]),
    );
    m.insert(
        "level",
        cases(&[
            log::Level::Debug,
            log::Level::Info,
            log::Level::Warn,
            log::Level::Error,
        ]),
    );
    m.insert(
        "field-value",
        cases(&[
            FieldValue::Number(0.0),
            FieldValue::Text(String::new()),
            FieldValue::Duration(0),
            FieldValue::Choice(String::new()),
            FieldValue::Flag(false),
            FieldValue::Day(date),
            FieldValue::Segments(vec![]),
            FieldValue::Choices(vec![]),
            FieldValue::Time(0),
            FieldValue::Ref(String::new()),
            FieldValue::Rows(vec![]),
        ]),
    );
    m.insert(
        "cell-value",
        cases(&[
            CellValue::Number(0.0),
            CellValue::Text(String::new()),
            CellValue::Duration(0),
            CellValue::Choice(String::new()),
            CellValue::Choices(vec![]),
            CellValue::Flag(false),
            CellValue::Day(date),
            CellValue::Time(0),
            CellValue::Segments(vec![]),
            CellValue::Ref(String::new()),
        ]),
    );
    m.insert(
        "field-kind",
        cases(&[
            FieldKind::from(Kind::number()),
            FieldKind::from(Kind::text()),
            FieldKind::from(Kind::duration()),
            FieldKind::Choice(vec![]),
            FieldKind::Choices(vec![]),
            FieldKind::Flag,
            FieldKind::Day,
            FieldKind::Time,
            FieldKind::Segments,
            FieldKind::Ref(String::new()),
            FieldKind::from(Kind::rows()),
        ]),
    );
    m.insert(
        "cell-kind",
        cases(&[
            CellKind::from(Kind::number()),
            CellKind::text(),
            CellKind::from(Kind::duration()),
            CellKind::choice(Vec::<String>::new()),
            CellKind::choices(Vec::<String>::new()),
            CellKind::Flag,
            CellKind::Day,
            CellKind::Time,
            CellKind::Segments,
            CellKind::reference(""),
        ]),
    );
    m
}

#[test]
fn sdk_types_match_the_wit_contract() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../wit/diurna-plugin.wit");
    let mut resolve = Resolve::default();
    resolve.push_path(path).unwrap();

    let sdk = sdk_shapes();
    let mut seen = BTreeSet::new();
    for (_, def) in resolve.types.iter() {
        let Some(name) = def.name.as_deref() else {
            continue;
        };
        let wit: BTreeSet<String> = match &def.kind {
            TypeDefKind::Record(r) => r.fields.iter().map(|f| snake(&f.name)).collect(),
            TypeDefKind::Enum(e) => e.cases.iter().map(|c| snake(&c.name)).collect(),
            TypeDefKind::Variant(v) => v.cases.iter().map(|c| snake(&c.name)).collect(),
            // Aliases such as `date` and `minutes` map onto core types.
            _ => continue,
        };
        let native = sdk
            .get(name)
            .unwrap_or_else(|| panic!("WIT type `{name}` has no SDK counterpart"));
        assert_eq!(native, &wit, "WIT type `{name}` differs from the SDK type");
        seen.insert(name);
    }
    // And the other way round: the table above has no stale entries.
    let known: BTreeSet<&str> = sdk.keys().copied().collect();
    assert_eq!(seen, known);
}
