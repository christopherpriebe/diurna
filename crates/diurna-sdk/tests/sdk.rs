//! Behaviour of the SDK types, builders, validation and the `Plugin` trait.

use diurna_sdk::log;
use diurna_sdk::prelude::*;
use serde::de::DeserializeOwned;
use serde::Serialize;

/// The running plugin's manifest, as written in the architecture doc.
struct Running;

impl Plugin for Running {
    const HOOKS: &'static [Hook] = &[];

    fn describe() -> Info {
        Info::new("running", "Running", env!("CARGO_PKG_VERSION"))
            .item_type(
                ItemType::new("run", "Run", "#e8590c")
                    .field(
                        "type",
                        Kind::choice(["easy", "tempo", "intervals", "long"]),
                        Phase::Plan,
                    )
                    .field("distance", Kind::number().unit("km"), Phase::Both)
                    .field("pace", Kind::duration().unit("/km"), Phase::Both)
                    .field("effort", Kind::number().range(1.0, 10.0), Phase::Actual),
            )
            .history(["running/run", "core-sleep/night"], 28, 14)
    }
}

/// A plugin that only has a manifest.
struct Bare;

impl Plugin for Bare {
    const HOOKS: &'static [Hook] = &[];

    fn describe() -> Info {
        Info::new("bare", "Bare", "0.0.1")
    }
}

fn date(s: &str) -> Date {
    Date::parse(s).unwrap()
}

fn sample_item() -> Item {
    Item::new(
        "i1",
        "running/run",
        "Easy run",
        date("2026-10-12"),
        Span::new(420, 480),
    )
}

fn sample_context() -> Context {
    Context::new(
        date("2026-10-11"),
        600,
        date("2026-10-25"),
        vec![sample_item()],
        vec![Field::new("weekly_increase", FieldValue::Number(10.0))],
    )
}

fn round_trip<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(value: &T) {
    let json = serde_json::to_string(value).unwrap();
    let back: T = serde_json::from_str(&json).unwrap();
    assert_eq!(&back, value, "{json}");
}

/// A valid manifest for plugin `p` with one item type, `p/t`.
fn valid_info() -> Info {
    Info::new("p", "P", "1.0.0")
        .item_type(ItemType::new("t", "T", "#123456"))
        .hooks([Hook::Timing])
}

/// A manifest for plugin `p` with nothing in it, for building invalid ones.
fn bare_info() -> Info {
    Info::new("p", "N", "1").hooks([Hook::Timing])
}

/// The error `validate` returns for a repeated field key.
fn duplicate_field(owner: &str, key: &str) -> Result<(), ManifestError> {
    Err(ManifestError::DuplicateField {
        owner: owner.into(),
        key: key.into(),
    })
}

/// The error `validate` returns for an empty required string.
fn empty(what: &'static str) -> Result<(), ManifestError> {
    Err(ManifestError::Empty { what })
}

// --- the running example ---

#[test]
fn sdk_running_example_describes_and_validates() {
    let info = Running::manifest();
    assert_eq!(info.validate(), Ok(()));
    assert_eq!(info.id, "running");
    assert_eq!(info.version, env!("CARGO_PKG_VERSION"));

    let run = &info.item_types[0];
    assert_eq!(run.id, "running/run");
    assert_eq!(run.label, "Run");
    assert_eq!(run.color, "#e8590c");
    assert_eq!(run.layer, Layer::Block);
    let keys: Vec<_> = run.fields.iter().map(|f| f.key.as_str()).collect();
    assert_eq!(keys, ["type", "distance", "pace", "effort"]);
    let labels: Vec<_> = run.fields.iter().map(|f| f.label.as_str()).collect();
    assert_eq!(labels, ["Type", "Distance", "Pace", "Effort"]);
    let phases: Vec<_> = run.fields.iter().map(|f| f.phase).collect();
    assert_eq!(
        phases,
        [Phase::Plan, Phase::Both, Phase::Both, Phase::Actual]
    );

    assert_eq!(
        run.fields[0].kind,
        FieldKind::Choice(vec![
            "easy".into(),
            "tempo".into(),
            "intervals".into(),
            "long".into()
        ])
    );
    assert_eq!(
        run.fields[1].kind,
        FieldKind::Number(NumberSpec {
            unit: Some("km".into()),
            min: None,
            max: None,
            step: None
        })
    );
    assert_eq!(
        run.fields[2].kind,
        FieldKind::Duration(DurationSpec::default().unit("/km"))
    );
    assert_eq!(
        run.fields[3].kind,
        FieldKind::Number(NumberSpec {
            unit: None,
            min: Some(1.0),
            max: Some(10.0),
            step: None
        })
    );

    assert_eq!(
        info.history,
        HistoryRequest {
            ranges: vec![HistoryRange {
                type_ids: vec!["running/run".into(), "core-sleep/night".into()],
                days_back: 28,
                days_ahead: 14
            }]
        }
    );
    assert!(info.extensions.is_empty() && info.settings.is_empty() && info.permissions.is_empty());
}

