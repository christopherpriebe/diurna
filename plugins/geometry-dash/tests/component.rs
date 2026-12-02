//! Builds the Geometry Dash plugin for `wasm32-wasip2` and checks the output
//! is a component of the `diurna:plugin` world whose imports stay within the
//! allowlist (`diurna_sdk::ALLOWED_IMPORTS`, DECISIONS D36), that it speaks
//! contract 0.2.0 and that the hooks it declares are the ones it implements.
//!
//! Needs the target (`rustup target add wasm32-wasip2`); the test fails with
//! that hint when it is missing, unless `DIURNA_SKIP_WASM=1` is set.

use diurna_geometry_dash_plugin::GeometryDash;
use std::sync::Arc;

use diurna_host::{Contract, LogBuffer, PluginRuntime, WasmEngine, WasmRuntime};
use diurna_sdk::prelude::*;

/// The built component, or `None` when the target is skipped.
fn component() -> Option<Vec<u8>> {
    diurna_wasm_build::build_plugin("geometry-dash", "diurna_geometry_dash_plugin.wasm")
}

#[test]
fn gd_builds_as_a_component_of_the_plugin_world() {
    if let Some(component) = component() {
        diurna_wasm_build::assert_plugin_world(&component);
    }
}

#[test]
fn gd_component_exports_0_2_0_and_round_trips_its_declared_hooks() {
    let Some(bytes) = component() else { return };
    let engine = WasmEngine::new().expect("engine");
    let inspection = WasmRuntime::inspect(&engine, &bytes).expect("the component loads");
    assert_eq!(inspection.contract, Contract::V0_2);
    assert_eq!(inspection.contract_version, "0.2.0");
    // The manifest declares exactly the SDK trait's HOOKS, and each of them
    // is an exported interface (the host refuses the component otherwise).
    assert_eq!(inspection.info.hooks, GeometryDash::HOOKS);
    for interface in ["planner", "rules", "stats", "validator", "commands"] {
        let export = format!("diurna:plugin/{interface}@0.2.0");
        assert!(inspection.exports.contains(&export), "{export}");
    }

    // The hooks it declares do something: `validate` and the command answer
    // from the component itself.
    let runtime = WasmRuntime::load(&engine, &bytes, Arc::new(LogBuffer::default()))
        .expect("the component loads");
    let owner = Owner::ItemType("geometry-dash/practice".into());
    let backwards = Row::new()
        .cell("level", CellValue::Ref("b".into()))
        .cell("start", CellValue::Number(60.0))
        .cell("end", CellValue::Number(40.0));
    let problems = runtime
        .validate(
            &owner,
            &Field::new("runs", FieldValue::Rows(vec![backwards])),
        )
        .expect("validate");
    assert_eq!(problems.len(), 1, "{problems:?}");

    // The `set_current_level` command answers from the component.
    let today = Date::new(2026, 10, 19).expect("date");
    let mut session = Item::new(
        "a",
        "geometry-dash/practice",
        "Practice",
        today.add_days(-3).expect("date"),
        Span::new(1020, 1065),
    );
    session.data.push(PluginData {
        plugin: "geometry-dash".into(),
        plan: vec![],
        actual: vec![Field::new(
            "runs",
            FieldValue::Rows(vec![Row::new()
                .cell("level", CellValue::Ref("b".into()))
                .cell("start", CellValue::Number(0.0))
                .cell("end", CellValue::Number(52.0))]),
        )],
    });
    let mut ctx = Context::new(today, 480, today, vec![session.clone()], vec![]);
    ctx.collections.push(Collection {
        id: "geometry-dash/levels".into(),
        entries: vec![Entry {
            key: "b".into(),
            fields: vec![Field::new("name", FieldValue::Text("Bloodbath".into()))],
        }],
        complete: true,
    });
    let inv = Invocation {
        command: "set_current_level".into(),
        item: Some(session),
        day: None,
        ctx,
    };
    let prepared = runtime.prepare(&inv).expect("prepare").expect("a command");
    assert_eq!(
        prepared.edits,
        [Edit::SetSetting(Field::new(
            "current_level",
            FieldValue::Ref("b".into())
        ))]
    );
}

#[test]
fn geometry_dash_hooks_match_the_methods_it_implements() {
    diurna_sdk::testing::assert_hooks_match::<GeometryDash>();
}
