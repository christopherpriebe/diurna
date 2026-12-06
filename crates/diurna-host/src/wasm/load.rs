//! Loading a plugin component: the part of
//! [`WasmRuntime::load`](super::WasmRuntime::load) that runs before the first
//! hook call.
//!
//! [`prepare`] compiles a component and runs the static checks (imports,
//! contract). [`instantiate_raw`] makes a store with the resource limits and
//! instantiates into it, for the first instance and for every
//! re-instantiation after a trap. [`describe`] calls the component's
//! `describe` in a throwaway instance, whose stderr [`Collect`] keeps for the
//! error. The limits are explained in the [module above](super).

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, PoisonError};

use diurna_sdk::{is_allowed_import, Info};
use wasmtime::component::{Component, InstancePre};
use wasmtime::{Engine, Store};

use super::bindings::Indices;
use super::limits::{Budget, CallLimits};
use super::state::State;
use super::{cause, contract, Contract, Instance, WasmEngine, WasmLoadError};
use crate::logs::LogSink;
use crate::Level;

/// A wasmtime failure while linking or instantiating, with its whole chain
/// (`{e:#}`), since the context says what was being linked.
pub(super) fn instantiate_error(error: wasmtime::Error) -> WasmLoadError {
    WasmLoadError::Instantiate(format!("{error:#}"))
}

/// A compiled component that passed the static checks, ready to instantiate.
pub(super) struct PreparedComponent {
    pub(super) pre: InstancePre<State>,
    /// Where the interfaces of the component are looked up for this contract.
    pub(super) indices: Indices,
    /// The contract the component speaks and the version it exports.
    pub(super) detected: contract::Detected,
    /// Import names, all within the allowlist.
    pub(super) imports: Vec<String>,
    /// Export names of the component.
    pub(super) exports: Vec<String>,
}

/// Compiles `wasm`, checks its imports against the allowlist, tells which
/// contract it speaks from its exports and looks the exports of that contract
/// up: the part of loading before any code runs. (Whether the declared hooks
/// are exported is checked once `describe` has said which they are.)
pub(super) fn prepare(
    engine: &WasmEngine,
    wasm: &[u8],
) -> Result<PreparedComponent, WasmLoadError> {
    // The one place a component is compiled: `load` and `inspect` both come
    // through here, so `WasmEngine::compilations` cannot miss one.
    engine.compilations.fetch_add(1, Ordering::Relaxed);
    let component = Component::new(&engine.engine, wasm)
        .map_err(|e| WasmLoadError::Compile(format!("{e:#}")))?;
    let exports: Vec<String> = component
        .component_type()
        .exports(&engine.engine)
        .map(|(name, _)| name.to_owned())
        .collect();
    // A component of another contract version imports that version's host
    // interface, which the allowlist refuses; the version is what to report.
    // Any other `detect` error waits until after the import check, so a
    // component with no manifest and a disallowed import keeps reporting the
    // import.
    let detected = match contract::detect(&exports) {
        Err(e @ WasmLoadError::UnsupportedContract(_)) => return Err(e),
        other => other,
    };
    let imports = check_imports(&engine.engine, &component)?;
    let detected = detected?;
    let pre = engine
        .linker
        .instantiate_pre(&component)
        .map_err(instantiate_error)?;
    let indices = match detected.contract {
        Contract::V0_2 => Indices::new(&pre),
    }
    .map_err(instantiate_error)?;
    Ok(PreparedComponent {
        pre,
        indices,
        detected,
        imports,
        exports,
    })
}

/// Remembers what the `describe` instance said on stderr, for the error if
/// `describe` fails.
///
/// Only the line that carries the message is kept: the last `Warn` line other
/// than Rust's trailing `note: run with RUST_BACKTRACE=1 ...` hint, which
/// follows the panic message and says nothing about the failure.
#[derive(Default)]
pub(super) struct Collect(Mutex<Option<String>>);

/// Start of the line Rust prints after a panic message.
const BACKTRACE_HINT: &str = "note: run with `RUST_BACKTRACE=";

impl LogSink for Collect {
    fn log(&self, _plugin_id: &str, level: Level, message: &str) {
        if level == Level::Warn && !message.starts_with(BACKTRACE_HINT) {
            *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(message.to_owned());
        }
    }
}