// --- plugin trait defaults ---

#[test]
fn sdk_every_hook_but_describe_defaults_to_nothing() {
    let ctx = sample_context();
    assert!(Bare::timing("bare/anything", &sample_item(), &[]).is_empty());
    assert_eq!(Bare::plan(&ctx), Ok(Vec::new()));
    assert!(Bare::check(&ctx).is_empty());
    assert!(Bare::summarize(&ctx, &View::week_of(ctx.today)).is_empty());
    // Same for a plugin with a manifest and nothing else.
    assert_eq!(Running::plan(&ctx), Ok(Vec::new()));
}

#[test]
fn sdk_hooks_can_be_overridden_one_by_one() {
    struct Custom;
    impl Plugin for Custom {
        const HOOKS: &'static [Hook] = Hook::CLASSIC;

        fn describe() -> Info {
            Info::new("custom", "Custom", "1.0.0")
        }
        fn timing(extension_id: &str, item: &Item, _: &[Field]) -> Vec<Attachment> {
            vec![Attachment::new(
                format!("{extension_id} for {}", item.title),
                Span::new(item.planned.start - 15, item.planned.start),
            )]
        }
        fn plan(ctx: &Context) -> Result<Vec<Proposal>, String> {
            if ctx.items.is_empty() {
                return Err("nothing to go on".into());
            }
            Ok(vec![Proposal::new(
                "k",
                "custom/t",
                "T",
                ctx.today,
                Span::new(0, 30),
                "because",
            )])
        }
        fn check(ctx: &Context) -> Vec<Warning> {
            ctx.items
                .iter()
                .map(|i| Warning::item(&i.id, Severity::Warn, "hmm"))
                .collect()
        }
        fn summarize(ctx: &Context, _: &View) -> Vec<Stat> {
            vec![Stat::new("Items", ctx.items.len().to_string())]
        }
    }

    let ctx = sample_context();
    let attachments = Custom::timing("custom/ext", &sample_item(), &[]);
    assert_eq!(attachments[0].span, Span::new(405, 420));
    assert_eq!(attachments[0].label, "custom/ext for Easy run");
    assert_eq!(Custom::plan(&ctx).unwrap()[0].key, "k");
    let empty = Context {
        items: vec![],
        ..ctx.clone()
    };
    assert_eq!(Custom::plan(&empty), Err("nothing to go on".to_owned()));
    assert_eq!(Custom::check(&ctx)[0].item_id(), Some("i1"));
    assert_eq!(
        Custom::summarize(&ctx, &View::week_of(ctx.today)),
        [Stat::new("Items", "1")]
    );
}

// --- builders ---

#[test]
fn sdk_item_type_defaults_and_overrides() {
    let t = ItemType::new("night", "Night", "#364fc7");
    assert_eq!(t.layer, Layer::Block);
    assert_eq!(t.default_minutes, 60);
    assert!(t.fields.is_empty());

    let t = t.layer(Layer::Background).default_minutes(480);
    assert_eq!((t.layer, t.default_minutes), (Layer::Background, 480));
}

