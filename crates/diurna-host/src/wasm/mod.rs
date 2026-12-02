//! [`WasmRuntime`]: runs a plugin compiled to a WASM component.
//!
//! One [`WasmEngine`] (a single `wasmtime::Engine` plus the linker every
//! plugin shares) serves all plugins; each [`WasmRuntime`] owns one instance
//! of its component in its own store, behind its own lock. The host binds one
//! contract with `wasmtime::component::bindgen!` ([`bindings`]):
//! `diurna:plugin@0.2` (`wit/diurna-plugin.wit`); a component of any other
//! version is refused (D66). The version is read from its `manifest` export
//! ([`contract`]); [`convert`] maps between the generated types and the SDK's.
//! Of a component only `manifest` is required: the other
//! exports are optional, and a hook is called only if the manifest declares it
//! and the component exports its interface. WASI is satisfied by a deny-all
//! context (DECISIONS D36, see [`state`]).
//!
//! # Limits
//!
//! Every call runs under three limits ([`CallLimits`], defaults below), armed
//! in [`instantiate_raw`] and again before each call, so a misbehaving plugin
//! costs the host a bounded amount of time and memory and nothing else:
//!
//! | Limit | Default | Exceeding it |
//! | --- | --- | --- |
//! | Fuel | [`FUEL_PER_CALL`], refilled before each call | [`CallError::OutOfFuel`] |
//! | Deadline | [`CALL_DEADLINE`] of wall time per call, enforced by epoch interruption | [`CallError::Timeout`] |
//! | Memory | [`MEMORY_LIMIT_BYTES`] of linear memory per instance, summed over its memories | the growth traps: [`CallError::Panicked`] with the cause |
//!
//! Tables are capped too ([`TABLE_ELEMENTS_LIMIT`] elements each, at most
//! [`MAX_TABLES`] tables, [`MAX_MEMORIES`] memories and [`MAX_INSTANCES`] core
//! instances per plugin instance); growing past a cap traps like memory does.
//! Instantiating, and at load the `describe` call after it, gets
//! [`LOAD_BUDGET_FACTOR`] times the fuel and deadline of a call: a plugin that
//! times out while loading is refused until the user retries, so it gets more
//! room than a hook call. Migration calls (the `upgrade` command and the value
//! `upgrade` hook, whose context reaches the plugin's whole history) get
//! [`MIGRATION_BUDGET_FACTOR`] times a call's fuel and deadline; see
//! [`PluginRuntime::prepare_migration`].
//!
//! Fuel is the deterministic limit (the same call always uses the same fuel);
//! the deadline is the wall-clock one, and catches what fuel does not. Both are
//! armed after the host has built the call's WIT values, so converting a big
//! history does not count; copying the values into the guest's memory still
//! does. A loop trips whichever comes first, so tests that need a particular
//! one set the other generously. Time spent inside host functions (log calls, WASI) counts
//! towards the deadline but cannot be interrupted until it returns; the host
//! side of a plugin call never blocks (DECISIONS D36).
//!
//! One thread per engine (an `EpochTicker`) bumps the engine's epoch every
//! [`EPOCH_TICK`], but only while a call or instantiation is running (an
//! in-flight counter; with none the thread blocks without a timeout, so an
//! idle app has no wake-ups). The deadline is a number of ticks, so it fires
//! between [`CALL_DEADLINE`] and [`CALL_DEADLINE`] + [`EPOCH_TICK`] after the
//! call starts. The thread ends when the last handle to the engine (the
//! [`WasmEngine`] and every [`WasmRuntime`] made from it) is dropped.
//!
//! Any of the three leaves the instance trapped, so it is dropped and the next
//! call re-instantiates (DECISIONS D37); the failure counts in the plugin's
//! health like any other.

mod bindings;
mod contract;
mod convert;
mod limits;
mod state;

use std::num::NonZeroUsize;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use diurna_sdk::{
    is_allowed_import, Attachment, Context, Date, Field, FieldValue, Hook, Info, Invocation, Item,
    ManifestError, Owner, ParseInput, Prepared, Problem, Proposal, Reading, Stat, Stored, View,
    Warning,
};
use thiserror::Error;
use wasmtime::component::{Component, HasSelf, InstancePre, Linker};
use wasmtime::{Config, Engine, Store, Trap};

