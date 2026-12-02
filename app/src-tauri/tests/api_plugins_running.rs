//! The running plugin end to end in the app (`api_plugins_running_*`).
//!
//! What is real: the plugin is the actual component, built for
//! `wasm32-wasip2` and placed in the plugins folder of a mock app; the tests
//! drive it through IPC commands and the real driver (on a clock that runs
//! fast so its quiet period passes), and check the `plugins:update` events
//! against the IPC contract.
//!
//! What is modelled: [`Ui`] (in `running_ui/`) merges those events the way the
//! front end does, mirroring `app/ui/src/lib/pluginState.ts`, so the tests
//! assert what the UI would hold and draw.
//!
//! Today is Sunday 2026-10-11 (ISO week 41); the plugin plans from last week
//! (2026-W40) and for the next one (2026-W42).

mod common;
#[allow(dead_code)]
#[path = "ipc_contract/fixture.rs"]
mod fixture;
#[allow(dead_code)]
#[path = "ipc_contract/harness.rs"]
mod harness;
#[allow(dead_code)]
#[path = "ipc_contract/result_check.rs"]
mod result_check;
mod running_ui;

use diurna_app::api::dto::PluginDto;
use diurna_sdk::FieldKind;
use harness::Harness;
use running_ui::{absolute, absolute_span, assert_contract, call, has_prep, Ui, RUNNING, WINDOW};
use serde_json::{json, Value};

/// The running component built from the tree; `None` when `DIURNA_SKIP_WASM=1`
/// and there is no target.
fn component() -> Option<&'static [u8]> {
    diurna_wasm_build::build_plugin_cached("running", "diurna_running_plugin.wasm")
}

/// An app with the running plugin installed in its plugins folder and a clock
/// that lets the driver's quiet period pass.
fn app() -> Option<Harness> {
    let wasm = component()?;
    Some(Harness::with_plugin_files(
        |_| {},
        Box::new(common::FastClock::new()),
        &[("running.wasm", wasm)],
    ))
}

/// Writes a setting of the running plugin.
fn setting(harness: &Harness, key: &str, value: Value) {
    call(
        harness,
        "set_plugin_setting",
        json!({ "plugin": RUNNING, "key": key, "value": value }),
    );
}

/// Writes a field of the running plugin on item `id`.
fn field(harness: &Harness, id: &str, key: &str, phase: &str, value: Value) {
    call(
        harness,
        "set_plugin_field",
        json!({
            "slot": { "item_id": id, "date": null, "plugin": RUNNING, "key": key, "phase": phase },
            "value": value,
        }),
    );
}

/// Creates an item of `type_id`; returns its id.
fn create(
    harness: &Harness,
    type_id: &str,
    title: &str,
    date: &str,
    (start_min, dur_min): (i32, i32),
) -> String {
    let id = call(
        harness,
        "create_item",
        json!({ "item": {
            "type_id": type_id, "title": title, "date": date,
            "start_min": start_min, "dur_min": dur_min, "recur": null, "until": null,
        } }),
    );
    id.as_str().expect("an item id").to_owned()
}

/// What was run on a run: km, effort and minutes from the planned start.
struct Logged {
    km: f64,
    effort: f64,
    minutes: i32,
}

/// Creates a run of `plan_km` on `date` at 07:00, with `logged` as its actual.
fn run(harness: &Harness, date: &str, plan_km: f64, logged: Option<Logged>) -> String {
    let id = create(harness, "running/run", "Run", date, (420, 60));
    field(
        harness,
        &id,
        "distance",
        "plan",
        json!({ "number": plan_km }),
    );
    if let Some(Logged {
        km,
        effort,
        minutes,
    }) = logged
    {
        call(
            harness,
            "set_actual",
            json!({ "item_id": id, "date": date, "start_min": 420, "end_min": 420 + minutes }),
        );
        field(harness, &id, "distance", "actual", json!({ "number": km }));
        field(
            harness,
            &id,
            "effort",
            "actual",
            json!({ "number": effort }),
        );
    }
    id
}

/// Last week (2026-W40, Mon 28 Sep to Sun 4 Oct): 30 of 30 km at 6:00 per
/// km, effort 6.
fn log_last_week(harness: &Harness) {
    for date in ["2026-09-29", "2026-10-01", "2026-10-04"] {
        let logged = Logged {
            km: 10.0,
            effort: 6.0,
            minutes: 60,
        };
        run(harness, date, 10.0, Some(logged));
    }
}