#[test]
fn sdk_info_prefixes_local_ids_only() {
    let info = Info::new("core-overhead", "Overhead", "1.0.0")
        .item_type(ItemType::new("thing", "Thing", "#abc"))
        .item_type(ItemType::new("core-overhead/other", "Other", "#abc"))
        .extension(ExtensionDef::new("steps").applies_to(["*"]))
        .hooks([Hook::Timing]);
    assert_eq!(info.item_types[0].id, "core-overhead/thing");
    assert_eq!(info.item_types[1].id, "core-overhead/other");
    assert_eq!(info.extensions[0].id, "core-overhead/steps");
    assert_eq!(info.validate(), Ok(()));
}

#[test]
fn sdk_field_labels_come_from_keys_unless_set() {
    let t = ItemType::new("t", "T", "#000")
        .field("long_run_day", Kind::day(), Phase::Plan)
        .field_def(FieldDef::new("rpe", Kind::number(), Phase::Actual).label("Effort (RPE)"));
    assert_eq!(t.fields[0].label, "Long run day");
    assert_eq!(t.fields[1].label, "Effort (RPE)");
}

#[test]
fn sdk_kinds() {
    assert_eq!(
        FieldKind::from(Kind::text()),
        FieldKind::Text(TextSpec::default())
    );
    assert_eq!(
        FieldKind::from(Kind::duration()),
        FieldKind::Duration(DurationSpec::default())
    );
    assert_eq!(Kind::flag(), FieldKind::Flag);
    assert_eq!(Kind::day(), FieldKind::Day);
    assert_eq!(Kind::segments(), FieldKind::Segments);
    assert_eq!(
        Kind::choice(vec![String::from("a"), String::from("b")]),
        FieldKind::Choice(vec!["a".into(), "b".into()])
    );
    assert_eq!(
        FieldKind::from(Kind::number().unit("%").min(0.0).max(50.0)),
        FieldKind::Number(NumberSpec {
            unit: Some("%".into()),
            min: Some(0.0),
            max: Some(50.0),
            step: None
        })
    );
    assert_eq!(
        FieldKind::from(Kind::number()),
        FieldKind::Number(NumberSpec::default())
    );
}

#[test]
fn sdk_info_collects_extensions_settings_and_permissions() {
    let info = Info::new("overhead", "Overhead", "1.0.0")
        .extension(
            ExtensionDef::new("steps")
                .applies_to(["*"])
                .applies_to(["running/run"])
                .field("before", Kind::segments(), Phase::Plan),
        )
        .setting(FieldDef::setting("presets", Kind::text().multiline()))
        .setting(FieldDef::setting("increase", Kind::number().unit("%")).label("Weekly increase"))
        .permission("net:www.strava.com")
        .hooks([Hook::Timing])
        .history(Vec::<String>::new(), 0, 7);
    let ext = &info.extensions[0];
    assert_eq!(ext.applies_to, ["*", "running/run"]);
    assert_eq!(ext.fields[0].label, "Before");
    assert_eq!(info.settings[0].phase, Phase::Both);
    assert_eq!(info.settings[0].label, "Presets");
    assert_eq!(info.settings[1].label, "Weekly increase");
    assert_eq!(info.permissions, ["net:www.strava.com"]);
    assert_eq!(info.history.ranges[0].days_ahead, 7);
    assert_eq!(info.validate(), Ok(()));
}

#[test]
fn sdk_proposal_builder() {
    let p = Proposal::new(
        "run:2026-W43:long",
        "running/run",
        "Long run",
        date("2026-10-25"),
        Span::new(480, 600),
        "Last week 31 km of 32 planned, +10%",
    );
    assert_eq!(p.mode, Mode::Ghost);
    assert!(p.plan.is_empty());
    let p = p
        .field("distance", FieldValue::Number(12.0))
        .field("type", FieldValue::Choice("long".into()))
        .mode(Mode::Standing);
    assert_eq!(p.mode, Mode::Standing);
    assert_eq!(
        p.plan[1],
        Field::new("type", FieldValue::Choice("long".into()))
    );
}

#[test]
fn sdk_item_new_occupies_its_planned_span() {
    let item = sample_item();
    assert_eq!(item.occupied, item.planned);
    assert_eq!(item.actual, None);
    assert!(item.data.is_empty());
    assert_eq!(item.source, None);
}

