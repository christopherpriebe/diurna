//! The plugin commands through the `api` module: built-ins, proposals,
//! plugin fields, settings and occupancy over a real host and an in-memory
//! store. Today is Sunday 2026-10-11 (fixed clock); recomputes are run by
//! hand (`flush`) instead of by the driver thread.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc;
use std::time::Duration;

use crate::common::*;
use diurna_api::dto::{FieldSlotDto, ItemEditDto, StaleHookDto};
use diurna_api::Db;
use diurna_api::{self as api, ErrorCode, SystemClock};
use diurna_core::Date;
use diurna_host::{CalendarEntry, CalendarError, CalendarSource};
use diurna_sdk::{CellValue, Entry, Field, FieldValue, Mode, PluginData, Row, Segment};
use diurna_store::Store;

// --- plugins ---------------------------------------------------------------

#[test]
fn api_plugins_builtins_are_registered_and_listed() {
    let db = db();
    let plugins = api::list_plugins(db.host());
    let ids: Vec<&str> = plugins.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["core", "core-sleep", "core-overhead"]);
    assert!(plugins.iter().all(|p| p.builtin));
    assert!(plugins
        .iter()
        .all(|p| p.health.state == diurna_api::dto::HealthState::Healthy));

    let sleep = &plugins[1];
    assert_eq!(sleep.provides.item_types[0].id, "core-sleep/night");
    assert!(sleep.provides.settings.iter().any(|s| s.key == "bedtime"));
    assert_eq!(sleep.reads, ["core-sleep/night"]);
    let overhead = &plugins[2];
    assert_eq!(overhead.provides.extensions[0].id, "core-overhead/steps");
    assert_eq!(overhead.provides.extensions[0].applies_to, ["*"]);
    assert_eq!(overhead.call_micros, None, "not called yet");
}

#[test]
fn api_plugins_call_time_is_reported_after_a_recompute() {
    let (db, update) = ready();
    let sleep = update.plugins.iter().find(|p| p.id == SLEEP).unwrap();
    assert!(sleep.call_micros.is_some());
    assert_eq!(api::list_plugins(db.host()).len(), update.plugins.len());
}

#[test]
fn api_plugins_re_enable_marks_everything_dirty() {
    let (db, _) = ready();
    assert_eq!(db.host().next_due_ms(), None);
    api::re_enable_plugin(&mut db.lock_store(), db.host(), db.clock(), SLEEP).unwrap();
    assert!(db.host().next_due_ms().is_some());
    assert_code(
        api::re_enable_plugin(&mut db.lock_store(), db.host(), db.clock(), "nope"),
        ErrorCode::NotFound,
    );
}

// --- recompute and proposals ---------------------------------------------------

#[test]
fn api_plugins_recompute_produces_core_sleep_proposals() {
    let (db, update) = ready();
    let list = proposals(&db);
    assert!(!list.is_empty());
    assert!(list.iter().all(|p| p.plugin == SLEEP
        && p.type_id == "core-sleep/night"
        && p.mode == Mode::Standing
        && !p.stale));
    assert!(list.iter().any(|p| p.key == "sleep:2026-10-11"), "{list:?}");
    assert_eq!(update.proposals.added.len(), list.len());
    assert!(update.planned.contains(&SLEEP.to_owned()));
    assert!(update.checked.contains(&SLEEP.to_owned()));
    // The weekly average is a stat of the planned plugin.
    assert!(update.stats.iter().any(|s| s.plugin == SLEEP));
}

#[test]
fn api_plugins_state_is_the_accumulated_update() {
    let (db, update) = ready();
    let state = api::plugin_state(db.host());
    assert_eq!(state.proposals.added.len(), update.proposals.added.len());
    let mut stats = state.stats.clone();
    stats.sort_by(|a, b| a.plugin.cmp(&b.plugin));
    let mut expected = update.stats.clone();
    expected.sort_by(|a, b| a.plugin.cmp(&b.plugin));
    assert_eq!(stats, expected);
    assert_eq!(state.occupancy, update.occupancy);
    assert_eq!(state.planned.len(), 3);
    assert_eq!(state.checked, state.planned);
}

#[test]
fn api_plugins_accept_turns_a_proposal_into_an_item_and_removes_it() {
    let (db, _) = ready();
    let night = first_night(&db);
    let before = proposals(&db).len();

    let accepted = {
        let mut store = db.lock_store();
        api::accept_proposal(
            &mut store,
            db.host(),
            db.clock(),
            &night.plugin,
            &night.key,
            None,
        )
        .unwrap()
    };

    let item = api::get_item(&db.lock_store(), &accepted.item_id)
        .unwrap()
        .expect("the item exists");
    assert_eq!(item.type_id, night.type_id);
    assert_eq!(item.title, night.title);
    assert_eq!(item.date, night.date);
    assert_eq!(item.start_min, night.planned.start);
    assert_eq!(item.dur_min, night.planned.end - night.planned.start);
    assert_eq!(item.source.as_deref(), Some(night.key.as_str()));
    assert_eq!(item.recur, None);

    // Gone from the cache at once, and the diff says so.
    assert_eq!(proposals(&db).len(), before - 1);
    assert!(proposals(&db).iter().all(|p| p.key != night.key));
    assert_eq!(accepted.diff.removed.len(), 1);
    assert_eq!(accepted.diff.removed[0].key, night.key);

    // It stays gone after the plugins plan again, and the change was reported.
    assert!(db.host().next_due_ms().is_some());
    flush(&db);
    assert!(proposals(&db).iter().all(|p| p.key != night.key));

    // One undo removes the accepted item (and nothing else).
    api::undo(&mut db.lock_store()).unwrap();
    assert_eq!(
        api::get_item(&db.lock_store(), &accepted.item_id).unwrap(),
        None
    );
}