/// Runs on Monday, Wednesday and Sunday (the long run).
fn run_days(harness: &Harness) {
    setting(
        harness,
        "run_days",
        json!({ "choices": ["mon", "wed", "sun"] }),
    );
}

/// Reports [`WINDOW`] as the days on screen.
fn show_week(harness: &Harness) {
    show_days(harness, WINDOW);
}

/// Reports the days from `from` to the day before `to` as the days on screen.
/// The plugin's stats are about this range.
fn show_days(harness: &Harness, (from, to): (&str, &str)) {
    call(
        harness,
        "set_visible_window",
        json!({ "from": from, "to": to }),
    );
}

#[test]
fn api_plugins_running_loads_from_the_folder_with_its_settings() {
    let Some(harness) = app() else { return };

    let listed = call(&harness, "list_plugins", json!({}));
    assert_contract("Plugin[]", &listed, "list_plugins");
    let plugins: Vec<PluginDto> = serde_json::from_value(listed).expect("decodes as PluginDto");
    let ids: Vec<_> = plugins.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["core", "core-sleep", "core-overhead", RUNNING]);
    let unloaded = call(&harness, "unloaded_plugins", json!({}));
    assert_eq!(unloaded["files"], json!([]), "nothing was skipped");

    let running = plugins.iter().find(|p| p.id == RUNNING).expect("running");
    assert!(!running.builtin && running.enabled);
    assert_eq!(running.name, "Running");
    assert_eq!(running.health.consecutive_failures, 0);

    let settings: Vec<(&str, &FieldKind)> = running
        .provides
        .settings
        .iter()
        .map(|def| (def.key.as_str(), &def.kind))
        .collect();
    assert_eq!(settings.len(), 7, "{settings:?}");
    let keys: Vec<&str> = settings.iter().map(|(key, _)| *key).collect();
    assert_eq!(
        keys,
        [
            "run_days",
            "long_run_day",
            "weekly_increase",
            "cutback_every",
            "goal_race",
            "warmup_minutes",
            "cooldown_minutes",
        ]
    );
    assert!(matches!(settings[0].1, FieldKind::Choices(days) if days.len() == 7));
    assert!(matches!(settings[1].1, FieldKind::Choice(days) if days.len() == 7));
    for (key, kind) in settings[2..4].iter().chain(&settings[5..]) {
        assert!(matches!(kind, FieldKind::Number(_)), "{key}: {kind:?}");
    }
    assert!(matches!(settings[4].1, FieldKind::Day));

    let run_type = running.provides.item_types.first().expect("an item type");
    assert_eq!(run_type.id, "running/run");
    let extension = running.provides.extensions.first().expect("an extension");
    assert_eq!(extension.id, "running/prep");
    assert_eq!(extension.applies_to, ["running/run"]);
    assert!(running.reads.contains(&"running/run".to_owned()));
}