// --- serde ---

#[test]
fn sdk_json_shapes_are_stable() {
    use serde_json::json;
    let v = |x: &FieldValue| serde_json::to_value(x).unwrap();
    assert_eq!(v(&FieldValue::Number(31.5)), json!({"number": 31.5}));
    assert_eq!(v(&FieldValue::Text("x".into())), json!({"text": "x"}));
    assert_eq!(v(&FieldValue::Duration(300)), json!({"duration": 300}));
    assert_eq!(
        v(&FieldValue::Choice("long".into())),
        json!({"choice": "long"})
    );
    assert_eq!(v(&FieldValue::Flag(true)), json!({"flag": true}));
    assert_eq!(
        v(&FieldValue::Day(date("2026-10-11"))),
        json!({"day": "2026-10-11"})
    );
    assert_eq!(
        v(&FieldValue::Segments(vec![Segment::new("shower", 10)])),
        json!({"segments": [{"label": "shower", "minutes": 10}]})
    );

    assert_eq!(
        serde_json::to_value(FieldKind::from(Kind::text())).unwrap(),
        json!({"text": {"multiline": false}})
    );
    assert_eq!(
        serde_json::to_value(FieldKind::Flag).unwrap(),
        json!("flag")
    );
    assert_eq!(
        serde_json::to_value(FieldKind::from(Kind::number().unit("km"))).unwrap(),
        json!({"number": {"unit": "km", "min": null, "max": null, "step": null}})
    );
    assert_eq!(
        serde_json::to_value(FieldKind::from(Kind::duration().minutes())).unwrap(),
        json!({"duration": {"unit": null, "min": null, "max": null, "precision": "minutes"}})
    );
    assert_eq!(
        serde_json::to_value(Layer::Background).unwrap(),
        json!("background")
    );
    assert_eq!(
        serde_json::to_value(Severity::Conflict).unwrap(),
        json!("conflict")
    );

    let item = serde_json::to_value(sample_item()).unwrap();
    assert_eq!(
        item,
        json!({
            "id": "i1",
            "type_id": "running/run",
            "title": "Easy run",
            "date": "2026-10-12",
            "planned": {"start": 420, "end": 480},
            "actual": null,
            "occupied": {"start": 420, "end": 480},
            "data": [],
            "source": null
        })
    );
}

#[test]
fn sdk_values_round_trip_through_json() {
    for value in [
        FieldValue::Number(-1.5),
        FieldValue::Text("hello".into()),
        FieldValue::Duration(3600),
        FieldValue::Choice("tempo".into()),
        FieldValue::Flag(false),
        FieldValue::Day(date("2024-02-29")),
        FieldValue::Segments(vec![Segment::new("a", 1), Segment::new("b", 2)]),
        FieldValue::Choices(vec!["a".into(), "b".into()]),
        FieldValue::Time(1440),
        FieldValue::Ref("k".into()),
        FieldValue::Rows(vec![Row::new()
            .cell("level", CellValue::Text("x".into()))
            .cell("start", CellValue::Number(0.0))]),
    ] {
        round_trip(&value);
    }

    let mut item = sample_item();
    item.actual = Some(Span::new(425, 490));
    item.occupied = Span::new(405, 480);
    item.source = Some("run:2026-W42:easy".into());
    item.data = vec![PluginData {
        plugin: "running".into(),
        plan: vec![Field::new("distance", FieldValue::Number(8.0))],
        actual: vec![Field::new("effort", FieldValue::Number(6.0))],
    }];
    round_trip(&item);

    round_trip(&sample_context());
    round_trip(&Running::manifest());
    round_trip(
        &Info::new("overhead", "Overhead", "1.0.0")
            .extension(ExtensionDef::new("steps").applies_to(["*"]).field(
                "before",
                Kind::segments(),
                Phase::Plan,
            ))
            .setting(FieldDef::setting("on", Kind::flag()))
            .permission("net:example.org"),
    );
    round_trip(
        &Proposal::new(
            "k",
            "p/t",
            "T",
            date("2026-10-11"),
            Span::new(-30, 1500),
            "why",
        )
        .field("f", FieldValue::Flag(true))
        .mode(Mode::Standing),
    );
    round_trip(&Warning::item("i1", Severity::Info, "m"));
    round_trip(&Stat::new("l", "v"));
    round_trip(&Attachment::new("commute", Span::new(400, 420)));
    round_trip(&log::Level::Warn);
}

