//! Plugin parsers in quick-add: asked only for a keyword, merged with the
//! core's readings by score, and accepted through the same checks as a field
//! write. The plugin is a native test plugin, "parsy".

mod common;

use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::Mutex;

use common::*;
use diurna_app::api::dto::QuickReadingDto;
use diurna_app::api::{self, ErrorCode};
use diurna_app::commands::Db;
use diurna_sdk::prelude::*;

/// How many times `parse` ran, the last input and what to answer.
static CALLS: AtomicUsize = AtomicUsize::new(0);
static LAST: Mutex<Option<ParseInput>> = Mutex::new(None);
static ANSWER: Mutex<Vec<Reading>> = Mutex::new(Vec::new());
/// Serialises the tests.
static LOCK: Mutex<()> = Mutex::new(());

/// Keyword `thing`; a plan field `count`; a night type `rest`; a setting
/// `bias` with a default.
struct Parsy;

impl Plugin for Parsy {
    const HOOKS: &'static [Hook] = &[Hook::Parse, Hook::Validate];

    fn describe() -> Info {
        Info::new("parsy", "Parsy", "0.1.0")
            .item_type(ItemType::new("thing", "Thing", "#2f9e44").field(
                "count",
                Kind::number().range(0.0, 10.0),
                Phase::Plan,
            ))
            .item_type(ItemType::new("rest", "Rest", "#5f3dc4").layer(Layer::Background))
            .setting(FieldDef::setting("bias", Kind::number()).default(FieldValue::Number(3.0)))
            .parse_keywords(["thing", "stuff"])
    }

    /// Refuses the number 9.
    fn validate(_: &Owner, field: &Field) -> Vec<Problem> {
        match field.value {
            FieldValue::Number(9.0) => vec![Problem::new("Not 9.")],
            _ => Vec::new(),
        }
    }

    fn parse(input: &ParseInput) -> Vec<Reading> {
        CALLS.fetch_add(1, SeqCst);
        *LAST.lock().unwrap() = Some(input.clone());
        ANSWER.lock().unwrap().clone()
    }
}

fn parsy_db() -> Db {
    let db = db();
    register_native::<Parsy>(&db);
    db
}

fn reading(score: f32, title: &str) -> Reading {
    Reading {
        score,
        type_id: "parsy/thing".into(),
        title: title.into(),
        date: Date::new(2026, 10, 12).unwrap(),
        planned: Some(Span::new(600, 660)),
        plan: vec![Field::new("count", FieldValue::Number(2.0))],
        summary: format!("{title}!"),
    }
}

fn script(readings: Vec<Reading>) -> std::sync::MutexGuard<'static, ()> {
    let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    CALLS.store(0, SeqCst);
    *LAST.lock().unwrap() = None;
    *ANSWER.lock().unwrap() = readings;
    guard
}

fn parse(db: &Db, text: &str) -> Vec<QuickReadingDto> {
    db.parse_readings(text, "2026-10-11").unwrap()
}

#[test]
fn api_parsers_parser_runs_only_with_its_slash() {
    let _g = script(vec![reading(0.9, "A")]);
    let db = parsy_db();

    // Plain text never asks a plugin, whatever the words, and neither does an
    // unknown command, a command of another type, or a command that is not first.
    for text in [
        "gym 6pm 1h",
        "things to do",
        "nothing",
        "sleep",
        "thing x",
        "Review THING",
        "(thing), x",
        "review /thing",
        "/things x",
        "/block thing x",
        "/event thing",
        "/todo thing",
    ] {
        parse(&db, text);
        assert_eq!(
            CALLS.load(SeqCst),
            0,
            "`{text}` has no slash command of the plugin"
        );
    }
    // Its slash names, whatever their case or the comma after them: the label's
    // word, the keywords, the other type's name, the local and the full ids.
    for text in [
        "/thing x",
        "/Thing x",
        "/thing, x",
        "/stuff x",
        "/rest x",
        "/parsy/rest x",
        "/thing",
    ] {
        CALLS.store(0, SeqCst);
        parse(&db, text);
        assert_eq!(CALLS.load(SeqCst), 1, "`{text}` is a command of the plugin");
    }

    // The plugin gets what the core read, the selected date, the time and its settings.
    parse(&db, "/thing tue 6pm 1h");
    let input = LAST.lock().unwrap().clone().expect("a call");
    assert_eq!(input.selected, Date::new(2026, 10, 11).unwrap());
    assert_eq!(input.today, Date::new(2026, 10, 11).unwrap());
    assert_eq!(input.core.date, Date::new(2026, 10, 13).unwrap());
    assert_eq!(input.core.planned, Some(Span::new(1080, 1140)));
    assert_eq!(
        input.settings,
        [Field::new("bias", FieldValue::Number(3.0))],
        "declared defaults are merged in"
    );
    parse(&db, "/thing without a time");
    assert_eq!(LAST.lock().unwrap().clone().unwrap().core.planned, None);

    // A plugin that is switched off has no commands, so it is not asked.
    api::set_plugin_enabled(&mut db.lock_store(), db.host(), db.clock(), "parsy", false).unwrap();
    CALLS.store(0, SeqCst);
    let readings = parse(&db, "/thing x");
    assert_eq!(CALLS.load(SeqCst), 0);
    assert_eq!(
        readings[0].warnings,
        ["No command /thing; added as an event"]
    );
}