use crate::logs::LogSink;
use crate::runtime::{finish_parse, finish_plan, finish_prepare, finish_upgrade, panic_message};
use crate::{validate, CallError, Level, LogBuffer, PluginRuntime};
use bindings::{Bound, Indices, PlanFailure};
pub use contract::Contract;
use convert::ConvertError;
use limits::{Budget, EpochTicker};
use state::State;

pub use limits::{
    CallLimits, CALL_DEADLINE, EPOCH_TICK, FUEL_PER_CALL, LOAD_BUDGET_FACTOR, MAX_INSTANCES,
    MAX_MEMORIES, MAX_TABLES, MEMORY_LIMIT_BYTES, MIGRATION_BUDGET_FACTOR, TABLE_ELEMENTS_LIMIT,
};

/// Why a WASM plugin could not be loaded.
///
/// The variants carry text, not wasmtime's error type, so the error is
/// cloneable and comparable like [`HostError`](crate::HostError).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum WasmLoadError {
    /// The engine could not be created.
    #[error("could not start the WASM engine: {0}")]
    Engine(String),
    /// The file could not be read.
    #[error("could not read `{path}`: {message}")]
    Read {
        /// The path that was read.
        path: String,
        /// The I/O error.
        message: String,
    },
    /// The bytes are not a valid component.
    #[error("not a valid WASM component: {0}")]
    Compile(String),
    /// The component imports interfaces the host does not provide to plugins
    /// (`diurna_sdk::is_allowed_import`).
    #[error("the plugin imports interfaces plugins may not use: {}", .0.join(", "))]
    DisallowedImports(Vec<String>),
    /// The component exports the manifest at a version the host does not
    /// load (the text is the version, or two joined with "and").
    #[error("contract {0} unsupported; this host loads 0.2")]
    UnsupportedContract(String),
    /// The component does not match the `diurna:plugin` world, or could not
    /// be instantiated.
    #[error("could not instantiate the plugin: {0}")]
    Instantiate(String),
    /// The manifest declares a hook whose interface the component does not
    /// export.
    #[error(
        "the manifest declares the `{hook}` hook, but the component does not export `{interface}`"
    )]
    HookNotExported {
        /// The hook as the manifest spells it (`plan`, `check`, ...).
        hook: &'static str,
        /// The interface that provides it, with the minor version the
        /// component speaks (`diurna:plugin/planner@0.2.x`).
        interface: String,
    },
    /// The plugin failed in `describe`; the text is the trap, followed in
    /// parentheses by the last message line the plugin wrote to stderr (a Rust
    /// panic message) if any.
    #[error("describe failed: {0}")]
    Describe(String),
    /// `describe` returned a manifest that fails
    /// [`Info::validate`](diurna_sdk::Info::validate).
    #[error("invalid manifest: {0}")]
    Manifest(#[from] ManifestError),
}

/// The one WASM engine all plugins share, with the linker they are
/// instantiated through. Cloning gives another handle to the same engine.
///
/// Component model, fuel and epoch interruption on, with the [`CallLimits`]
/// every plugin's store gets (see the module docs). Wasm backtraces are off,
/// so a trap reports only its cause. The engine owns one ticker thread for
/// the epoch; it runs until the last handle (this one, its clones and the
/// [`WasmRuntime`]s loaded through it) is dropped.
#[derive(Clone)]
pub struct WasmEngine {
    engine: Engine,
    linker: Arc<Linker<State>>,
    limits: CallLimits,
    ticker: Arc<EpochTicker>,
}

impl WasmEngine {
    /// Creates the engine and links the `host` interface and WASI. All of
    /// WASI preview 2 is linked, with the monotonic clock replaced by one
    /// whose timers are always due; what a plugin may actually import is
    /// decided by [`WasmRuntime::load`] and what it may do with it by the
    /// deny-all context.
    ///
    /// # Errors
    ///
    /// [`WasmLoadError::Engine`] if wasmtime cannot initialise on this
    /// machine.
    pub fn new() -> Result<Self, WasmLoadError> {
        Self::with_limits(CallLimits::default())
    }