#[test]
fn sdk_manifest_json_tolerates_missing_optionals() {
    let spec: NumberSpec = serde_json::from_str(r#"{"unit":"km"}"#).unwrap();
    assert_eq!(spec, NumberSpec::default().unit("km"));
}

// --- validation ---

#[test]
fn sdk_validate_accepts_a_minimal_manifest() {
    assert_eq!(valid_info().validate(), Ok(()));
    assert_eq!(Bare::manifest().validate(), Ok(()));
}

#[test]
fn sdk_validate_rejects_empty_and_malformed_ids() {
    assert_eq!(Info::new("", "N", "1").validate(), empty("plugin id"));
    assert_eq!(Info::new("p", "", "1").validate(), empty("plugin name"));
    assert_eq!(Info::new("p", "N", " ").validate(), empty("plugin version"));
    assert_eq!(
        Info::new("a/b", "N", "1").validate(),
        Err(ManifestError::InvalidId {
            what: "plugin id",
            id: "a/b".into()
        })
    );
    assert_eq!(
        bare_info()
            .item_type(ItemType::new("", "T", "#000"))
            .validate(),
        empty("item type id")
    );
    assert_eq!(
        bare_info()
            .item_type(ItemType::new("has space", "T", "#000"))
            .validate(),
        Err(ManifestError::InvalidId {
            what: "item type id",
            id: "p/has space".into()
        })
    );
    assert_eq!(
        bare_info()
            .item_type(ItemType::new("t", "", "#000"))
            .validate(),
        empty("item type label")
    );
    assert_eq!(
        bare_info().extension(ExtensionDef::new("a/b/c")).validate(),
        Err(ManifestError::ForeignId {
            id: "a/b/c".into(),
            plugin: "p".into()
        })
    );
    assert_eq!(
        bare_info().extension(ExtensionDef::new("p/b/c")).validate(),
        Err(ManifestError::InvalidId {
            what: "extension id",
            id: "p/b/c".into()
        })
    );
    assert_eq!(valid_info().permission("").validate(), empty("permission"));
}

#[test]
fn sdk_validate_rejects_foreign_namespaces() {
    let info = bare_info().item_type(ItemType::new("other/t", "T", "#000"));
    assert_eq!(
        info.validate(),
        Err(ManifestError::ForeignId {
            id: "other/t".into(),
            plugin: "p".into()
        })
    );
}

#[test]
fn sdk_validate_rejects_duplicates() {
    assert_eq!(
        valid_info()
            .item_type(ItemType::new("t", "Again", "#000"))
            .validate(),
        Err(ManifestError::DuplicateId {
            what: "item type",
            id: "p/t".into()
        })
    );
    assert_eq!(
        valid_info()
            .extension(ExtensionDef::new("e"))
            .extension(ExtensionDef::new("e"))
            .validate(),
        Err(ManifestError::DuplicateId {
            what: "extension",
            id: "p/e".into()
        })
    );
    assert_eq!(
        bare_info()
            .item_type(
                ItemType::new("t", "T", "#000")
                    .field("a", Kind::text(), Phase::Plan)
                    .field("a", Kind::flag(), Phase::Actual)
            )
            .validate(),
        duplicate_field("p/t", "a")
    );
    assert_eq!(
        valid_info()
            .setting(FieldDef::setting("s", Kind::text()))
            .setting(FieldDef::setting("s", Kind::text()))
            .validate(),
        duplicate_field("settings", "s")
    );
    // The same key on different owners is fine.
    assert_eq!(
        valid_info()
            .item_type(ItemType::new("u", "U", "#000").field("a", Kind::text(), Phase::Plan))
            .item_type(ItemType::new("v", "V", "#000").field("a", Kind::text(), Phase::Plan))
            .validate(),
        Ok(())
    );
}

#[test]
fn sdk_validate_rejects_extension_fields_that_collide_within_a_plugin() {
    // Plugin data is stored per plugin and key, so an extension's keys must
    // differ from the plugin's item type keys and from other extensions' keys.
    let with_type_field = || {
        bare_info().item_type(ItemType::new("t", "T", "#000").field("a", Kind::text(), Phase::Plan))
    };
    assert_eq!(
        with_type_field()
            .extension(ExtensionDef::new("e").field("a", Kind::flag(), Phase::Plan))
            .validate(),
        duplicate_field("p/e", "a")
    );
    assert_eq!(
        with_type_field()
            .extension(ExtensionDef::new("e1").field("b", Kind::flag(), Phase::Plan))
            .extension(ExtensionDef::new("e2").field("b", Kind::flag(), Phase::Plan))
            .validate(),
        duplicate_field("p/e2", "b")
    );
    // An extension declared before the types it collides with is caught too.
    assert_eq!(
        bare_info()
            .extension(ExtensionDef::new("e").field("a", Kind::flag(), Phase::Plan))
            .item_type(ItemType::new("t", "T", "#000").field("a", Kind::text(), Phase::Plan))
            .validate(),
        duplicate_field("p/e", "a")
    );
    // Distinct keys, and the same key on different item types, are fine.
    assert_eq!(
        with_type_field()
            .item_type(ItemType::new("u", "U", "#000").field("a", Kind::text(), Phase::Plan))
            .extension(ExtensionDef::new("e1").field("b", Kind::flag(), Phase::Plan))
            .extension(ExtensionDef::new("e2").field("c", Kind::flag(), Phase::Plan))
            .validate(),
        Ok(())
    );
}

#[test]
fn sdk_validate_accepts_the_core_events_and_blocks_manifest() {
    let info = Info::new("core", "Events and blocks", "0.1.0")
        .item_type(ItemType::new("event", "Event", "#4263eb"))
        .item_type(ItemType::new("block", "Block", "#2f9e44"));
    assert_eq!(info.item_types[0].id, "core/event");
    assert_eq!(info.item_types[1].id, "core/block");
    assert_eq!(info.validate(), Ok(()));
    // Declared with full ids, too.
    let info = Info::new("core", "Events and blocks", "0.1.0").item_type(ItemType::new(
        "core/event",
        "Event",
        "#4263eb",
    ));
    assert_eq!(info.validate(), Ok(()));
}

#[test]
fn sdk_validate_rejects_bad_colors() {
    for color in ["", "red", "e8590c", "#12345", "#12345g", "#1234567"] {
        let info = bare_info().item_type(ItemType::new("t", "T", color));
        assert_eq!(
            info.validate(),
            Err(ManifestError::InvalidColor {
                type_id: "p/t".into(),
                color: color.into()
            }),
            "{color:?}"
        );
    }
}

#[test]
fn sdk_validate_rejects_bad_type_references() {
    for id in ["", "run", "running/", "/run", "a/b/c", "a b/c"] {
        assert_eq!(
            valid_info().history([id], 1, 1).validate(),
            Err(ManifestError::InvalidTypeRef {
                context: "history",
                value: id.into(),
            }),
            "{id:?}"
        );
    }
    assert_eq!(
        valid_info()
            .extension(ExtensionDef::new("e").applies_to(["nonsense"]))
            .validate(),
        Err(ManifestError::InvalidTypeRef {
            context: "applies_to",
            value: "nonsense".into()
        })
    );
    // "*" is fine for applies_to, and foreign plugins' types are fine anywhere.
    assert_eq!(
        valid_info()
            .extension(ExtensionDef::new("e").applies_to(["*", "core-sleep/night"]))
            .history(["core-sleep/night"], 7, 7)
            .validate(),
        Ok(())
    );
}

#[test]
fn sdk_validate_rejects_bad_field_kinds() {
    let owner_with = |kind: FieldKind| {
        bare_info()
            .item_type(ItemType::new("t", "T", "#000").field("f", kind, Phase::Both))
            .validate()
    };
    let choice_err = Err(ManifestError::InvalidChoice {
        owner: "p/t".into(),
        key: "f".into(),
    });
    assert_eq!(owner_with(Kind::choice(Vec::<String>::new())), choice_err);
    assert_eq!(owner_with(Kind::choice(["a", "a"])), choice_err);
    assert_eq!(owner_with(Kind::choice(["a", " "])), choice_err);
    assert_eq!(owner_with(Kind::choice(["a", "b"])), Ok(()));

    let range_err = Err(ManifestError::InvalidRange {
        owner: "p/t".into(),
        key: "f".into(),
    });
    assert_eq!(owner_with(Kind::number().range(5.0, 1.0).into()), range_err);
    assert_eq!(owner_with(Kind::number().min(f64::NAN).into()), range_err);
    assert_eq!(
        owner_with(Kind::number().max(f64::INFINITY).into()),
        range_err
    );
    assert_eq!(owner_with(Kind::number().range(1.0, 1.0).into()), Ok(()));
}

#[test]
fn sdk_validate_rejects_empty_field_keys() {
    let info = valid_info().setting(FieldDef::setting("", Kind::text()));
    assert_eq!(info.validate(), empty("field key"));
}

#[test]
fn sdk_manifest_errors_read_well() {
    let err = ManifestError::DuplicateField {
        owner: "p/t".into(),
        key: "a".into(),
    };
    assert_eq!(err.to_string(), r#"duplicate field key "a" in p/t"#);
}

// --- log ---

#[test]
fn sdk_log_macros_format_and_reach_the_sink() {
    use std::cell::RefCell;
    use std::rc::Rc;

    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&seen);
    log::with_sink(
        move |level, msg| sink.borrow_mut().push((level, msg.to_owned())),
        || {
            log::debug!("d");
            log::info!("i {}", 1);
            log::warn!("w {x}", x = 2);
            log::error!("e");
            log::log(log::Level::Info, "plain");
        },
    );
    assert_eq!(
        *seen.borrow(),
        [
            (log::Level::Debug, "d".to_owned()),
            (log::Level::Info, "i 1".to_owned()),
            (log::Level::Warn, "w 2".to_owned()),
            (log::Level::Error, "e".to_owned()),
            (log::Level::Info, "plain".to_owned()),
        ]
    );
}

#[test]
fn sdk_item_field_reads_plan_and_actual() {
    let mut item = sample_item();
    item.data.push(PluginData {
        plugin: "running".into(),
        plan: vec![
            Field::new("distance", FieldValue::Number(8.0)),
            Field::new("note", FieldValue::Text("  easy  ".into())),
        ],
        actual: vec![
            Field::new("distance", FieldValue::Number(7.5)),
            Field::new("effort", FieldValue::Number(6.0)),
        ],
    });
    // Another plugin's field of the same key is never read.
    item.data.push(PluginData {
        plugin: "gym".into(),
        plan: vec![Field::new("distance", FieldValue::Number(99.0))],
        actual: vec![],
    });

    let plan = |key| item.field("running", key, Phase::Plan);
    let actual = |key| item.field("running", key, Phase::Actual);
    assert_eq!(plan("distance"), Some(&FieldValue::Number(8.0)));
    assert_eq!(actual("distance"), Some(&FieldValue::Number(7.5)));
    assert_eq!(plan("effort"), None);
    assert_eq!(actual("note"), None);
    // `Both` reads the plan, then the actual values.
    let both = |key| item.field("running", key, Phase::Both);
    assert_eq!(both("distance"), Some(&FieldValue::Number(8.0)));
    assert_eq!(both("effort"), Some(&FieldValue::Number(6.0)));
    assert_eq!(
        item.field("gym", "distance", Phase::Plan),
        Some(&FieldValue::Number(99.0))
    );
    assert_eq!(item.field("nobody", "distance", Phase::Both), None);

    // The text variant trims and refuses other kinds.
    assert_eq!(
        item.field_text("running", "note", Phase::Plan),
        Some("easy")
    );
    assert_eq!(item.field_text("running", "distance", Phase::Plan), None);
}