#[test]
fn api_plugins_accept_unknown_proposal_is_not_found() {
    let (db, _) = ready();
    let mut store = db.lock_store();
    assert_code(
        api::accept_proposal(
            &mut store,
            db.host(),
            db.clock(),
            SLEEP,
            "sleep:1999-01-01",
            None,
        ),
        ErrorCode::NotFound,
    );
    assert_code(
        api::accept_proposal(&mut store, db.host(), db.clock(), "nope", "x", None),
        ErrorCode::NotFound,
    );
}

#[test]
fn api_plugins_dismiss_persists() {
    let (db, _) = ready();
    let night = first_night(&db);

    let diff = {
        let mut store = db.lock_store();
        api::dismiss_proposal(&mut store, db.host(), db.clock(), &night.plugin, &night.key).unwrap()
    };
    assert_eq!(diff.diff.removed.len(), 1);
    // The dismissal is a recorded step, and the answer names it.
    let newest = db.lock_store().next_undo().unwrap().map(|s| s.id);
    assert!(newest.is_some());
    assert_eq!(diff.undo_step, newest);
    assert!(proposals(&db).iter().all(|p| p.key != night.key));
    assert!(db
        .lock_store()
        .dismissed(SLEEP)
        .unwrap()
        .contains(&night.key));

    // The plugin proposes it again on the next plan; the cache drops it.
    db.host().mark_all(0);
    let update = flush(&db);
    assert!(proposals(&db).iter().all(|p| p.key != night.key));
    assert!(update.proposals.added.iter().all(|p| p.key != night.key));

    let mut store = db.lock_store();
    assert_code(
        api::dismiss_proposal(&mut store, db.host(), db.clock(), SLEEP, &night.key),
        ErrorCode::NotFound,
    );
}

#[test]
fn api_plugins_edit_accepts_first_and_applies_the_edit() {
    let (db, _) = ready();
    let night = first_night(&db);
    let edit = ItemEditDto {
        title: Some("Late night".into()),
        start_min: Some(night.planned.start + 60),
        dur_min: Some(420),
    };

    let accepted = {
        let mut store = db.lock_store();
        api::edit_proposal(
            &mut store,
            db.host(),
            db.clock(),
            &night.plugin,
            &night.key,
            edit,
            None,
        )
        .unwrap()
    };

    let item = api::get_item(&db.lock_store(), &accepted.item_id)
        .unwrap()
        .unwrap();
    assert_eq!(item.title, "Late night");
    assert_eq!(item.start_min, night.planned.start + 60);
    assert_eq!(item.dur_min, 420);
    assert_eq!(
        item.source.as_deref(),
        Some(night.key.as_str()),
        "accepted from the proposal"
    );
    assert_eq!(accepted.diff.removed[0].key, night.key);
    assert!(proposals(&db).iter().all(|p| p.key != night.key));
}

#[test]
fn api_plugins_edit_refused_leaves_the_proposal_on_offer() {
    let (db, _) = ready();
    let night = first_night(&db);
    let edit = ItemEditDto {
        dur_min: Some(-1),
        ..ItemEditDto::default()
    };
    {
        let mut store = db.lock_store();
        assert_code(
            api::edit_proposal(
                &mut store,
                db.host(),
                db.clock(),
                &night.plugin,
                &night.key,
                edit,
                None,
            ),
            ErrorCode::Invalid,
        );
    }
    assert!(proposals(&db).iter().any(|p| p.key == night.key));
}

// --- plugin fields -------------------------------------------------------------

#[test]
fn api_plugins_field_write_is_validated_against_the_manifest() {
    let db = db();
    let mut store = db.lock_store();
    let id = api::create_item(&mut store, event("Gym", "2026-10-12", 1080, 60)).unwrap();
    let write = |store: &mut diurna_store::Store,
                 item: &str,
                 plugin: &str,
                 key: &str,
                 phase: &str,
                 value: FieldValue| {
        api::set_plugin_field(
            store,
            db.host(),
            db.clock(),
            &FieldSlotDto {
                item_id: item.to_owned(),
                date: None,
                plugin: plugin.into(),
                key: key.into(),
                phase: phase.into(),
            },
            value,
        )
    };

    // Unknown key, wrong kind, wrong phase, bad phase, unknown plugin or item.
    let nope = segments(&[("Pack", 10)]);
    assert_code(
        write(&mut store, &id, OVERHEAD, "nope", "plan", nope.clone()),
        ErrorCode::Invalid,
    );
    assert_code(
        write(
            &mut store,
            &id,
            OVERHEAD,
            "before",
            "plan",
            FieldValue::Number(5.0),
        ),
        ErrorCode::Invalid,
    );
    assert_code(
        write(&mut store, &id, OVERHEAD, "before", "actual", nope.clone()),
        ErrorCode::Invalid,
    );
    assert_code(
        write(&mut store, &id, OVERHEAD, "before", "both", nope.clone()),
        ErrorCode::Invalid,
    );
    assert_code(
        write(&mut store, &id, "nope", "before", "plan", nope.clone()),
        ErrorCode::NotFound,
    );
    assert_code(
        write(&mut store, "missing", OVERHEAD, "before", "plan", nope),
        ErrorCode::NotFound,
    );
    assert!(api::plugin_fields(&store, &id, Some("2026-10-12"))
        .unwrap()
        .is_empty());

    // A valid write lands under the plugin's namespace.
    let pack = segments(&[("Pack bag", 10), ("Commute", 20)]);
    write(&mut store, &id, OVERHEAD, "before", "plan", pack.clone()).unwrap();
    let data = api::plugin_fields(&store, &id, Some("2026-10-12")).unwrap();
    assert_eq!(data.len(), 1);
    assert_eq!(data[0].plugin, OVERHEAD);
    assert_eq!(data[0].plan, [Field::new("before", pack)]);
    assert!(data[0].actual.is_empty());
    drop(store);
    assert!(db.host().next_due_ms().is_some(), "the change was reported");
}

