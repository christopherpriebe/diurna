//! Builds the climbing plugin for `wasm32-wasip2` and checks the output is a
//! component of the `diurna:plugin` world whose imports stay within the
//! allowlist (`diurna_sdk::ALLOWED_IMPORTS`, DECISIONS D36), that it speaks
//! contract 0.2.0 and that the hooks it declares are the ones it implements.
//!
//! Needs the target (`rustup target add wasm32-wasip2`); the test fails with
//! that hint when it is missing, unless `DIURNA_SKIP_WASM=1` is set.

use std::sync::Arc;

use diurna_climbing_plugin::Climbing;
use diurna_host::{Contract, LogBuffer, PluginRuntime, WasmEngine, WasmRuntime};
use diurna_sdk::prelude::*;

/// The built component, or `None` when the target is skipped.
fn component() -> Option<Vec<u8>> {
    diurna_wasm_build::build_plugin("climbing", "diurna_climbing_plugin.wasm")
}

#[test]
fn climbing_builds_as_a_component_of_the_plugin_world() {
    if let Some(component) = component() {
        diurna_wasm_build::assert_plugin_world(&component);
    }
}

#[test]
fn climbing_component_exports_0_2_0_and_round_trips_its_declared_hooks() {
    let Some(bytes) = component() else { return };
    let engine = WasmEngine::new().expect("engine");
    let inspection = WasmRuntime::inspect(&engine, &bytes).expect("the component loads");
    assert_eq!(inspection.contract, Contract::V0_2);
    assert_eq!(inspection.contract_version, "0.2.0");
    assert_eq!(inspection.info.hooks, Climbing::HOOKS);
    for interface in ["rules", "stats", "validator"] {
        let export = format!("diurna:plugin/{interface}@0.2.0");
        assert!(inspection.exports.contains(&export), "{export}");
    }

    // The hooks it declares do something.
    let runtime =
        WasmRuntime::load(&engine, &bytes, Arc::new(LogBuffer::default())).expect("loads");
    let owner = Owner::ItemType("climbing/session".into());
    let bad = Row::new()
        .cell("grade", CellValue::Text("V99".into()))
        .cell("status", CellValue::Choice("sent".into()));
    let problems = runtime
        .validate(&owner, &Field::new("climbs", FieldValue::Rows(vec![bad])))
        .expect("validate");
    assert_eq!(problems.len(), 1, "{problems:?}");
}

#[test]
fn climbing_hooks_match_the_methods_it_implements() {
    diurna_sdk::testing::assert_hooks_match::<Climbing>();
}
