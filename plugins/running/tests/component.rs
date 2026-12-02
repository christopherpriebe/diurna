//! Builds the running plugin for `wasm32-wasip2` and checks the output is a
//! component of the `diurna:plugin` world whose imports stay within the
//! allowlist (`diurna_sdk::ALLOWED_IMPORTS`, DECISIONS D36), that it speaks
//! contract 0.2.0 and that the hooks it declares are the ones it implements.
//!
//! Needs the target (`rustup target add wasm32-wasip2`); the test fails with
//! that hint when it is missing, unless `DIURNA_SKIP_WASM=1` is set.

use diurna_host::{Contract, WasmEngine, WasmRuntime};
use diurna_running_plugin::Running;
use diurna_sdk::Plugin;

/// The built component, or `None` when the target is skipped.
fn component() -> Option<Vec<u8>> {
    diurna_wasm_build::build_plugin("running", "diurna_running_plugin.wasm")
}

#[test]
fn running_builds_as_a_component_of_the_plugin_world() {
    if let Some(component) = component() {
        diurna_wasm_build::assert_plugin_world(&component);
    }
}

#[test]
fn running_component_exports_0_2_0_and_round_trips_its_declared_hooks() {
    let Some(bytes) = component() else { return };
    let engine = WasmEngine::new().expect("engine");
    let inspection = WasmRuntime::inspect(&engine, &bytes).expect("the component loads");
    assert_eq!(inspection.contract, Contract::V0_2);
    assert_eq!(inspection.contract_version, "0.2.0");
    // Timing, plan, check and summarize: the four hooks it implements, each an
    // exported interface. It has no validator or upgrade.
    assert_eq!(inspection.info.hooks, Running::HOOKS);
    assert_eq!(inspection.info.hooks.len(), 4);
    for interface in ["extension", "planner", "rules", "stats"] {
        let export = format!("diurna:plugin/{interface}@0.2.0");
        assert!(inspection.exports.contains(&export), "{export}");
    }
}

#[test]
fn running_hooks_match_the_methods_it_implements() {
    diurna_sdk::testing::assert_hooks_match::<Running>();
}