#[test]
fn api_plugins_set_field_actual_needs_a_day() {
    let db = db();
    let mut store = db.lock_store();
    let id = api::create_item(
        &mut store,
        diurna_api::dto::NewItemDto {
            type_id: "core-sleep/night".into(),
            ..series("Night", "2026-10-11", diurna_core::Rule::Daily, None)
        },
    )
    .unwrap();
    let write = |store: &mut diurna_store::Store, day: Option<&str>| {
        api::set_plugin_field(
            store,
            db.host(),
            db.clock(),
            &FieldSlotDto {
                item_id: id.to_owned(),
                date: day.map(str::to_owned),
                plugin: SLEEP.into(),
                key: "quality".into(),
                phase: "actual".into(),
            },
            FieldValue::Choice("good".into()),
        )
    };
    // No day: the value would read as logged on every occurrence.
    assert_code(write(&mut store, None), ErrorCode::Invalid);
    assert!(api::plugin_fields(&store, &id, Some("2026-10-12"))
        .unwrap()
        .is_empty());
    write(&mut store, Some("2026-10-12")).unwrap();
    assert!(api::plugin_fields(&store, &id, Some("2026-10-13"))
        .unwrap()
        .is_empty());
}

#[test]
fn api_plugins_clear_field_brings_the_series_value_back_in_one_undo_step() {
    let db = db();
    let mut store = db.lock_store();
    let id = api::create_item(
        &mut store,
        series("Gym", "2026-10-12", diurna_core::Rule::Weekly, None),
    )
    .unwrap();
    let set = |store: &mut diurna_store::Store, day: Option<&str>, list: &[(&str, u32)]| {
        api::set_plugin_field(
            store,
            db.host(),
            db.clock(),
            &FieldSlotDto {
                item_id: id.to_owned(),
                date: day.map(str::to_owned),
                plugin: OVERHEAD.into(),
                key: "before".into(),
                phase: "plan".into(),
            },
            segments(list),
        )
        .unwrap()
    };
    let clear = |store: &mut diurna_store::Store, day: Option<&str>, key: &str, phase: &str| {
        api::clear_plugin_field(
            store,
            db.host(),
            db.clock(),
            &FieldSlotDto {
                item_id: id.to_owned(),
                date: day.map(str::to_owned),
                plugin: OVERHEAD.into(),
                key: key.into(),
                phase: phase.into(),
            },
        )
    };
    set(&mut store, None, &[("Pack bag", 10)]);
    set(&mut store, Some("2026-10-19"), &[("Quick", 5)]);
    let plan = |store: &diurna_store::Store, day: Option<&str>| {
        api::plugin_fields(store, &id, day).unwrap()[0].plan.clone()
    };
    assert_eq!(
        plan(&store, Some("2026-10-19")),
        [Field::new("before", segments(&[("Quick", 5)]))]
    );
    // Without a day only the series-level value is read: the override is not in it.
    assert_eq!(
        plan(&store, None),
        [Field::new("before", segments(&[("Pack bag", 10)]))]
    );

    // Clearing the day's value brings the series value back, in one undo step.
    clear(&mut store, Some("2026-10-19"), "before", "plan").unwrap();
    assert_eq!(
        plan(&store, Some("2026-10-19")),
        [Field::new("before", segments(&[("Pack bag", 10)]))]
    );
    api::undo(&mut store).unwrap().unwrap();
    assert_eq!(
        plan(&store, Some("2026-10-19")),
        [Field::new("before", segments(&[("Quick", 5)]))]
    );

    // Clearing the series-level value leaves the override alone.
    clear(&mut store, None, "before", "plan").unwrap();
    assert!(api::plugin_fields(&store, &id, None).unwrap().is_empty());
    assert_eq!(
        plan(&store, Some("2026-10-19")),
        [Field::new("before", segments(&[("Quick", 5)]))]
    );
    // Clearing what is not stored is fine.
    clear(&mut store, None, "before", "plan").unwrap();
}

#[test]
fn api_plugins_clear_field_is_validated_and_reported() {
    let db = db();
    let id = api::create_item(&mut db.lock_store(), event("Gym", "2026-10-12", 1080, 60)).unwrap();
    api::set_visible_window(db.host(), db.clock(), "2026-10-11", "2026-10-17").unwrap();
    for _ in 0..10 {
        if db.recompute_pending(true).unwrap().is_none() {
            break;
        }
    }
    assert!(db.host().next_due_ms().is_none(), "settled");
    let mut store = db.lock_store();
    let mut clear = |item: &str, plugin: &str, key: &str, phase: &str, day: Option<&str>| {
        api::clear_plugin_field(
            &mut store,
            db.host(),
            db.clock(),
            &FieldSlotDto {
                item_id: item.to_owned(),
                date: day.map(str::to_owned),
                plugin: plugin.into(),
                key: key.into(),
                phase: phase.into(),
            },
        )
    };
    assert_code(
        clear(&id, OVERHEAD, "nope", "plan", None),
        ErrorCode::Invalid,
    );
    assert_code(
        clear(&id, OVERHEAD, "before", "actual", None),
        ErrorCode::Invalid,
    );
    assert_code(
        clear(&id, OVERHEAD, "before", "both", None),
        ErrorCode::Invalid,
    );
    assert_code(
        clear(&id, OVERHEAD, "before", "plan", Some("nope")),
        ErrorCode::Invalid,
    );
    assert_code(
        clear(&id, "nope", "before", "plan", None),
        ErrorCode::NotFound,
    );
    assert_code(
        clear("missing", OVERHEAD, "before", "plan", None),
        ErrorCode::NotFound,
    );
    assert!(
        db.host().next_due_ms().is_none(),
        "refused clears report nothing"
    );
    // Nothing stored: no change is reported and no undo step is left.
    clear(&id, OVERHEAD, "before", "plan", None).unwrap();
    assert!(
        db.host().next_due_ms().is_none(),
        "a no-op clear reports nothing"
    );
    assert_eq!(
        api::next_undo_label(&store).unwrap().as_deref(),
        Some("Add item")
    );
    let mut clear = |plugin_day: Option<&str>| {
        api::clear_plugin_field(
            &mut store,
            db.host(),
            db.clock(),
            &FieldSlotDto {
                item_id: id.to_owned(),
                date: plugin_day.map(str::to_owned),
                plugin: OVERHEAD.into(),
                key: "before".into(),
                phase: "plan".into(),
            },
        )
    };
    clear(Some("2026-10-12")).unwrap();
    assert!(db.host().next_due_ms().is_none());
    // A real value is cleared, reported, and is the newest undo step.
    api::set_plugin_field(
        &mut store,
        db.host(),
        db.clock(),
        &FieldSlotDto {
            item_id: id.to_owned(),
            date: None,
            plugin: OVERHEAD.into(),
            key: "before".into(),
            phase: "plan".into(),
        },
        segments(&[("Pack", 5)]),
    )
    .unwrap();
    drop(store);
    for _ in 0..10 {
        if db.recompute_pending(true).unwrap().is_none() {
            break;
        }
    }
    let mut store = db.lock_store();
    api::clear_plugin_field(
        &mut store,
        db.host(),
        db.clock(),
        &FieldSlotDto {
            item_id: id.to_owned(),
            date: None,
            plugin: OVERHEAD.into(),
            key: "before".into(),
            phase: "plan".into(),
        },
    )
    .unwrap();
    assert!(db.host().next_due_ms().is_some(), "the change was reported");
    assert_eq!(
        api::next_undo_label(&store).unwrap().as_deref(),
        Some("Clear field")
    );
}