#[test]
fn api_parsers_text_keeps_the_slash_and_words_drop_it() {
    let _g = script(vec![]);
    let db = parsy_db();

    // `text` is the line as typed, command included and spelled as typed, so
    // a 0.2 plugin that looks for its keyword with the punctuation trimmed
    // still finds it; the core's words leave the command out.
    parse(&db, "/Thing, tue 6pm 1h some words");
    let input = LAST.lock().unwrap().clone().expect("a call");
    assert_eq!(input.text, "/Thing, tue 6pm 1h some words");
    assert_eq!(input.core.words, ["some", "words"]);
    assert!(input.text.split_whitespace().any(|t| t
        .trim_matches(|c: char| !c.is_alphanumeric())
        .eq_ignore_ascii_case("thing")));

    // Just the command: no words, no time.
    parse(&db, "/thing");
    let input = LAST.lock().unwrap().clone().expect("a call");
    assert_eq!(input.text, "/thing");
    assert!(input.core.words.is_empty());
    assert_eq!(input.core.planned, None);
}

/// A plugin with a parser and no keywords, one type `gizmo`.
struct Typey;

/// How many times `Typey` was asked.
static TYPEY_CALLS: AtomicUsize = AtomicUsize::new(0);

impl Plugin for Typey {
    const HOOKS: &'static [Hook] = &[Hook::Parse];

    fn describe() -> Info {
        Info::new("typey", "Typey", "0.1.0").item_type(ItemType::new("gizmo", "Gizmo", "#e8590c"))
    }

    fn parse(input: &ParseInput) -> Vec<Reading> {
        TYPEY_CALLS.fetch_add(1, SeqCst);
        vec![Reading {
            score: 0.8,
            type_id: "typey/gizmo".into(),
            title: input.core.words.join(" "),
            date: input.core.date,
            planned: None,
            plan: vec![],
            summary: "A gizmo".into(),
        }]
    }
}

#[test]
fn api_parsers_type_only_plugin_with_parse_is_asked() {
    let _g = script(vec![]);
    TYPEY_CALLS.store(0, SeqCst);
    let db = db();
    register_native::<Typey>(&db);

    // No keywords, and still asked, for its type's names.
    for text in ["/gizmo x", "/typey/gizmo x"] {
        TYPEY_CALLS.store(0, SeqCst);
        let readings = parse(&db, text);
        assert_eq!(TYPEY_CALLS.load(SeqCst), 1, "{text}");
        assert_eq!(readings[0].plugin.as_deref(), Some("typey"), "{text}");
        assert_eq!(readings[0].title, "x");
        assert_eq!(readings[1].plugin, None, "the core's reading follows");
        assert_eq!(readings[1].type_id, "typey/gizmo");
    }
    // But not for plain text with its name in it.
    TYPEY_CALLS.store(0, SeqCst);
    parse(&db, "gizmo x");
    assert_eq!(TYPEY_CALLS.load(SeqCst), 0);

    // The plugin's command is on the list while it counts, and gone when it is off.
    let names = |db: &Db| {
        api::slash_commands(db.host())
            .into_iter()
            .map(|c| c.name)
            .collect::<Vec<_>>()
    };
    assert!(names(&db).contains(&"gizmo".to_owned()));
    api::set_plugin_enabled(&mut db.lock_store(), db.host(), db.clock(), "typey", false).unwrap();
    assert!(!names(&db).contains(&"gizmo".to_owned()));
}