#[test]
fn api_plugins_running_ghosts_arrive_in_plugins_update_with_prep_occupancy() {
    let Some(harness) = app() else { return };
    log_last_week(&harness);
    run_days(&harness);
    // A block that takes Monday morning, where a run would go.
    create(&harness, "core/block", "Focus", "2026-10-12", (360, 360));
    show_week(&harness);
    // The UI starts before the driver: everything below arrives as events.
    let mut ui = Ui::start(&harness);
    let (driver, events) = harness.start_driver();

    setting(&harness, "warmup_minutes", json!({ "number": 15.0 }));
    setting(&harness, "cooldown_minutes", json!({ "number": 20.0 }));
    // Every ghost has its occupancy, timed with the settings of both.
    let applied = ui.until(&harness, &events, |ui| {
        let ghosts = ui.ghosts();
        ghosts.len() >= 3
            && ghosts.iter().all(|g| {
                let key = g["key"].as_str().expect("a key");
                ui.occupancy_of_proposal(key)
                    .is_some_and(|entry| has_prep(entry, 15, 20))
            })
    });
    drop(driver);
    assert!(applied > 0, "the ghosts came from events");

    let ghosts = ui.ghosts();
    let next_week: Vec<_> = ghosts
        .iter()
        .filter(|g| {
            g["key"]
                .as_str()
                .is_some_and(|k| k.starts_with("run:2026-W42:"))
        })
        .collect();
    assert!(next_week.len() >= 3, "{}", ui.summary(&harness));
    for ghost in &ghosts {
        let key = ghost["key"].as_str().expect("a key");
        let week = key.strip_prefix("run:2026-W4").expect("a run key");
        assert!(
            week.starts_with(['1', '2']) && week[1..].starts_with(':'),
            "{key}"
        );
        assert_eq!(ghost["context_id"], format!("proposal:running:{key}"));
        let minutes = |name: &str| {
            ghost["plan"]
                .as_array()
                .expect("plan")
                .iter()
                .find(|f| f["key"] == name)
                .map(|f| f["value"].clone())
        };
        assert_eq!(minutes("warmup"), Some(json!({ "number": 15.0 })));
        assert_eq!(minutes("cooldown"), Some(json!({ "number": 20.0 })));
    }

    // The ghosts, preparation included, keep out of planned sleep and the block.
    let block = (
        absolute(&json!("2026-10-12"), &json!(360)),
        absolute(&json!("2026-10-12"), &json!(720)),
    );
    let mut obstacles = vec![("the block".to_owned(), block)];
    for ((plugin, key), sleep) in &ui.proposals {
        if plugin == "core-sleep" {
            obstacles.push((
                key.clone(),
                absolute_span(&sleep["date"], &sleep["planned"]),
            ));
        }
    }
    assert!(obstacles.len() > 2, "planned nights to avoid");
    for ghost in &ghosts {
        let key = ghost["key"].as_str().expect("a key");
        let entry = ui.occupancy_of_proposal(key).expect("occupancy");
        assert_eq!(entry["item_id"], Value::Null);
        assert_eq!(entry["proposal"], json!({ "plugin": RUNNING, "key": key }));
        let (start, end) = absolute_span(&entry["date"], &entry["occupied"]);
        for (name, (from, to)) in &obstacles {
            assert!(end <= *from || start >= *to, "{key} overlaps {name}");
        }
    }
    // Monday's run waits for the block to end.
    let monday = ghosts.iter().find(|g| g["date"] == "2026-10-12");
    let monday = monday.expect("a run on Monday");
    let entry = ui.occupancy_of_proposal(monday["key"].as_str().expect("a key"));
    assert!(entry.expect("occupancy")["occupied"]["start"].as_i64() >= Some(720));
}

#[test]
fn api_plugins_running_stats_and_jump_warning_reach_the_ui() {
    let Some(harness) = app() else { return };
    log_last_week(&harness);
    // This week (2026-W41): 8.4 of 8 km run on Monday, and 28 km planned for
    // today. The 36 km are 20% over the 30 km logged last week.
    let monday = run(
        &harness,
        "2026-10-05",
        8.0,
        Some(Logged {
            km: 8.4,
            effort: 5.0,
            minutes: 50,
        }),
    );
    let sunday = create(
        &harness,
        "running/run",
        "Long run",
        "2026-10-11",
        (1020, 170),
    );
    field(
        &harness,
        &sunday,
        "distance",
        "plan",
        json!({ "number": 28.0 }),
    );
    // The week with the 36 km on screen: the stats are about the days shown.
    show_days(&harness, ("2026-10-05", "2026-10-12"));
    let mut ui = Ui::start(&harness);
    let (driver, events) = harness.start_driver();

    // Anything that touches the plugin makes the driver run it.
    setting(&harness, "weekly_increase", json!({ "number": 10.0 }));
    let applied = ui.until(&harness, &events, |ui| {
        !ui.stat_lines().is_empty() && !ui.running(ui.warnings()).is_empty()
    });
    drop(driver);
    assert!(applied > 0, "stats and warning came from events");

    let lines = ui.stat_lines();
    assert_eq!(lines[0]["label"], "Running, this week");
    assert_eq!(lines[0]["value"], "8.4 of 36 km");
    let warnings = ui.running(ui.warnings());
    assert_eq!(warnings.len(), 1, "{warnings:#?}");
    let jump = &warnings[0];
    assert_eq!(jump["item_id"], monday.as_str(), "on the week's first run");
    assert_eq!(jump["severity"], "warn");
    let message = jump["message"].as_str().expect("a message");
    for part in ["2026-W41", "36 km", "+20%", "30 km"] {
        assert!(message.contains(part), "{part} in {message}");
    }
    assert!(warnings.iter().all(|w| w["item_id"] != sunday.as_str()));
}