#[test]
fn api_plugins_field_write_for_an_item_type_of_the_plugin() {
    let db = db();
    let mut store = db.lock_store();
    let night = api::create_item(
        &mut store,
        diurna_api::dto::NewItemDto {
            type_id: "core-sleep/night".into(),
            ..event("Night", "2026-10-11", 1380, 480)
        },
    )
    .unwrap();
    api::set_plugin_field(
        &mut store,
        db.host(),
        db.clock(),
        &FieldSlotDto {
            item_id: night.to_owned(),
            date: None,
            plugin: SLEEP.into(),
            key: "quality".into(),
            phase: "actual".into(),
        },
        FieldValue::Choice("good".into()),
    )
    .unwrap();
    // `quality` is an actual field; planning it is refused.
    assert_code(
        api::set_plugin_field(
            &mut store,
            db.host(),
            db.clock(),
            &FieldSlotDto {
                item_id: night.to_owned(),
                date: None,
                plugin: SLEEP.into(),
                key: "quality".into(),
                phase: "plan".into(),
            },
            FieldValue::Choice("good".into()),
        ),
        ErrorCode::Invalid,
    );
    assert_code(
        api::set_plugin_field(
            &mut store,
            db.host(),
            db.clock(),
            &FieldSlotDto {
                item_id: night.to_owned(),
                date: None,
                plugin: SLEEP.into(),
                key: "quality".into(),
                phase: "actual".into(),
            },
            FieldValue::Choice("superb".into()),
        ),
        ErrorCode::Invalid,
    );
}

// --- settings ------------------------------------------------------------------

#[test]
fn api_plugins_settings_write_is_validated() {
    let db = db();
    let mut store = db.lock_store();
    let set = |store: &mut diurna_store::Store, plugin: &str, key: &str, value: FieldValue| {
        api::set_plugin_setting(store, db.host(), db.clock(), plugin, key, value)
    };

    assert_code(
        set(
            &mut store,
            SLEEP,
            "bedtime",
            FieldValue::Text("late".into()),
        ),
        ErrorCode::Invalid,
    );
    assert_code(
        set(&mut store, SLEEP, "nope", FieldValue::Duration(60)),
        ErrorCode::Invalid,
    );
    assert_code(
        set(&mut store, "nope", "bedtime", FieldValue::Duration(60)),
        ErrorCode::NotFound,
    );
    assert!(api::plugin_settings(&store, db.host(), SLEEP)
        .unwrap()
        .is_empty());

    // The old duration form is refused: the setting is a time now.
    assert_code(
        set(
            &mut store,
            SLEEP,
            "bedtime",
            FieldValue::Duration(22 * 3600),
        ),
        ErrorCode::Invalid,
    );
    set(&mut store, SLEEP, "bedtime", FieldValue::Time(22 * 60)).unwrap();
    assert_eq!(
        api::plugin_settings(&store, db.host(), SLEEP).unwrap(),
        [Field::new("bedtime", FieldValue::Time(22 * 60))]
    );
    assert_code(
        api::plugin_settings(&store, db.host(), "nope"),
        ErrorCode::NotFound,
    );
}

#[test]
fn api_plugins_settings_change_replans_that_plugin() {
    let (db, _) = ready();
    let before = first_night(&db);
    assert_eq!(db.host().next_due_ms(), None);
    {
        let mut store = db.lock_store();
        api::set_plugin_setting(
            &mut store,
            db.host(),
            db.clock(),
            SLEEP,
            "bedtime",
            FieldValue::Time(21 * 60),
        )
        .unwrap();
    }
    let update = flush(&db);
    assert!(update.planned.contains(&SLEEP.to_owned()));
    let after = proposals(&db)
        .into_iter()
        .find(|p| p.key == before.key)
        .unwrap();
    assert_ne!(after.planned, before.planned);
    assert_eq!(update.proposals.updated.len(), proposals(&db).len());
}

/// Rows for the presets setting: `(name, before minutes, after minutes)`.
fn preset_rows(list: &[(&str, u32, u32)]) -> FieldValue {
    let side = |label: &str, minutes: u32| {
        (minutes > 0).then(|| CellValue::Segments(vec![Segment::new(label, minutes)]))
    };
    FieldValue::Rows(
        list.iter()
            .map(|(name, before, after)| {
                let mut row = Row::new().cell("name", CellValue::Text((*name).into()));
                if let Some(cell) = side("Prep", *before) {
                    row = row.cell("before", cell);
                }
                if let Some(cell) = side("Wind down", *after) {
                    row = row.cell("after", cell);
                }
                row
            })
            .collect(),
    )
}

