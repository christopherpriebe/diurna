//! Builds the sample for `wasm32-wasip2` and checks the output is a component
//! of the `diurna:plugin` world whose imports stay within the allowlist
//! (`diurna_sdk::ALLOWED_IMPORTS`, DECISIONS D36).
//!
//! Needs the target (`rustup target add wasm32-wasip2`); the test fails with
//! that hint when it is missing, unless `DIURNA_SKIP_WASM=1` is set.

#[test]
fn sample_builds_as_a_component_of_the_plugin_world() {
    if let Some(component) = diurna_wasm_build::build_plugin("sample", "diurna_sample_plugin.wasm")
    {
        diurna_wasm_build::assert_plugin_world(&component);
    }
}

#[test]
fn sample_hooks_match_the_methods_it_implements() {
    diurna_sdk::testing::assert_hooks_match::<diurna_sample_plugin::Sample>();
}

#[test]
fn sample_component_runs_the_upgrade_hook_and_the_host_accepts_the_answer() {
    use std::sync::Arc;

    use diurna_host::{LogBuffer, PluginRuntime, WasmEngine, WasmRuntime};
    use diurna_sdk::prelude::*;

    let Some(bytes) = diurna_wasm_build::build_plugin("sample", "diurna_sample_plugin.wasm") else {
        return;
    };
    let engine = WasmEngine::new().expect("engine");
    let runtime =
        WasmRuntime::load(&engine, &bytes, Arc::new(LogBuffer::default())).expect("loads");
    let stored = [Stored {
        owner: Owner::Setting,
        key: "max_minutes".into(),
        value: FieldValue::Duration(90 * 60),
    }];
    let mut answers = runtime.upgrade(&stored).expect("upgrade");
    assert_eq!(answers, [Some(FieldValue::Number(90.0))]);
    let info = diurna_sample_plugin::Sample::manifest();
    let dropped = diurna_host::validate::upgraded(&info, &stored, &mut answers).expect("valid");
    assert!(dropped.is_empty(), "{dropped:?}");
}