#[test]
fn api_plugins_running_accepting_a_ghost_stops_proposing_it() {
    let Some(harness) = app() else { return };
    log_last_week(&harness);
    run_days(&harness);
    show_week(&harness);
    let mut ui = Ui::start(&harness);
    let (driver, events) = harness.start_driver();

    // A warm-up that is not the default (10), waited for before accepting.
    setting(&harness, "warmup_minutes", json!({ "number": 11.0 }));
    let applied = ui.until(&harness, &events, |ui| all_prep(ui, 11, 5));
    assert!(applied > 0, "the ghosts came from events");
    let key = ui
        .ghosts()
        .iter()
        .filter_map(|g| g["key"].as_str())
        .find(|k| k.starts_with("run:2026-W42:"))
        .expect("a ghost of next week")
        .to_owned();
    let others = ui.ghosts().len() - 1;

    let accepted = call(
        &harness,
        "accept_proposal",
        json!({ "plugin": RUNNING, "key": key, "actual": null }),
    );
    let accepted_at = accepted["revision"].as_i64().expect("a revision");
    ui.apply_result(&accepted);
    assert!(!ui
        .proposals
        .contains_key(&(RUNNING.to_owned(), key.clone())));
    let item_id = accepted["item_id"].as_str().expect("an item id").to_owned();

    // The next update after the accept: the ghost is gone, its item has
    // taken its time, and the other ghosts stay clear of it.
    let applied = ui.until(&harness, &events, |ui| {
        ui.revision > accepted_at && ui.entry(&item_id).is_some()
    });
    assert!(applied > 0, "the item's occupancy came from an event");
    let entry = ui.entry(&item_id).expect("the item's occupancy");
    assert!(has_prep(entry, 11, 5), "{entry}");
    assert!(
        ui.occupancy_of_proposal(&key).is_none(),
        "its ghost is not drawn"
    );
    assert_eq!(ui.ghosts().len(), others, "{}", ui.summary(&harness));
    assert_clear_of_item(&ui, &item_id);

    // A later recompute of the plugin does not bring it back.
    let before = ui.revision;
    setting(&harness, "warmup_minutes", json!({ "number": 12.0 }));
    let applied = ui.until(&harness, &events, |ui| all_prep(ui, 12, 5));
    drop(driver);
    assert!(applied > 0 && ui.revision > before);
    let again: Vec<_> = ui
        .offered
        .iter()
        .filter(|(revision, plugin, k)| *revision > accepted_at && plugin == RUNNING && *k == key)
        .collect();
    assert!(again.is_empty(), "proposed again: {again:?}");
    let listed = call(&harness, "list_proposals", json!({}));
    assert!(!listed
        .as_array()
        .expect("a list")
        .iter()
        .any(|p| p["key"] == key.as_str()));
    assert_eq!(ui.ghosts().len(), others);
    assert_clear_of_item(&ui, &item_id);
}

/// Whether there are ghosts and every one is drawn with a warm-up of
/// `warmup` and a cool-down of `cooldown` minutes.
fn all_prep(ui: &Ui, warmup: i64, cooldown: i64) -> bool {
    let ghosts = ui.ghosts();
    ghosts.len() >= 3
        && ghosts.iter().all(|g| {
            let key = g["key"].as_str().expect("a key");
            ui.occupancy_of_proposal(key)
                .is_some_and(|entry| has_prep(entry, warmup, cooldown))
        })
}

/// Asserts that no ghost's occupied time overlaps that of item `id`: the
/// planner placed them around the accepted run, not the host.
fn assert_clear_of_item(ui: &Ui, id: &str) {
    let item = ui.entry(id).expect("the item's occupancy");
    let (from, to) = absolute_span(&item["date"], &item["occupied"]);
    for ghost in ui.ghosts() {
        let key = ghost["key"].as_str().expect("a key");
        let entry = ui.occupancy_of_proposal(key).expect("occupancy");
        let (start, end) = absolute_span(&entry["date"], &entry["occupied"]);
        assert!(
            end <= from || start >= to,
            "{key} overlaps the accepted run"
        );
    }
}