fn set_presets(db: &Db, value: FieldValue) -> Result<(), api::ApiError> {
    api::set_plugin_setting(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        OVERHEAD,
        "presets",
        value,
    )
}

#[test]
fn api_plugins_presets_text_and_malformed_rows_are_rejected() {
    let db = db();
    // The legacy text no longer fits the setting's kind.
    for text in ["not json", r#"[{"name": "gym"}]"#, ""] {
        let err = set_presets(&db, FieldValue::Text(text.into())).unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid, "{text:?}: {err:?}");
    }
    // A row without its required name; a cell that is not a name.
    let nameless = FieldValue::Rows(vec![
        Row::new().cell("before", CellValue::Segments(vec![Segment::new("Prep", 5)]))
    ]);
    assert_eq!(
        set_presets(&db, nameless).unwrap_err().code,
        ErrorCode::Invalid
    );
    let day_long_segment = FieldValue::Rows(vec![Row::new()
        .cell("name", CellValue::Text("gym".into()))
        .cell(
            "after",
            CellValue::Segments(vec![Segment::new("Long", 5000)]),
        )]);
    assert_eq!(
        set_presets(&db, day_long_segment).unwrap_err().code,
        ErrorCode::Invalid
    );
    assert!(api::plugin_settings(&db.lock_store(), db.host(), OVERHEAD)
        .unwrap()
        .is_empty());
}

#[test]
fn api_plugins_presets_valid_rows_are_stored() {
    let db = db();
    let value = preset_rows(&[("gym", 10, 20), ("walk", 0, 15)]);
    set_presets(&db, value.clone()).unwrap();
    assert_eq!(
        api::plugin_settings(&db.lock_store(), db.host(), OVERHEAD).unwrap(),
        [Field::new("presets", value)]
    );
    // No presets at all is fine too.
    set_presets(&db, FieldValue::Rows(vec![])).unwrap();
}

#[test]
fn api_plugins_presets_unique_name_refused() {
    let db = db();
    // The same name twice is the host's `unique` check.
    let exact = set_presets(&db, preset_rows(&[("gym", 10, 0), ("gym", 5, 0)])).unwrap_err();
    assert_eq!(exact.code, ErrorCode::Invalid, "{exact:?}");
    // The host's row check says it ("Already used in another row."); the plugin's
    // validator words its problems differently and never saw this value.
    assert_eq!(exact.problems.len(), 1, "{exact:?}");
    assert_eq!(
        (exact.problems[0].row, exact.problems[0].column.as_deref()),
        (Some(1), Some("name"))
    );
    assert_eq!(exact.problems[0].message, "Already used in another row.");

    // Names that differ only in case, or by spaces, are the plugin's.
    let cased = set_presets(
        &db,
        preset_rows(&[("gym", 10, 0), ("walk", 5, 0), ("GYM", 5, 0)]),
    )
    .unwrap_err();
    assert_eq!(cased.code, ErrorCode::Invalid, "{cased:?}");
    let problems = &cased.problems;
    assert_eq!(problems.len(), 1, "{cased:?}");
    assert_eq!(
        (problems[0].row, problems[0].column.as_deref()),
        (Some(2), Some("name"))
    );
    assert!(problems[0].message.contains("already"), "{problems:?}");

    for bad in [" ", " gym"] {
        let err = set_presets(&db, preset_rows(&[(bad, 10, 0)])).unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid, "{bad:?}: {err:?}");
    }
    assert!(api::plugin_settings(&db.lock_store(), db.host(), OVERHEAD)
        .unwrap()
        .is_empty());
    // Distinct names are accepted.
    set_presets(&db, preset_rows(&[("gym", 10, 0), ("gym bag", 5, 0)])).unwrap();
}

#[test]
fn api_plugins_presets_rule_applies_only_to_the_overhead_setting() {
    // A time setting of sleep is checked by its kind, not by the presets rule.
    let db = db();
    let mut store = db.lock_store();
    let err = api::set_plugin_setting(
        &mut store,
        db.host(),
        db.clock(),
        SLEEP,
        "bedtime",
        FieldValue::Text("not json".into()),
    )
    .unwrap_err();
    assert!(!err.message.contains("presets"), "{err:?}");
}

// --- occupancy and warnings --------------------------------------------------------

#[test]
fn api_plugins_occupancy_includes_the_before_and_after_attachments() {
    let db = db();
    let gym = {
        let mut store = db.lock_store();
        let id = api::create_item(&mut store, event("Gym", "2026-10-12", 540, 60)).unwrap();
        for (key, list) in [
            ("before", segments(&[("Pack bag", 10), ("Commute", 20)])),
            ("after", segments(&[("Shower", 15)])),
        ] {
            api::set_plugin_field(
                &mut store,
                db.host(),
                db.clock(),
                &FieldSlotDto {
                    item_id: id.to_owned(),
                    date: None,
                    plugin: OVERHEAD.into(),
                    key: key.into(),
                    phase: "plan".into(),
                },
                list,
            )
            .unwrap();
        }
        id
    };
    api::set_visible_window(db.host(), db.clock(), "2026-10-11", "2026-10-17").unwrap();
    let update = flush(&db);

    let occupancy = update.occupancy.expect("the window was read");
    assert_eq!(
        (occupancy.from.to_string(), occupancy.to.to_string()),
        ("2026-10-11".into(), "2026-10-17".into())
    );
    let item = occupancy
        .items
        .iter()
        .find(|i| i.item.item_id.as_deref() == Some(gym.as_str()))
        .expect("the gym");
    assert_eq!(item.date.to_string(), "2026-10-12");
    assert_eq!((item.occupied.start, item.occupied.end), (510, 615));
    assert_eq!((item.planned.start, item.planned.end), (540, 600));
    let got: Vec<(&str, &str, &str, i32, i32, bool)> = item
        .attachments
        .iter()
        .map(|a| {
            (
                a.plugin.as_str(),
                a.extension.as_str(),
                a.label.as_str(),
                a.span.start,
                a.span.end,
                a.stale,
            )
        })
        .collect();
    let steps = "core-overhead/steps";
    assert_eq!(
        got,
        [
            (OVERHEAD, steps, "Pack bag", 510, 520, false),
            (OVERHEAD, steps, "Commute", 520, 540, false),
            (OVERHEAD, steps, "Shower", 600, 615, false),
        ]
    );
    // An item without overhead occupies its plan.
    assert!(occupancy
        .items
        .iter()
        .filter(|i| i.item.proposal.is_some())
        .all(|i| i.attachments.is_empty()));
}