    /// Like [`WasmEngine::new`] with other limits than the defaults. For
    /// tests; the app uses [`WasmEngine::new`].
    ///
    /// # Errors
    ///
    /// As [`WasmEngine::new`].
    pub fn with_limits(limits: CallLimits) -> Result<Self, WasmLoadError> {
        let to_error = |e: wasmtime::Error| WasmLoadError::Engine(format!("{e:#}"));
        let mut config = Config::new();
        config.wasm_component_model(true);
        config.consume_fuel(true);
        config.epoch_interruption(true);
        config.wasm_backtrace_max_frames(None::<NonZeroUsize>);
        let engine = Engine::new(&config).map_err(to_error)?;
        let mut linker = Linker::new(&engine);
        wasmtime_wasi::p2::add_to_linker_sync(&mut linker).map_err(to_error)?;
        state::shadow_clock(&mut linker).map_err(to_error)?;
        bindings::v02::Plugin::add_to_linker::<State, HasSelf<State>>(&mut linker, |state| state)
            .map_err(to_error)?;
        let ticker = Arc::new(EpochTicker::start(&engine)?);
        Ok(WasmEngine {
            engine,
            linker: Arc::new(linker),
            limits,
            ticker,
        })
    }
}

/// What [`WasmRuntime::inspect`] found out about a valid plugin component.
#[derive(Debug, Clone, PartialEq)]
pub struct Inspection {
    /// The manifest `describe` returned (already validated).
    pub info: Info,
    /// The component's imports, versioned (`wasi:io/streams@0.2.6`); all
    /// within the allowlist.
    pub imports: Vec<String>,
    /// The component's exports, versioned (`diurna:plugin/planner@0.2.0`).
    pub exports: Vec<String>,
    /// The contract the component speaks, from the version of its `manifest`
    /// export.
    pub contract: Contract,
    /// That version in full (`0.2.0`), as the component exports it.
    pub contract_version: String,
}

/// A compiled component that passed the static checks, ready to instantiate.
struct PreparedComponent {
    pre: InstancePre<State>,
    /// Where the interfaces of the component are looked up for this contract.
    indices: Indices,
    /// The contract the component speaks and the version it exports.
    detected: contract::Detected,
    /// Import names, all within the allowlist.
    imports: Vec<String>,
    /// Export names of the component.
    exports: Vec<String>,
}

/// Compiles `wasm`, checks its imports against the allowlist, tells which
/// contract it speaks from its exports and looks the exports of that contract
/// up: the part of loading before any code runs. (Whether the declared hooks
/// are exported is checked once `describe` has said which they are.)
fn prepare(engine: &WasmEngine, wasm: &[u8]) -> Result<PreparedComponent, WasmLoadError> {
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
    let to_error = |e: wasmtime::Error| WasmLoadError::Instantiate(format!("{e:#}"));
    let pre = engine
        .linker
        .instantiate_pre(&component)
        .map_err(to_error)?;
    let indices = match detected.contract {
        Contract::V0_2 => Indices::new(&pre),
    }
    .map_err(to_error)?;
    Ok(PreparedComponent {
        pre,
        indices,
        detected,
        imports,
        exports,
    })
}

/// A live instance of a plugin.
struct Instance {
    store: Store<State>,
    bound: Bound,
}

