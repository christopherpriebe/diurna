//! The running plugin twice: as the component built from the tree (contract
//! 0.2) in a [`WasmRuntime`] and as an rlib in a [`NativeRuntime`], shared by
//! all the tests of the binary because compiling the component takes seconds
//! in a debug build.

use std::sync::OnceLock;

use diurna_host::{CallLimits, LogBuffer, NativeRuntime, WasmEngine, WasmRuntime};
use diurna_running_plugin::Running;

/// The bytes of the running component built from the tree (contract 0.2), or
/// `None` without the `wasm32-wasip2` target and `DIURNA_SKIP_WASM=1`.
fn component() -> Option<&'static [u8]> {
    diurna_wasm_build::build_plugin_cached("running", "diurna_running_plugin.wasm")
}

/// The running plugin as a WASM runtime and natively.
pub struct Pair {
    pub wasm: WasmRuntime,
    pub native: NativeRuntime<Running>,
}

/// The pair for the component `bytes` with the WASM side under `limits`.
fn pair_of(bytes: &[u8], limits: CallLimits) -> Pair {
    let engine = WasmEngine::with_limits(limits).expect("engine");
    Pair {
        wasm: WasmRuntime::with_log_buffer(&engine, bytes, &LogBuffer::default())
            .expect("the component loads"),
        native: NativeRuntime::<Running>::with_log_buffer(&LogBuffer::default())
            .expect("native runtime"),
    }
}

/// The pair under the default limits, from the component built from the
/// tree, shared by the tests: compiling the component takes seconds in a
/// debug build. Calls are serialised inside the runtime, so the times in the
/// reports can include waiting for another test; run with `--test-threads=1`
/// for clean ones. `None` without the `wasm32-wasip2` target and
/// `DIURNA_SKIP_WASM=1`.
pub fn pair() -> Option<&'static Pair> {
    static PAIR: OnceLock<Option<Pair>> = OnceLock::new();
    PAIR.get_or_init(|| Some(pair_of(component()?, CallLimits::default())))
        .as_ref()
}

/// The pair with the WASM side under `limits`, for the limit and fuel tests,
/// which need their own engine. `None` without the `wasm32-wasip2` target and
/// `DIURNA_SKIP_WASM=1`.
pub fn pair_with(limits: CallLimits) -> Option<Pair> {
    Some(pair_of(component()?, limits))
}