#[test]
fn api_plugins_occupancy_follows_the_visible_window_and_state_keeps_the_last_one() {
    let db = db();
    let id = api::create_item(&mut db.lock_store(), event("Far", "2026-11-20", 540, 60)).unwrap();
    let has = |o: &diurna_api::dto::OccupancyDto| {
        o.items
            .iter()
            .any(|i| i.item.item_id.as_deref() == Some(id.as_str()))
    };

    // No window shown yet: the plugins plan, nothing is checked, and the
    // event carries no occupancy (null: keep what you have).
    let none = flush(&db);
    assert!(none.occupancy.is_none());
    assert!(api::plugin_state(db.host()).occupancy.is_none());

    api::set_visible_window(db.host(), db.clock(), "2026-10-11", "2026-10-17").unwrap();
    assert!(!has(flush(&db).occupancy.as_ref().unwrap()));

    api::set_visible_window(db.host(), db.clock(), "2026-11-16", "2026-11-22").unwrap();
    assert!(has(flush(&db).occupancy.as_ref().unwrap()));

    // A settings change re-checks too, so it reads the window again, and the
    // state holds the window of the last run that read one.
    api::set_plugin_setting(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        SLEEP,
        "target",
        FieldValue::Duration(8 * 3600),
    )
    .unwrap();
    assert!(flush(&db).occupancy.is_some());
    let state = api::plugin_state(db.host()).occupancy.unwrap();
    assert!(has(&state));
    assert_eq!(state.from.to_string(), "2026-11-16");
}

#[test]
fn api_plugins_warnings_reach_the_event() {
    let db = db();
    // An event in the middle of tonight's planned sleep.
    api::create_item(
        &mut db.lock_store(),
        event("Late meeting", "2026-10-11", 1400, 60),
    )
    .unwrap();
    api::set_visible_window(db.host(), db.clock(), "2026-10-11", "2026-10-17").unwrap();
    let update = flush(&db);
    assert!(
        update
            .warnings
            .iter()
            .any(|w| w.plugin == SLEEP && w.message.contains("sleep")),
        "{:?}",
        update.warnings
    );
    assert!(update.checked.contains(&SLEEP.to_owned()));
}

// --- the driver ------------------------------------------------------------------

#[test]
fn api_plugins_driver_recomputes_when_due_and_reports() {
    // Real clock: the debounce needs time to pass.
    let db = Db::new(store(), Box::new(SystemClock)).unwrap();
    api::set_visible_window(db.host(), db.clock(), "2026-10-11", "2026-10-17").unwrap();
    let (tx, rx) = mpsc::channel();
    let driver = db.start_driver(move |report| {
        let _ = tx.send(report);
    });

    let first = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("a recompute within the debounce")
        .expect("it succeeded");
    assert!(first.result.planned.contains(&SLEEP.to_owned()));
    assert!(!db.host().proposals().is_empty());

    // A change wakes the driver again.
    db.changing(|_, _, touch| {
        touch.types(["core/event"]);
        Ok(())
    })
    .unwrap();
    let second = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("a recompute after the change")
        .expect("it succeeded");
    assert!(second.result.checked.contains(&SLEEP.to_owned()));
    drop(driver);
}

// --- revisions, actuals, ids, definitions -------------------------------------------

#[test]
fn api_plugins_revision_increases_with_recomputes_and_accepts() {
    let (db, update) = ready();
    let after_ready = api::plugin_state(db.host()).revision;
    assert!(update.revision >= 1 && after_ready >= update.revision);

    let night = first_night(&db);
    let accepted = api::accept_proposal(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        &night.plugin,
        &night.key,
        None,
    )
    .unwrap();
    assert!(accepted.revision > after_ready);
    assert_eq!(api::plugin_state(db.host()).revision, accepted.revision);

    // The next recompute is newer than the accept, so an event computed
    // before it (older revision) can be told apart from this one.
    let next = flush(&db);
    assert!(next.revision > accepted.revision);

    let other = proposals(&db).remove(0);
    let dismissed = api::dismiss_proposal(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        &other.plugin,
        &other.key,
    )
    .unwrap();
    assert!(dismissed.revision > next.revision);
}

#[test]
fn api_plugins_accept_logs_the_actual_in_the_same_undo_step() {
    use diurna_core::Span;
    let (db, _) = ready();
    let night = first_night(&db);
    let actual = Span::new(1400, 1850);
    // An empty actual is refused and nothing is accepted.
    let err = api::accept_proposal(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        &night.plugin,
        &night.key,
        Some(Span::new(600, 600)),
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::Invalid);
    assert!(proposals(&db).iter().any(|p| p.key == night.key));

    let accepted = api::accept_proposal(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        &night.plugin,
        &night.key,
        Some(actual),
    )
    .unwrap();
    let day = night.date.to_string();
    assert_eq!(
        api::get_actual(&db.lock_store(), &accepted.item_id, &day).unwrap(),
        Some(actual)
    );

    // One undo takes the item and its actual away.
    api::undo(&mut db.lock_store()).unwrap();
    assert_eq!(
        api::get_actual(&db.lock_store(), &accepted.item_id, &day).unwrap(),
        None
    );
    assert_eq!(
        api::get_item(&db.lock_store(), &accepted.item_id).unwrap(),
        None
    );
}