/// Runs a plugin component through wasmtime.
///
/// - [`WasmRuntime::load`] compiles the component, rejects it if it imports
///   anything outside the allowlist ([`diurna_sdk::is_allowed_import`]),
///   checks it against the linker once, instantiates it, calls `describe`
///   and validates the manifest. The plugin's `log` calls reach the
///   [`LogSink`] tagged with its id, as do stdout (as `Info`) and stderr (as
///   `Warn`, where Rust panic messages end up).
/// - A hook is called only if the manifest declares it ([`Info::provides`]);
///   otherwise it contributes nothing and the component is not entered. Load
///   fails if a declared hook has no interface to call
///   ([`WasmLoadError::HookNotExported`]).
/// - Every hook converts its input to WIT, arms the fuel and the deadline, calls
///   the export and converts the result back. A trap is
///   [`CallError::Panicked`] with its cause; running out of fuel is [`CallError::OutOfFuel`], passing the [`CALL_DEADLINE`] is
///   [`CallError::Timeout`] and growing past [`MEMORY_LIMIT_BYTES`] is a trap
///   too, so [`CallError::Panicked`] with the limit as the cause (see the
///   module docs and [`CallLimits`]); an `Err` from `plan` is
///   [`CallError::Plugin`]; output that does not convert or fails [`validate`]
///   is [`CallError::InvalidOutput`].
/// - Each call gets a fresh fuel budget and deadline, so one slow call does not
///   shorten the next.
/// - The instance sits behind a mutex, so calls to one plugin run one after
///   the other. After a trap, or a panic on the host side of a call, the
///   instance is dropped (the component model does not let a trapped
///   instance be entered again) and the next call instantiates a fresh one;
///   the plugin's statics start over, so plugins are expected to be pure.
///   Each failing call still returns its error, so health tracking sees every
///   failure.
///
/// # Threads
///
/// Calls block, and wasmtime-wasi runs on a process-global tokio runtime
/// that starts on the first blocking WASI call. Call hooks from a blocking
/// pool thread or a plain thread (as the app's driver does, D28), never from
/// inside an async task.
pub struct WasmRuntime {
    info: Info,
    engine: Engine,
    pre: InstancePre<State>,
    indices: Indices,
    plugin_id: Arc<str>,
    sink: Arc<dyn LogSink>,
    limits: CallLimits,
    instance: Mutex<Option<Instance>>,
    /// Keeps the epoch ticker running while this runtime can be called.
    ticker: Arc<EpochTicker>,
}

impl WasmRuntime {
    /// Loads the plugin component in `wasm` (binary format), sending its log
    /// output to `sink`.
    ///
    /// # Errors
    ///
    /// See [`WasmLoadError`].
    pub fn load(
        engine: &WasmEngine,
        wasm: &[u8],
        sink: Arc<dyn LogSink>,
    ) -> Result<Self, WasmLoadError> {
        let PreparedComponent {
            pre,
            indices,
            detected,
            exports,
            ..
        } = prepare(engine, wasm)?;

        // The id is only known after `describe`, which therefore runs in a
        // throwaway instance. Its log lines are kept for the error if it
        // fails, and dropped otherwise.
        let collected = Arc::new(Collect::default());
        let _busy = engine.ticker.busy();
        let info = describe(&engine.engine, &pre, &indices, engine.limits, &collected)?;
        contract::check_hooks(detected.contract, &info, &exports)?;
        let plugin_id: Arc<str> = Arc::from(info.id.as_str());
        let mut live = instantiate(
            &engine.engine,
            &pre,
            &indices,
            engine.limits,
            Arc::clone(&plugin_id),
            Arc::clone(&sink),
        )?;
        // Loading is over: the live instance carries a call's budget, not the
        // larger load budget, whatever happens before its first call arms it.
        engine
            .limits
            .arm(&mut live.store, Budget::Call)
            .map_err(|e| WasmLoadError::Instantiate(format!("{e:#}")))?;
        Ok(WasmRuntime {
            info,
            engine: engine.engine.clone(),
            pre,
            indices,
            plugin_id,
            sink,
            limits: engine.limits,
            instance: Mutex::new(Some(live)),
            ticker: Arc::clone(&engine.ticker),
        })
    }

