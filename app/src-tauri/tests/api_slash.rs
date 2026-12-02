//! The slash commands of the quick-add line: the list the UI shows, and how
//! it follows the plugins that are on (D65).

mod common;

use common::*;
use diurna_app::api::{self, dto::SlashKind};
use diurna_app::commands::Db;
use diurna_sdk::prelude::*;

/// A plugin with one type, `Gizmo`, and a parse keyword that is a reserved
/// command name, so it is dropped. Its parser answers with a reading of a type
/// that is not its own, which counts as a failure.
struct Gizmo;

impl Plugin for Gizmo {
    const HOOKS: &'static [Hook] = &[Hook::Parse];

    fn describe() -> Info {
        Info::new("gizmo", "Gizmo works", "0.1.0")
            .item_type(ItemType::new("gizmo", "Gizmo", "#e8590c"))
            .parse_keywords(["block", "widget"])
    }

    fn parse(input: &ParseInput) -> Vec<Reading> {
        vec![Reading {
            score: 0.9,
            type_id: "core/event".into(),
            title: "Stolen".into(),
            date: input.core.date,
            planned: None,
            plan: vec![],
            summary: String::new(),
        }]
    }
}

fn names(db: &Db) -> Vec<String> {
    api::slash_commands(db.host())
        .into_iter()
        .map(|c| c.name)
        .collect()
}

#[test]
fn api_slash_commands_list_builtins_then_plugins() {
    let db = db();
    register_native::<Gizmo>(&db);
    let commands = api::slash_commands(db.host());
    assert_eq!(
        commands.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
        ["event", "block", "todo", "sleep", "gizmo"]
    );

    let event = &commands[0];
    assert_eq!(
        (
            event.kind,
            event.type_id.as_deref(),
            event.plugin.as_deref()
        ),
        (SlashKind::Type, Some("core/event"), None)
    );
    assert_eq!(
        (event.label.as_str(), event.description.as_str()),
        ("Event", "New Event")
    );

    let block = &commands[1];
    assert_eq!(block.aliases, ["task"]);
    assert_eq!(block.type_id.as_deref(), Some("core/block"));

    let todo = &commands[2];
    assert_eq!(todo.kind, SlashKind::Todo);
    assert_eq!(
        (
            todo.type_id.as_deref(),
            todo.plugin.as_deref(),
            todo.color.as_deref()
        ),
        (None, None, None)
    );
    assert_eq!(todo.label, "Todo");
    assert_eq!(todo.description, "Add a todo: due fri !high 45m");

    let sleep = &commands[3];
    assert_eq!(sleep.aliases, ["night", "core-sleep/night"]);
    assert_eq!(sleep.type_id.as_deref(), Some("core-sleep/night"));
    assert_eq!(sleep.plugin.as_deref(), Some("core-sleep"));
    assert_eq!(
        (sleep.label.as_str(), sleep.description.as_str()),
        ("Sleep", "New Sleep · Sleep")
    );
    assert_eq!(sleep.color.as_deref(), Some("#5A48C4"));

    // The keyword that is a plugin's own word is another name; a reserved one is not.
    let gizmo = &commands[4];
    assert_eq!(gizmo.aliases, ["gizmo/gizmo", "widget"]);
    assert_eq!(gizmo.description, "New Gizmo · Gizmo works");

    // The wire form.
    let json = serde_json::to_value(sleep).unwrap();
    assert_eq!(json["kind"], "type");
    assert_eq!(serde_json::to_value(todo).unwrap()["kind"], "todo");
}

#[test]
fn api_slash_commands_follow_plugin_switch_off() {
    let db = db();
    register_native::<Gizmo>(&db);
    assert!(names(&db).contains(&"sleep".to_owned()));

    let set_enabled = |plugin: &str, enabled: bool| {
        api::set_plugin_enabled(&mut db.lock_store(), db.host(), db.clock(), plugin, enabled)
            .unwrap();
    };
    set_enabled("core-sleep", false);
    assert_eq!(names(&db), ["event", "block", "todo", "gizmo"]);
    // The command is gone: it is unknown now.
    let readings = db.parse_readings("/sleep 11pm", "2026-10-11").unwrap();
    assert_eq!(readings[0].type_id, "core/event");
    assert_eq!(
        readings[0].warnings,
        ["No command /sleep; added as an event"]
    );

    set_enabled("gizmo", false);
    assert_eq!(names(&db), ["event", "block", "todo"]);

    // Back on: back in registration order.
    set_enabled("core-sleep", true);
    set_enabled("gizmo", true);
    assert_eq!(names(&db), ["event", "block", "todo", "sleep", "gizmo"]);
    let readings = db.parse_readings("/sleep 11pm", "2026-10-11").unwrap();
    assert_eq!(readings[0].type_id, "core-sleep/night");
}

#[test]
fn api_slash_commands_drop_the_commands_of_a_paused_plugin() {
    let db = db();
    register_native::<Gizmo>(&db);
    assert!(names(&db).contains(&"gizmo".to_owned()));
    // Three failures in a row pause the plugin, with no change of epoch.
    for _ in 0..3 {
        db.parse_readings("/gizmo x", "2026-10-11").unwrap();
    }
    assert_eq!(names(&db), ["event", "block", "todo", "sleep"]);
    let readings = db.parse_readings("/gizmo x", "2026-10-11").unwrap();
    assert_eq!(
        readings[0].warnings,
        ["No command /gizmo; added as an event"]
    );

    // Re-enabling brings the command back.
    db.host().re_enable("gizmo", 0).unwrap();
    assert!(names(&db).contains(&"gizmo".to_owned()));
}

#[test]
fn api_slash_dropped_keywords_are_logged_once_per_epoch() {
    let db = db();
    register_native::<Gizmo>(&db);
    let lines = |db: &Db| {
        db.host()
            .logs()
            .lines("gizmo")
            .into_iter()
            .filter(|l| l.message.contains("\"block\""))
            .count()
    };
    assert_eq!(lines(&db), 0, "nothing is built until it is asked for");
    for _ in 0..2 {
        api::slash_commands(db.host());
        db.parse_readings("/gizmo x", "2026-10-11").unwrap();
    }
    assert_eq!(lines(&db), 1);

    // A new epoch builds it again, and reports again.
    api::set_plugin_enabled(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        "core-sleep",
        false,
    )
    .unwrap();
    api::slash_commands(db.host());
    api::slash_commands(db.host());
    assert_eq!(lines(&db), 2);
}

#[test]
fn api_slash_event_and_block_work_while_core_is_off() {
    let db = db();
    api::set_plugin_enabled(&mut db.lock_store(), db.host(), db.clock(), "core", false).unwrap();
    // Both stay on the list and parse; nothing answers `internal`.
    assert_eq!(names(&db), ["event", "block", "todo", "sleep"]);
    let event = db.parse_readings("/event Lunch fri", "2026-10-11").unwrap();
    assert_eq!(
        (event[0].type_id.as_str(), event[0].title.as_str()),
        ("core/event", "Lunch")
    );
    let block = db
        .parse_readings("/block Work fri +todos", "2026-10-11")
        .unwrap();
    assert_eq!(block[0].type_id, "core/block");
    assert!(block[0].open);
    assert_eq!((block[0].start_min, block[0].dur_min), (540, 90));
    let commands = api::slash_commands(db.host());
    assert_eq!(commands[0].color, None);
    assert_eq!(commands[0].description, "New Event");
}