#[test]
fn api_plugins_edit_can_log_an_actual_too() {
    use diurna_core::Span;
    let (db, _) = ready();
    let night = first_night(&db);
    let accepted = api::edit_proposal(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        &night.plugin,
        &night.key,
        ItemEditDto {
            title: Some("Late".into()),
            ..ItemEditDto::default()
        },
        Some(Span::new(1400, 1850)),
    )
    .unwrap();
    let day = night.date.to_string();
    assert_eq!(
        api::get_actual(&db.lock_store(), &accepted.item_id, &day).unwrap(),
        Some(Span::new(1400, 1850))
    );
}

#[test]
fn api_plugins_ids_are_split_for_the_frontend() {
    let db = db();
    let series_id = api::create_item(
        &mut db.lock_store(),
        series("Standup", "2026-10-12", diurna_core::Rule::Daily, None),
    )
    .unwrap();
    api::set_visible_window(db.host(), db.clock(), "2026-10-11", "2026-10-17").unwrap();
    let occupancy = flush(&db).occupancy.unwrap();

    let occurrence = occupancy
        .items
        .iter()
        .find(|i| i.item.occurrence_date.is_some())
        .expect("a series occurrence");
    assert_eq!(occurrence.item.item_id.as_deref(), Some(series_id.as_str()));
    assert_eq!(
        occurrence.item.context_id,
        format!("{series_id}@{}", occurrence.date)
    );
    assert_eq!(occurrence.item.proposal, None);

    let night = occupancy
        .items
        .iter()
        .find(|i| i.item.proposal.is_some())
        .expect("a standing proposal");
    assert_eq!(night.item.item_id, None);
    let reference = night.item.proposal.as_ref().unwrap();
    let proposal = proposals(&db)
        .into_iter()
        .find(|p| p.plugin == reference.plugin && p.key == reference.key)
        .expect("the proposal it stands for");
    assert_eq!(proposal.context_id, night.item.context_id);

    // The same split on the wire, flattened.
    let json = serde_json::to_value(night).unwrap();
    assert_eq!(json["proposal"]["plugin"], "core-sleep");
    assert!(json["item_id"].is_null() && json["context_id"].is_string());
}

#[test]
fn api_plugins_list_carries_the_field_definitions() {
    use diurna_sdk::{FieldKind, Phase};
    let db = db();
    let plugins = api::list_plugins(db.host());
    let sleep = &plugins[1];
    let bedtime = sleep
        .provides
        .settings
        .iter()
        .find(|d| d.key == "bedtime")
        .unwrap();
    assert_eq!(bedtime.kind, FieldKind::Time);
    assert_eq!(bedtime.default, Some(FieldValue::Time(1380)));

    let night = &sleep.provides.item_types[0];
    let quality = night.fields.iter().find(|d| d.key == "quality").unwrap();
    assert!(matches!(&quality.kind, FieldKind::Choice(o) if o == &["poor", "ok", "good"]));
    assert_eq!(quality.phase, Phase::Actual);

    let steps = &plugins[2].provides.extensions[0];
    let before = steps.fields.iter().find(|d| d.key == "before").unwrap();
    assert_eq!(before.kind, FieldKind::Segments);
    assert_eq!(before.label, "Before");

    let json = serde_json::to_value(quality).unwrap();
    assert_eq!(
        json["kind"],
        serde_json::json!({"choice": ["poor", "ok", "good"]})
    );
    assert_eq!(json["phase"], "actual");
}

#[test]
fn api_plugins_update_carries_the_merged_stale_list() {
    use diurna_api::plugin_host::Recomputed;
    use diurna_host::{RecomputeResult, StalePlugin};
    use diurna_sdk::Hook;
    let db = db();
    // A run that did only part of the work, after a failed check: the host
    // hands over the merged list, and the DTO sends exactly that (not the
    // run's own, empty one).
    let done = Recomputed {
        result: RecomputeResult::default(),
        revision: 7,
        stale: vec![StalePlugin {
            plugin: "x".into(),
            hooks: vec![Hook::Check],
            error: Some("boom".into()),
        }],
    };
    let update = api::plugins_update(db.host(), done);
    assert_eq!(update.revision, 7);
    assert_eq!(update.stale.len(), 1);
    assert_eq!(update.stale[0].plugin, "x");
    assert_eq!(update.stale[0].hooks, [StaleHookDto::Check]);
    assert!(update.planned.is_empty());
}

/// The store as a [`CalendarSource`], except that its first read of
/// occurrences fails the way `failure` says.
struct FailsOnce<'a> {
    store: &'a Store,
    failure: Failure,
    armed: AtomicBool,
}

#[derive(Clone, Copy)]
enum Failure {
    Error,
    Panic,
}

#[derive(Debug, thiserror::Error)]
#[error("disk on fire")]
struct Fire;

impl<'a> FailsOnce<'a> {
    fn new(store: &'a Store, failure: Failure) -> Self {
        FailsOnce {
            store,
            failure,
            armed: AtomicBool::new(true),
        }
    }
}