    /// Runs every check [`WasmRuntime::load`] runs (compiles the component,
    /// checks its imports against the allowlist, tells its contract from its
    /// exports, instantiates it under the load limits, calls `describe`,
    /// validates the manifest and checks that the hooks it declares are
    /// exported) without keeping an instance or
    /// logging anywhere. For tools that vet a component, such as
    /// `cargo xtask validate`; sharing the code with `load` keeps the two from
    /// drifting apart.
    ///
    /// # Errors
    ///
    /// As [`WasmRuntime::load`], except [`WasmLoadError::Read`].
    pub fn inspect(engine: &WasmEngine, wasm: &[u8]) -> Result<Inspection, WasmLoadError> {
        let PreparedComponent {
            pre,
            indices,
            detected,
            imports,
            exports,
        } = prepare(engine, wasm)?;
        let _busy = engine.ticker.busy();
        let info = describe(
            &engine.engine,
            &pre,
            &indices,
            engine.limits,
            &Arc::new(Collect::default()),
        )?;
        contract::check_hooks(detected.contract, &info, &exports)?;
        Ok(Inspection {
            info,
            imports,
            exports,
            contract: detected.contract,
            contract_version: detected.version,
        })
    }

    /// Loads the plugin component stored at `path`.
    ///
    /// # Errors
    ///
    /// [`WasmLoadError::Read`] if the file cannot be read, otherwise as
    /// [`WasmRuntime::load`].
    pub fn load_file(
        engine: &WasmEngine,
        path: &Path,
        sink: Arc<dyn LogSink>,
    ) -> Result<Self, WasmLoadError> {
        let bytes = std::fs::read(path).map_err(|e| WasmLoadError::Read {
            path: path.display().to_string(),
            message: e.to_string(),
        })?;
        Self::load(engine, &bytes, sink)
    }

    /// Like [`WasmRuntime::load`], logging into `buffer`.
    ///
    /// # Errors
    ///
    /// As [`WasmRuntime::load`].
    pub fn with_log_buffer(
        engine: &WasmEngine,
        wasm: &[u8],
        buffer: &LogBuffer,
    ) -> Result<Self, WasmLoadError> {
        Self::load(engine, wasm, Arc::new(buffer.clone()))
    }

    /// The instance slot; a poisoned lock (a panic while holding it) is
    /// recovered because the call that panicked already dropped the instance.
    fn slot(&self) -> MutexGuard<'_, Option<Instance>> {
        self.instance.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs one export under the budget of `budget`. Instantiates first if
    /// there is no live instance; drops the instance if the call traps or
    /// panics.
    ///
    /// `lower` converts the call's input to the contract's types and runs
    /// before the fuel and the deadline are armed, so building the WIT values
    /// for a big history is not charged to the plugin (copying them into the
    /// guest still is); `run` makes the guest call with what `lower` made.
    fn call<I, R>(
        &self,
        budget: Budget,
        lower: impl FnOnce() -> I,
        run: impl FnOnce(&mut Instance, &I) -> wasmtime::Result<R>,
    ) -> Result<R, CallError> {
        let mut slot = self.slot();
        // The epoch only advances while a call is in flight: take the guard
        // before arming the deadline, hold it to the end of the call.
        let _busy = self.ticker.busy();
        if slot.is_none() {
            let instance = instantiate_raw(
                &self.engine,
                &self.pre,
                &self.indices,
                self.limits,
                Arc::clone(&self.plugin_id),
                Arc::clone(&self.sink),
            )
            .map_err(|e| classify_instantiation(&e))?;
            *slot = Some(instance);
        }
        let Some(instance) = slot.as_mut() else {
            return Err(CallError::Panicked("no plugin instance".to_owned()));
        };
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            let input = lower();
            self.limits.arm(&mut instance.store, budget)?;
            run(instance, &input)
        }));
        match outcome {
            Ok(Ok(value)) => Ok(value),
            Ok(Err(error)) => {
                *slot = None;
                Err(classify(&error))
            }
            Err(payload) => {
                *slot = None;
                Err(CallError::Panicked(panic_message(payload.as_ref())))
            }
        }
    }

    /// The `prepare` call under `budget`: [`Budget::Call`] for an ordinary
    /// command, [`Budget::Migration`] for the reserved `upgrade` one.
    fn prepare_under(
        &self,
        budget: Budget,
        inv: &Invocation,
    ) -> Result<Result<Prepared, String>, CallError> {
        if !self.info.provides(Hook::Command) {
            return Ok(Err(format!(
                "plugin `{}` provides no commands",
                self.info.id
            )));
        }
        let out = self.call(
            budget,
            || bindings::lower_invocation(inv),
            |i, wit| i.bound.prepare(&mut i.store, wit),
        )??;
        finish_prepare(&self.info, inv, out)
    }
}