impl Collect {
    /// The message line kept so far, if the plugin wrote any.
    fn message(&self) -> Option<String> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// Calls `describe` in a fresh instance and validates the manifest.
pub(super) fn describe(
    engine: &Engine,
    pre: &InstancePre<State>,
    indices: &Indices,
    limits: CallLimits,
    collected: &Arc<Collect>,
) -> Result<Info, WasmLoadError> {
    let mut instance = instantiate(
        engine,
        pre,
        indices,
        limits,
        Arc::from("?"),
        collected.clone(),
    )?;
    let info = instance
        .bound
        .describe(&mut instance.store)
        .map_err(|e| WasmLoadError::Describe(describe_failure(&e, collected.message())))?
        .map_err(|e| WasmLoadError::Describe(e.to_string()))?;
    info.validate()?;
    Ok(info)
}

/// The text of a failed `describe`: the trap, then the plugin's last stderr
/// message line.
fn describe_failure(error: &wasmtime::Error, stderr: Option<String>) -> String {
    match stderr {
        Some(line) => format!("{} ({line})", cause(error)),
        None => cause(error),
    }
}

/// Instantiates the component in a new store for plugin `plugin_id`.
///
/// The store is created here, so this is the one place that attaches the
/// resource limits, for the first instance and every re-instantiation after a
/// trap. Fuel and the deadline are armed with the [`Budget::Load`] budget for
/// the instantiation itself (a start function may run code) and, at load, the
/// `describe` call after it; a hook call arms its own [`Budget::Call`] budget
/// first.
pub(super) fn instantiate_raw(
    engine: &Engine,
    pre: &InstancePre<State>,
    indices: &Indices,
    limits: CallLimits,
    plugin_id: Arc<str>,
    sink: Arc<dyn LogSink>,
) -> wasmtime::Result<Instance> {
    let mut store = Store::new(engine, State::new(plugin_id, sink, &limits));
    store.limiter(State::limiter);
    limits.arm(&mut store, Budget::Load)?;
    let instance = pre.instantiate(&mut store)?;
    let bound = indices.load(&mut store, &instance)?;
    Ok(Instance { store, bound })
}

/// [`instantiate_raw`] with the error as text, for loading.
pub(super) fn instantiate(
    engine: &Engine,
    pre: &InstancePre<State>,
    indices: &Indices,
    limits: CallLimits,
    plugin_id: Arc<str>,
    sink: Arc<dyn LogSink>,
) -> Result<Instance, WasmLoadError> {
    instantiate_raw(engine, pre, indices, limits, plugin_id, sink).map_err(instantiate_error)
}

/// The component's import names, or an error if any is outside the allowlist.
fn check_imports(engine: &Engine, component: &Component) -> Result<Vec<String>, WasmLoadError> {
    let (allowed, denied): (Vec<String>, Vec<String>) = component
        .component_type()
        .imports(engine)
        .map(|(name, _)| name.to_owned())
        .partition(|name| is_allowed_import(name));
    if denied.is_empty() {
        Ok(allowed)
    } else {
        Err(WasmLoadError::DisallowedImports(denied))
    }
}

#[cfg(test)]
mod tests {
    use wasmtime::Trap;

    use super::*;

    #[test]
    fn wasm_describe_failure_keeps_the_trap_and_the_plugins_last_words() {
        let trap = wasmtime::Error::from(Trap::UnreachableCodeReached);
        let with_panic = describe_failure(&trap, Some("panicked: boom".into()));
        assert!(with_panic.contains("unreachable"), "{with_panic}");
        assert!(with_panic.ends_with("(panicked: boom)"), "{with_panic}");
        assert_eq!(describe_failure(&trap, None), cause(&trap));

        // Output shaped like a real Rust panic: the message is the middle line.
        let collected = Collect::default();
        collected.log("?", Level::Info, "hello");
        collected.log(
            "?",
            Level::Warn,
            "thread '<unnamed>' panicked at src/lib.rs:7:5:",
        );
        collected.log("?", Level::Warn, "boom");
        collected.log(
            "?",
            Level::Warn,
            "note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace",
        );
        collected.log("?", Level::Info, "bye");
        assert_eq!(collected.message().as_deref(), Some("boom"));
        assert_eq!(Collect::default().message(), None);
    }
}