#[test]
fn quick_add_merges_plugin_readings_by_score() {
    let _g = script(vec![
        reading(0.2, "Low"),
        reading(0.9, "High"),
        reading(0.5, "Tie"),
    ]);
    let db = parsy_db();

    let readings = parse(&db, "/thing x");
    let order: Vec<(&str, Option<&str>)> = readings
        .iter()
        .map(|r| (r.title.as_str(), r.plugin.as_deref()))
        .collect();
    // 0.9 first; the core's reading (0.5) before the plugin's 0.5; 0.2 last.
    assert_eq!(
        order,
        [
            ("High", Some("parsy")),
            ("X", None),
            ("Tie", Some("parsy")),
            ("Low", Some("parsy")),
        ]
    );
    let high = &readings[0];
    assert_eq!(high.summary.as_deref(), Some("High!"));
    assert_eq!((high.start_min, high.dur_min), (600, 60));
    assert_eq!(high.plan, [Field::new("count", FieldValue::Number(2.0))]);
    assert_eq!(readings[1].plugin, None);
    assert_eq!(readings[1].summary, None);

    // Without a planned span a reading takes the core's time.
    let mut open = reading(0.8, "Open");
    open.planned = None;
    *ANSWER.lock().unwrap() = vec![open];
    let readings = parse(&db, "/thing x 6pm 2h daily");
    assert_eq!(readings[0].title, "Open");
    assert_eq!((readings[0].start_min, readings[0].dur_min), (1080, 120));
    assert_eq!(readings[0].recur.as_deref(), Some("daily"));
}

#[test]
fn quick_add_plugin_readings_ignore_plus_todos_with_a_warning() {
    let _g = script(vec![reading(0.9, "A")]);
    let db = parsy_db();

    // The core reads the line as the plugin's type, not a block, and ignores
    // the flag; a plugin reading is never open and says so.
    let readings = parse(&db, "/thing x +todos");
    let plugin = readings
        .iter()
        .find(|r| r.plugin.is_some())
        .expect("a plugin reading");
    assert!(!plugin.open);
    assert_eq!(plugin.warnings.len(), 1);
    // Without the flag there is nothing to warn about.
    let readings = parse(&db, "/thing x");
    assert!(readings.iter().all(|r| r.warnings.is_empty()));
}

#[test]
fn quick_add_a_bad_or_failing_plugin_leaves_the_core_readings() {
    let _g = script(vec![Reading {
        type_id: "core/event".into(),
        ..reading(0.9, "Stolen")
    }]);
    let db = parsy_db();
    let readings = parse(&db, "/thing x");
    assert!(readings.iter().all(|r| r.plugin.is_none()), "{readings:?}");
    assert_eq!(readings[0].title, "X");
    let health = api::list_plugins(db.host())
        .into_iter()
        .find(|p| p.id == "parsy")
        .unwrap()
        .health;
    assert_eq!(health.consecutive_failures, 1);
}

#[test]
fn quick_add_plugin_readings_take_the_cores_repeat_and_its_end() {
    let _g = script(vec![reading(0.9, "A")]);
    let db = parsy_db();
    let readings = parse(&db, "/thing x daily until 2026-12-31");
    let plugin = readings
        .iter()
        .find(|r| r.plugin.is_some())
        .expect("the plugin's reading");
    assert_eq!(plugin.recur.as_deref(), Some("daily"));
    assert_eq!(plugin.until.as_deref(), Some("2026-12-31"));
}

#[test]
fn quick_add_accepting_a_plugin_reading_writes_its_plan_fields() {
    let _g = script(vec![reading(0.9, "A")]);
    let db = parsy_db();
    let chosen = parse(&db, "/thing x").remove(0);
    let id = api::quick_add(&mut db.lock_store(), db.host(), db.clock(), chosen)
        .unwrap()
        .id;

    let fields = api::plugin_fields(&db.lock_store(), &id, Some("2026-10-12")).unwrap();
    assert_eq!(fields[0].plugin, "parsy");
    assert_eq!(fields[0].plan[0].value, FieldValue::Number(2.0));
    assert_eq!(
        api::next_undo_label(&db.lock_store()).unwrap().as_deref(),
        Some("Add item"),
        "item and plan fields are one step"
    );
    api::undo(&mut db.lock_store()).unwrap();
    assert!(on(&db.lock_store(), "2026-10-12").is_empty());

    // The checks of a field write: unknown field, out of range, another
    // plugin's type.
    let base = parse(&db, "/thing x").remove(0);
    let with_plan = |plan: Vec<Field>| QuickReadingDto {
        plan,
        ..base.clone()
    };
    let add = |r: QuickReadingDto| api::quick_add(&mut db.lock_store(), db.host(), db.clock(), r);
    assert_code(
        add(with_plan(vec![Field::new(
            "colour",
            FieldValue::Text("x".into()),
        )])),
        ErrorCode::Invalid,
    );
    assert_code(
        add(with_plan(vec![Field::new(
            "count",
            FieldValue::Number(11.0),
        )])),
        ErrorCode::Invalid,
    );
    assert_code(
        add(QuickReadingDto {
            type_id: "core/event".into(),
            ..base.clone()
        }),
        ErrorCode::Invalid,
    );
    assert!(
        on(&db.lock_store(), "2026-10-12").is_empty(),
        "nothing was created"
    );
}