/// Remembers what the `describe` instance said on stderr, for the error if
/// `describe` fails.
///
/// Only the line that carries the message is kept: the last `Warn` line other
/// than Rust's trailing `note: run with RUST_BACKTRACE=1 ...` hint, which
/// follows the panic message and says nothing about the failure.
#[derive(Default)]
struct Collect(Mutex<Option<String>>);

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
fn describe(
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
fn instantiate_raw(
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
fn instantiate(
    engine: &Engine,
    pre: &InstancePre<State>,
    indices: &Indices,
    limits: CallLimits,
    plugin_id: Arc<str>,
    sink: Arc<dyn LogSink>,
) -> Result<Instance, WasmLoadError> {
    instantiate_raw(engine, pre, indices, limits, plugin_id, sink)
        .map_err(|e| WasmLoadError::Instantiate(format!("{e:#}")))
}

/// A failed re-instantiation inside a call: running out of fuel or time in a
/// start function is reported as such, anything else keeps its whole chain.
fn classify_instantiation(error: &wasmtime::Error) -> CallError {
    match classify(error) {
        CallError::Panicked(_) => {
            CallError::Panicked(format!("could not instantiate the plugin: {error:#}"))
        }
        limit => limit,
    }
}

/// The root cause of a failed call: for a trap, the trap's own text without
/// the context wasmtime wraps around it. Instantiation errors keep their whole
/// chain (`{e:#}`) instead, since their context says what was being linked.
fn cause(error: &wasmtime::Error) -> String {
    error.root_cause().to_string()
}

/// Maps a wasmtime failure of a call to a [`CallError`].
fn classify(error: &wasmtime::Error) -> CallError {
    match error.downcast_ref::<Trap>() {
        Some(Trap::OutOfFuel) => CallError::OutOfFuel,
        Some(Trap::Interrupt) => CallError::Timeout,
        _ => CallError::Panicked(cause(error)),
    }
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

/// A conversion failure of plugin output is invalid output.
impl From<ConvertError> for CallError {
    fn from(error: ConvertError) -> Self {
        CallError::InvalidOutput(error.to_string())
    }
}

impl From<PlanFailure> for CallError {
    fn from(failure: PlanFailure) -> Self {
        match failure {
            PlanFailure::Plugin(message) => CallError::Plugin(message),
            PlanFailure::Output(error) => error.into(),
        }
    }
}

impl PluginRuntime for WasmRuntime {
    fn info(&self) -> &Info {
        &self.info
    }

    fn timing(
        &self,
        extension_id: &str,
        items: &[Item],
        settings: &[Field],
    ) -> Result<Vec<Vec<Attachment>>, CallError> {
        if !self.info.provides(Hook::Timing) || items.is_empty() {
            return Ok(vec![Vec::new(); items.len()]);
        }
        let out = self.call(
            Budget::Call,
            || bindings::lower_timing(items, settings),
            |i, wit| i.bound.timing(&mut i.store, extension_id, wit),
        )?;
        validate::timing(items.len(), &out)?;
        Ok(out)
    }

    fn plan(&self, ctx: &Context) -> Result<Vec<Proposal>, CallError> {
        if !self.info.provides(Hook::Plan) {
            return Ok(Vec::new());
        }
        let out = self.call(
            Budget::Call,
            || bindings::lower_context(ctx),
            |i, wit| i.bound.plan(&mut i.store, wit),
        )??;
        finish_plan(&self.info, out)
    }

    fn check(
        &self,
        ctx: &Context,
        window: Option<(Date, Date)>,
    ) -> Result<Vec<Warning>, CallError> {
        if !self.info.provides(Hook::Check) {
            return Ok(Vec::new());
        }
        let out = self.call(
            Budget::Call,
            || bindings::lower_context(ctx),
            |i, wit| i.bound.check(&mut i.store, wit),
        )??;
        validate::warnings(&self.info, ctx, window, &out)?;
        Ok(out)
    }

    fn summarize(&self, ctx: &Context, view: &View) -> Result<Vec<Stat>, CallError> {
        if !self.info.provides(Hook::Summarize) {
            return Ok(Vec::new());
        }
        let out = self.call(
            Budget::Call,
            || (bindings::lower_context(ctx), bindings::lower_view(view)),
            |i, (wit, view)| i.bound.summarize(&mut i.store, wit, view),
        )?;
        validate::stats(&out)?;
        Ok(out)
    }

    fn validate(&self, owner: &Owner, field: &Field) -> Result<Vec<Problem>, CallError> {
        if !self.info.provides(Hook::Validate) {
            return Ok(Vec::new());
        }
        let out = self.call(
            Budget::Call,
            || bindings::lower_validate(owner, field),
            |i, (owner, field)| i.bound.validate(&mut i.store, owner, field),
        )?;
        validate::problems(&out)?;
        Ok(out)
    }

    fn upgrade(&self, values: &[Stored]) -> Result<Vec<Option<FieldValue>>, CallError> {
        if !self.info.provides(Hook::Upgrade) || values.is_empty() {
            return Ok(vec![None; values.len()]);
        }
        let out = self.call(
            Budget::Migration,
            || bindings::lower_upgrade(values),
            |i, wit| i.bound.upgrade(&mut i.store, wit),
        )??;
        finish_upgrade(&self.info, self.sink.as_ref(), values, out)
    }

    fn parse(&self, input: &ParseInput) -> Result<Vec<Reading>, CallError> {
        if !self.info.provides(Hook::Parse) {
            return Ok(Vec::new());
        }
        let out = self.call(
            Budget::Call,
            || bindings::lower_parse(input),
            |i, wit| i.bound.parse(&mut i.store, wit),
        )??;
        finish_parse(&self.info, out)
    }

    fn prepare(&self, inv: &Invocation) -> Result<Result<Prepared, String>, CallError> {
        self.prepare_under(Budget::Call, inv)
    }

    fn prepare_migration(&self, inv: &Invocation) -> Result<Result<Prepared, String>, CallError> {
        self.prepare_under(Budget::Migration, inv)
    }
}

#[cfg(test)]
mod tests {
    use super::bindings::v02::exports::diurna::plugin::planner::{Mode, Proposal as WitProposal};
    use super::*;

    /// The deadline starts after the call's input is lowered: lowering that
    /// takes ten times the deadline (while the epoch ticks, because the call
    /// is in flight) does not time the call out.
    #[test]
    fn deadline_is_armed_after_lowering() {
        use std::time::Duration;

        let Some(bytes) = diurna_wasm_build::build_plugin("sample", "diurna_sample_plugin.wasm")
        else {
            return;
        };
        let deadline = Duration::from_millis(20);
        let limits = CallLimits {
            deadline,
            ..CallLimits::default()
        };
        let engine = WasmEngine::with_limits(limits).unwrap();
        let rt = WasmRuntime::load(&engine, &bytes, Arc::new(LogBuffer::default())).unwrap();

        let ran = rt.call(
            Budget::Call,
            || {
                // Several epoch ticks and ten times the deadline.
                std::thread::sleep(deadline * 10);
            },
            |i, ()| {
                // The guest executes here, under the freshly armed deadline.
                i.bound.describe(&mut i.store)
            },
        );
        assert!(matches!(ran, Ok(Ok(_))), "{ran:?}");
    }

    #[test]
    fn wasm_epoch_ticker_stops_and_releases_the_engine_when_dropped() {
        let engine = WasmEngine::new().unwrap();
        let weak = engine.engine.weak();
        drop(engine);
        // The ticker thread held the last handle; dropping the ticker joins it.
        assert!(weak.upgrade().is_none());
    }

    /// A component whose exports grow its table by a million elements and its
    /// memory by 128 MiB, run in a store limited like a plugin's.
    fn grow_in_limited_store(export: &str) -> CallError {
        let engine = WasmEngine::new().unwrap();
        let component = Component::new(
            &engine.engine,
            r#"(component
                (core module $m
                    (table 1 funcref)
                    (memory 1)
                    (memory 1 2)
                    (func (export "grow_past_max") (result i32)
                        i32.const 5
                        memory.grow 1)
                    (func (export "grow_table") (result i32)
                        ref.null func
                        i32.const 1000000
                        table.grow 0)
                    (func (export "grow_memory") (result i32)
                        i32.const 2048
                        memory.grow))
                (core instance $i (instantiate $m))
                (func (export "grow-table") (result s32)
                    (canon lift (core func $i "grow_table")))
                (func (export "grow-past-max") (result s32)
                    (canon lift (core func $i "grow_past_max")))
                (func (export "grow-memory") (result s32)
                    (canon lift (core func $i "grow_memory"))))"#,
        )
        .unwrap();
        let limits = CallLimits::default();
        let mut store = Store::new(
            &engine.engine,
            State::new(Arc::from("t"), Arc::new(LogBuffer::default()), &limits),
        );
        store.limiter(State::limiter);
        limits.arm(&mut store, Budget::Call).unwrap();
        let instance = Linker::<State>::new(&engine.engine)
            .instantiate(&mut store, &component)
            .unwrap();
        let grow = instance
            .get_typed_func::<(), (i32,)>(&mut store, export)
            .unwrap();
        classify(&grow.call(&mut store, ()).unwrap_err())
    }

    #[test]
    fn wasm_unbounded_table_growth_traps() {
        let err = grow_in_limited_store("grow-table");
        assert!(
            matches!(&err, CallError::Panicked(m) if m.contains("table")),
            "{err:?}"
        );
    }

    #[test]
    fn wasm_memory_growth_past_the_cap_traps() {
        let err = grow_in_limited_store("grow-memory");
        assert!(
            matches!(&err, CallError::Panicked(m) if m.contains("memory limit")),
            "{err:?}"
        );
    }

    #[test]
    fn wasm_growth_past_a_declared_maximum_traps_instead_of_returning_minus_one() {
        let err = grow_in_limited_store("grow-past-max");
        assert!(
            matches!(&err, CallError::Panicked(m) if m.contains("forcing trap when growing memory")),
            "{err:?}"
        );
    }

    #[test]
    fn wasm_instantiation_failures_keep_limit_errors_and_the_chain() {
        let out_of_fuel = wasmtime::Error::from(Trap::OutOfFuel);
        assert_eq!(classify_instantiation(&out_of_fuel), CallError::OutOfFuel);
        let timeout = wasmtime::Error::from(Trap::Interrupt);
        assert_eq!(classify_instantiation(&timeout), CallError::Timeout);
        let other = wasmtime::Error::msg("no such import").context("while linking");
        assert!(matches!(
            classify_instantiation(&other),
            CallError::Panicked(m) if m.contains("while linking") && m.contains("no such import")
        ));
    }

    #[test]
    fn wasm_traps_map_to_call_errors() {
        let trap = |t: Trap| classify(&wasmtime::Error::from(t));
        assert_eq!(trap(Trap::OutOfFuel), CallError::OutOfFuel);
        assert_eq!(trap(Trap::Interrupt), CallError::Timeout);
        assert!(matches!(
            trap(Trap::UnreachableCodeReached),
            CallError::Panicked(_)
        ));
        assert!(matches!(
            classify(&wasmtime::Error::msg("host failure")),
            CallError::Panicked(m) if m == "host failure"
        ));
    }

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

    #[test]
    fn wasm_a_malformed_proposal_date_is_invalid_output() {
        let proposal = WitProposal {
            key: "k".into(),
            type_id: "t/x".into(),
            title: "T".into(),
            date: "tomorrow".into(),
            planned: super::bindings::v02::diurna::plugin::types::Span { start: 0, end: 30 },
            plan: vec![],
            reason: "r".into(),
            mode: Mode::Ghost,
        };
        let err = Proposal::try_from(proposal)
            .map_err(CallError::from)
            .unwrap_err();
        assert!(matches!(&err, CallError::InvalidOutput(m) if m.contains("tomorrow")));
    }
}