impl CalendarSource for FailsOnce<'_> {
    fn occurrences(&self, from: Date, to: Date) -> Result<Vec<CalendarEntry>, CalendarError> {
        if self.armed.swap(false, SeqCst) {
            match self.failure {
                Failure::Error => return Err(CalendarError::new(Fire)),
                Failure::Panic => panic!("host code went wrong"),
            }
        }
        CalendarSource::occurrences(self.store, from, to)
    }
    fn fields(&self, r: &[(&str, Date)]) -> Result<Vec<Vec<PluginData>>, CalendarError> {
        CalendarSource::fields(self.store, r)
    }
    fn settings(&self, p: &str) -> Result<Vec<Field>, CalendarError> {
        CalendarSource::settings(self.store, p)
    }
    fn dismissed(&self, p: &str) -> Result<HashSet<String>, CalendarError> {
        CalendarSource::dismissed(self.store, p)
    }
    fn dismissed_since(
        &self,
        p: &str,
        since_ms: u64,
        limit: usize,
    ) -> Result<Vec<String>, CalendarError> {
        CalendarSource::dismissed_since(self.store, p, since_ms, limit)
    }
    fn accepted_sources(&self, k: &[&str]) -> Result<HashSet<(String, String)>, CalendarError> {
        CalendarSource::accepted_sources(self.store, k)
    }
    fn collection_entries(
        &self,
        id: &str,
        cap: usize,
    ) -> Result<(Vec<Entry>, bool), CalendarError> {
        CalendarSource::collection_entries(self.store, id, cap)
    }
    fn entry_exists(&self, id: &str, key: &str) -> Result<bool, CalendarError> {
        CalendarSource::entry_exists(self.store, id, key)
    }
}

/// Runs a recompute that fails once with `failure`, then again, and checks
/// the batch was requeued and nothing committed in between.
fn failing_run_requeues_the_batch(failure: Failure, message: &str) {
    let db = db();
    api::set_visible_window(db.host(), db.clock(), "2026-10-11", "2026-10-17").unwrap();
    let store = db.lock_store();
    let source = FailsOnce::new(&store, failure);

    let err = db
        .host()
        .run_pending(&source, db.clock(), true)
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::Internal);
    assert!(err.message.contains(message), "{err:?}");
    assert!(db.host().next_due_ms().is_some(), "the batch is back");
    assert!(db.host().proposals().is_empty(), "nothing was committed");

    let done = db
        .host()
        .run_pending(&source, db.clock(), true)
        .unwrap()
        .expect("the retried batch runs");
    assert!(done.result.planned.contains(&SLEEP.to_owned()));
}

#[test]
fn api_plugins_recompute_error_requeues_the_batch() {
    failing_run_requeues_the_batch(Failure::Error, "recompute failed");
}

#[test]
fn api_plugins_recompute_panic_requeues_the_batch() {
    failing_run_requeues_the_batch(Failure::Panic, "panicked");
}

/// What the app writes to its log file for failed recomputes (D86): each
/// failure with its count and the wait before the next try, and one line, on
/// the first success after failures.
#[test]
fn api_plugins_recompute_failures_and_the_recovery_go_to_the_log_file() {
    use diurna_api::app_log::{AppLog, RecomputeLog};
    use diurna_api::plugin_host::now_ms;

    let dir = tempfile::tempdir().unwrap();
    let log = AppLog::new(dir.path());
    let mut recompute_log = RecomputeLog::new(log.clone());
    let db = db();
    api::set_visible_window(db.host(), db.clock(), "2026-10-11", "2026-10-17").unwrap();
    let store = db.lock_store();
    let lines = || {
        std::fs::read_to_string(log.path())
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };

    for _ in 0..3 {
        let source = FailsOnce::new(&store, Failure::Error);
        let report = db
            .host()
            .run_pending(&source, db.clock(), true)
            .map(|done| done.expect("the batch ran"));
        assert!(report.is_err());
        recompute_log.record(db.host(), db.clock(), &report);
    }
    let failed = lines();
    assert_eq!(failed.len(), 3, "{failed:?}");
    // The wait doubles from 500 ms; the fixed clock makes it exact.
    for (line, wait) in failed.iter().zip(["500 ms", "1 s", "2 s"]) {
        assert!(line.contains(" WARN "), "{line}");
        assert!(line.contains("plugin recompute failed"), "{line}");
        assert!(line.contains(&format!("next try in {wait}")), "{line}");
        assert!(line.contains("calendar read failed"), "{line}");
    }
    for (n, line) in failed.iter().enumerate() {
        assert!(line.contains(&format!("({} in a row", n + 1)), "{line}");
    }

    // The first success after the failures says so, once.
    let report = db
        .host()
        .run_pending(&*store, db.clock(), true)
        .map(|done| done.expect("the batch ran"));
    assert!(report.is_ok());
    recompute_log.record(db.host(), db.clock(), &report);
    let recovered = lines();
    assert_eq!(recovered.len(), 4, "{recovered:?}");
    assert!(recovered[3].contains(" INFO "), "{}", recovered[3]);
    assert!(
        recovered[3].ends_with("plugin recompute works again after 3 failures"),
        "{}",
        recovered[3]
    );

    // Later successes say nothing.
    db.host().mark_all(now_ms(db.clock()));
    let report = db
        .host()
        .run_pending(&*store, db.clock(), true)
        .map(|done| done.expect("the batch ran"));
    assert!(report.is_ok());
    recompute_log.record(db.host(), db.clock(), &report);
    assert_eq!(lines().len(), 4);
}

// --- wire format ---------------------------------------------------------------

#[test]
fn api_plugins_field_values_are_tagged_by_kind_on_the_wire() {
    use serde_json::json;
    let cases = [
        (json!({ "flag": true }), FieldValue::Flag(true)),
        (
            json!({ "day": "2026-10-20" }),
            FieldValue::Day(Date::new(2026, 10, 20).unwrap()),
        ),
        (
            json!({ "text": "Budget" }),
            FieldValue::Text("Budget".into()),
        ),
        (
            json!({ "choice": "easy" }),
            FieldValue::Choice("easy".into()),
        ),
        (json!({ "number": 6.5 }), FieldValue::Number(6.5)),
        (json!({ "duration": 340 }), FieldValue::Duration(340)),
    ];
    for (wire, value) in cases {
        let decoded: FieldValue = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(decoded, value, "{wire}");
        assert_eq!(serde_json::to_value(&value).unwrap(), wire, "{wire}");
    }
}