#[test]
fn quick_add_a_plugin_night_in_the_early_morning_is_filed_under_the_night_before() {
    let night = Reading {
        type_id: "parsy/rest".into(),
        plan: vec![],
        planned: Some(Span::new(120, 480)),
        date: Date::new(2026, 10, 13).unwrap(),
        ..reading(0.9, "Rest")
    };
    let _g = script(vec![night]);
    let db = parsy_db();
    let chosen = parse(&db, "/thing nap").remove(0);
    // The answer is already filed, so the preview shows where it lands (D52).
    assert_eq!(
        (chosen.date.as_str(), chosen.start_min),
        ("2026-10-12", 1560)
    );
    let id = api::quick_add(&mut db.lock_store(), db.host(), db.clock(), chosen)
        .unwrap()
        .id;
    let item = api::get_item(&db.lock_store(), &id).unwrap().unwrap();
    assert_eq!(
        (item.date.to_string().as_str(), item.start_min),
        ("2026-10-12", 1560)
    );
}

#[test]
fn quick_add_the_plugins_validator_refuses_a_plugin_reading() {
    let mut nine = reading(0.9, "Nine");
    nine.plan = vec![Field::new("count", FieldValue::Number(9.0))];
    let _g = script(vec![nine]);
    let db = parsy_db();
    let chosen = parse(&db, "/thing x").remove(0);
    let result = api::quick_add(&mut db.lock_store(), db.host(), db.clock(), chosen);
    assert_code(result, ErrorCode::Invalid);
    assert!(on(&db.lock_store(), "2026-10-12").is_empty());
}

#[test]
fn quick_add_refuses_a_reading_of_a_plugin_that_is_off_or_paused() {
    let _g = script(vec![reading(0.9, "A")]);
    let db = parsy_db();
    let chosen = parse(&db, "/thing x").remove(0);
    api::set_plugin_enabled(&mut db.lock_store(), db.host(), db.clock(), "parsy", false).unwrap();
    let add = |db: &Db| api::quick_add(&mut db.lock_store(), db.host(), db.clock(), chosen.clone());
    assert_code(add(&db), ErrorCode::Invalid);
    api::set_plugin_enabled(&mut db.lock_store(), db.host(), db.clock(), "parsy", true).unwrap();

    // Paused after three failures.
    *ANSWER.lock().unwrap() = vec![Reading {
        type_id: "core/event".into(),
        ..reading(0.9, "Stolen")
    }];
    for _ in 0..3 {
        parse(&db, "/thing x");
    }
    assert_code(add(&db), ErrorCode::Invalid);
    assert!(on(&db.lock_store(), "2026-10-12").is_empty());
}

#[test]
fn parser_a_paused_plugin_is_not_asked_and_its_settings_are_not_read() {
    let _g = script(vec![Reading {
        type_id: "core/event".into(),
        ..reading(0.9, "Stolen")
    }]);
    let db = parsy_db();
    let reads = AtomicUsize::new(0);
    let settings = |_: &str| {
        reads.fetch_add(1, SeqCst);
        Ok(vec![])
    };
    let ask = |text: &str| {
        api::parse_readings_merged(db.host(), &[], db.clock(), text, "2026-10-11", &settings)
            .unwrap()
    };
    ask("gym 6pm");
    assert_eq!(reads.load(SeqCst), 0, "no keyword, no settings read");
    for _ in 0..3 {
        ask("/thing x");
    }
    assert_eq!((reads.load(SeqCst), CALLS.load(SeqCst)), (3, 3));
    ask("/thing x");
    assert_eq!(
        (reads.load(SeqCst), CALLS.load(SeqCst)),
        (3, 3),
        "paused: skipped"
    );
}
