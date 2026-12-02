//! `WasmRuntime::inspect`: the checks of loading without a registered
//! runtime. It must accept and reject exactly what `WasmRuntime::load` does,
//! since `cargo xtask validate` is built on it.
//!
//! The sample is built for `wasm32-wasip2` (see `tests/wasm_runtime.rs` for
//! the target requirement); components written as text always run.

mod common;

use std::sync::Arc;

use diurna_host::{LogBuffer, WasmEngine, WasmLoadError, WasmRuntime};
use diurna_sdk::is_allowed_import;

fn engine() -> WasmEngine {
    WasmEngine::new().unwrap()
}

#[test]
fn wasm_inspect_reports_the_manifest_imports_and_exports_of_the_sample() {
    let Some(bytes) = diurna_wasm_build::build_plugin("sample", "diurna_sample_plugin.wasm") else {
        return;
    };
    let inspection = WasmRuntime::inspect(&engine(), &bytes).unwrap();
    assert_eq!(inspection.info.id, "sample");
    assert!(inspection
        .imports
        .iter()
        .any(|i| i.starts_with("diurna:plugin/host@0.2.")));
    assert!(inspection.imports.iter().all(|i| is_allowed_import(i)));
    for export in ["manifest", "extension", "planner", "rules", "stats"] {
        assert!(
            inspection
                .exports
                .iter()
                .any(|e| e.starts_with(&format!("diurna:plugin/{export}@0.2."))),
            "{export} missing from {:?}",
            inspection.exports
        );
    }
    // Loading agrees.
    let loaded = WasmRuntime::with_log_buffer(&engine(), &bytes, &LogBuffer::default()).unwrap();
    assert_eq!(diurna_host::PluginRuntime::info(&loaded), &inspection.info);
}

#[test]
fn wasm_inspect_rejects_what_load_rejects() {
    let cases = [
        r#"(component (import "wasi:filesystem/types@0.2.6" (instance)))"#,
        r#"(component (import "wasi:io/streams@0.3.0" (instance)))"#,
        "(component)",
        "not wasm",
    ];
    for wat in cases {
        let inspected = WasmRuntime::inspect(&engine(), wat.as_bytes()).err();
        let loaded =
            WasmRuntime::load(&engine(), wat.as_bytes(), Arc::new(LogBuffer::default())).err();
        assert!(inspected.is_some(), "{wat}");
        assert_eq!(inspected, loaded, "{wat}");
    }
    assert!(matches!(
        WasmRuntime::inspect(&engine(), b"not wasm"),
        Err(WasmLoadError::Compile(_))
    ));
}
