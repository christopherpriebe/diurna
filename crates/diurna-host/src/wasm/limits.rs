//! What a plugin call may use: fuel, wall-clock time and memory, and the
//! thread that makes the wall-clock deadline work. See the [module
//! docs](super) for how they surface as [`CallError`](crate::CallError)s.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use wasmtime::{Engine, ResourceLimiter, Store, StoreLimits, StoreLimitsBuilder};

use super::state::State;
use super::WasmLoadError;

/// Fuel a single plugin call may burn before [`CallError::OutOfFuel`].
///
/// Roughly one unit per WebAssembly instruction. Fuel is the main guard
/// against a runaway plugin: it is deterministic, and the in-tree plugins,
/// built the way the app builds them (the plugin profile, optimised for
/// size), stay within a tenth of it on a few months of history (the
/// `every_in_tree_plugin_stays_within_a_tenth_of_its_budgets` test). A runaway
/// loop burns 100 million in well under the [`CALL_DEADLINE`] on a fast
/// machine, so fuel stops it first; the deadline is the backstop for a slow
/// machine or a call that is slow without executing many instructions.
///
/// [`CallError::OutOfFuel`]: crate::CallError::OutOfFuel
pub const FUEL_PER_CALL: u64 = 100_000_000;

/// Wall-clock time a single plugin call may take before
/// [`CallError::Timeout`](crate::CallError::Timeout). It starts after the
/// host has converted the input, so it covers the plugin alone. Generous on
/// purpose: a timeout counts as a failure towards the pause, and a busy or
/// slow machine must not pause a healthy plugin; fuel is what stops a
/// runaway.
pub const CALL_DEADLINE: Duration = Duration::from_millis(200);

/// How often the engine's ticker thread advances the epoch while a call is
/// running, which is the resolution of [`CALL_DEADLINE`].
pub const EPOCH_TICK: Duration = Duration::from_millis(5);

/// Linear memory one plugin instance may hold, summed over all its memories.
pub const MEMORY_LIMIT_BYTES: usize = 64 * 1024 * 1024;

/// How many times the fuel and the deadline of a call an instantiation (with
/// the `describe` call that follows it at load) may use. A plugin that times
/// out while loading is rejected for good, not just for one recompute, so it
/// gets more room than a hook call.
pub const LOAD_BUDGET_FACTOR: u32 = 10;

/// How many times the fuel and the deadline of a call a migration call may
/// use: the `upgrade` command and the value `upgrade` hook (D38, D56). Their
/// context reaches the plugin's whole history, which grows for as long as the
/// plugin is used, so one call's budget would one day be too small for a
/// plugin that works fine otherwise. The same factor as loading, because the
/// cost of running out is similar (the migration is retried at every start,
/// and fails every time), and a migration failure never pauses the plugin.
pub const MIGRATION_BUDGET_FACTOR: u32 = 10;

/// Elements one table of a plugin instance may hold (a table is 8 to 16 bytes
/// per element, so this is about a megabyte or two).
pub const TABLE_ELEMENTS_LIMIT: usize = 100_000;

/// Core instances a plugin instance may create. A Rust `wasm32-wasip2`
/// component needs 3 (the module, the WASI adapter and the shim that wires
/// them; measured with the sample plugin); the limit leaves room for a plugin
/// built from several modules.
pub const MAX_INSTANCES: usize = 16;

/// Linear memories a plugin instance may have (the sample needs 1). Their
/// sizes are limited together by [`MEMORY_LIMIT_BYTES`].
pub const MAX_MEMORIES: usize = 4;

/// Tables a plugin instance may have (the sample needs 2).
pub const MAX_TABLES: usize = 8;

/// The limits a plugin call runs under. [`CallLimits::default`] is what the
/// app uses; tests lower or raise single limits to provoke a particular
/// failure deterministically (see [`WasmEngine::with_limits`]).
///
/// [`WasmEngine::with_limits`]: super::WasmEngine::with_limits
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CallLimits {
    /// Fuel per call, refilled before each one.
    pub fuel: u64,
    /// Wall-clock time per call, rounded up to whole [`EPOCH_TICK`]s.
    pub deadline: Duration,
    /// Linear memory per plugin instance, in bytes, over all its memories.
    pub memory_bytes: usize,
    /// Elements per table.
    pub table_elements: usize,
    /// Core instances per plugin instance.
    pub instances: usize,
    /// Linear memories per plugin instance.
    pub memories: usize,
    /// Tables per plugin instance.
    pub tables: usize,
}

impl Default for CallLimits {
    /// The limits the app runs plugins under (the constants of this module).
    fn default() -> Self {
        CallLimits {
            fuel: FUEL_PER_CALL,
            deadline: CALL_DEADLINE,
            memory_bytes: MEMORY_LIMIT_BYTES,
            table_elements: TABLE_ELEMENTS_LIMIT,
            instances: MAX_INSTANCES,
            memories: MAX_MEMORIES,
            tables: MAX_TABLES,
        }
    }
}

/// Which budget a store is armed with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Budget {
    /// One hook call.
    Call,
    /// An instantiation and the `describe` after it:
    /// [`LOAD_BUDGET_FACTOR`] times a call.
    Load,
    /// A migration call (the `upgrade` command or hook):
    /// [`MIGRATION_BUDGET_FACTOR`] times a call.
    Migration,
}

impl Budget {
    /// How many calls' worth of fuel and time this budget is.
    fn factor(self) -> u32 {
        match self {
            Budget::Call => 1,
            Budget::Load => LOAD_BUDGET_FACTOR,
            Budget::Migration => MIGRATION_BUDGET_FACTOR,
        }
    }
}

impl CallLimits {
    /// The deadline of `budget` as a number of epoch ticks. One more than the
    /// deadline needs, because the call starts part-way through a tick: the
    /// call gets at least the deadline and less than one tick more.
    fn deadline_ticks(&self, budget: Budget) -> u64 {
        let deadline = self.deadline.saturating_mul(budget.factor());
        let ticks = deadline.as_nanos().div_ceil(EPOCH_TICK.as_nanos());
        u64::try_from(ticks).unwrap_or(u64::MAX).saturating_add(1)
    }

    /// Refills the fuel and sets the deadline of a call that starts now. Fuel
    /// left over from an earlier call is discarded.
    pub(crate) fn arm(&self, store: &mut Store<State>, budget: Budget) -> wasmtime::Result<()> {
        store.set_fuel(self.fuel.saturating_mul(u64::from(budget.factor())))?;
        store.set_epoch_deadline(self.deadline_ticks(budget));
        Ok(())
    }

    /// The store's resource limiter for these limits.
    pub(crate) fn limiter(&self) -> Limiter {
        Limiter {
            inner: StoreLimitsBuilder::new()
                .table_elements(self.table_elements)
                .instances(self.instances)
                .memories(self.memories)
                .tables(self.tables)
                // A refused growth traps the call instead of making
                // `memory.grow` return -1: the plugin's allocator would turn
                // that into an abort anyway, and the trap says what happened.
                .trap_on_grow_failure(true)
                .build(),
            memory_cap: self.memory_bytes,
            memory_used: 0,
        }
    }
}

/// The store's [`ResourceLimiter`]: [`StoreLimits`] for tables and counts,
/// plus a cap on the *total* linear memory (wasmtime's own limit applies per
/// memory, which would let a plugin with several memories use several caps).
pub(crate) struct Limiter {
    inner: StoreLimits,
    memory_cap: usize,
    memory_used: usize,
}

impl ResourceLimiter for Limiter {
    fn memory_growing(
        &mut self,
        current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        let grow = desired.saturating_sub(current);
        let total = self.memory_used.saturating_add(grow);
        if total > self.memory_cap {
            return Err(wasmtime::Error::msg(format!(
                "memory limit exceeded: growing to {total} bytes, the limit is {} bytes",
                self.memory_cap
            )));
        }
        let allowed = self.inner.memory_growing(current, desired, maximum)?;
        if allowed {
            self.memory_used = total;
        }
        Ok(allowed)
    }

    fn memory_grow_failed(&mut self, error: wasmtime::Error) -> wasmtime::Result<()> {
        self.inner.memory_grow_failed(error)
    }

    fn table_growing(
        &mut self,
        current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        self.inner.table_growing(current, desired, maximum)
    }

    fn table_grow_failed(&mut self, error: wasmtime::Error) -> wasmtime::Result<()> {
        self.inner.table_grow_failed(error)
    }

    fn instances(&self) -> usize {
        self.inner.instances()
    }

    fn tables(&self) -> usize {
        self.inner.tables()
    }

    fn memories(&self) -> usize {
        self.inner.memories()
    }
}

/// The ticker's shared state.
#[derive(Default)]
struct Ticking {
    state: Mutex<TickState>,
    wake: Condvar,
    /// Epoch increments so far.
    ticks: AtomicU64,
}

/// What the ticker thread and its callers share under [`Ticking`]'s mutex.
#[derive(Default)]
struct TickState {
    /// Calls and instantiations running right now.
    in_flight: usize,
    /// Set when the [`EpochTicker`] is dropped.
    stop: bool,
}

impl Ticking {
    /// Locks the state; a poisoned lock is still consistent (plain counters).
    fn lock(&self) -> MutexGuard<'_, TickState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The thread that advances an engine's epoch every [`EPOCH_TICK`] while
/// something is running on the engine, and sleeps without a timeout
/// otherwise (no wake-ups while the app is idle). Dropping the ticker stops
/// and joins the thread.
pub(crate) struct EpochTicker {
    ticking: Arc<Ticking>,
    thread: Option<JoinHandle<()>>,
}

impl EpochTicker {
    /// Starts the thread for `engine`.
    pub(crate) fn start(engine: &Engine) -> Result<Self, WasmLoadError> {
        let ticking = Arc::new(Ticking::default());
        let shared = Arc::clone(&ticking);
        let engine = engine.clone();
        let thread = std::thread::Builder::new()
            .name("diurna-wasm-epoch".to_owned())
            .spawn(move || tick_while_busy(&shared, &engine))
            .map_err(|e| WasmLoadError::Engine(format!("could not start the epoch ticker: {e}")))?;
        Ok(EpochTicker {
            ticking,
            thread: Some(thread),
        })
    }

    /// Marks a call or instantiation as running until the guard is dropped.
    /// Take it *before* arming the store's deadline.
    pub(crate) fn busy(&self) -> Busy<'_> {
        let mut state = self.ticking.lock();
        state.in_flight += 1;
        if state.in_flight == 1 {
            self.ticking.wake.notify_one();
        }
        Busy(&self.ticking)
    }

    /// How many times the epoch has been advanced.
    #[cfg(test)]
    pub(crate) fn ticks(&self) -> u64 {
        self.ticking.ticks.load(Ordering::SeqCst)
    }
}

/// Keeps the ticker ticking; see [`EpochTicker::busy`].
pub(crate) struct Busy<'a>(&'a Ticking);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        let mut state = self.0.lock();
        state.in_flight = state.in_flight.saturating_sub(1);
        if state.in_flight == 0 {
            self.0.wake.notify_one();
        }
    }
}

impl Drop for EpochTicker {
    fn drop(&mut self) {
        self.ticking.lock().stop = true;
        self.ticking.wake.notify_one();
        if let Some(thread) = self.thread.take() {
            // The thread only waits and increments; nothing in it can panic.
            let _ = thread.join();
        }
    }
}

/// The ticker thread: idle (blocked, no timeout) while nothing is in flight,
/// one tick per [`EPOCH_TICK`] while something is.
fn tick_while_busy(ticking: &Ticking, engine: &Engine) {
    let mut state = ticking.lock();
    loop {
        if state.stop {
            return;
        }
        if state.in_flight == 0 {
            state = ticking
                .wake
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
            continue;
        }
        let (guard, waited) = ticking
            .wake
            .wait_timeout_while(state, EPOCH_TICK, |s| !s.stop && s.in_flight > 0)
            .unwrap_or_else(PoisonError::into_inner);
        state = guard;
        // Still busy and not stopped after a full tick: advance the epoch.
        if waited.timed_out() {
            engine.increment_epoch();
            ticking.ticks.fetch_add(1, Ordering::SeqCst);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread::sleep;

    #[test]
    fn wasm_ticker_is_silent_while_idle_and_ticks_while_busy() {
        let engine = Engine::default();
        let ticker = EpochTicker::start(&engine).unwrap();
        sleep(EPOCH_TICK * 10);
        assert_eq!(ticker.ticks(), 0, "an idle ticker must not tick");

        let busy = ticker.busy();
        sleep(EPOCH_TICK * 20);
        let during = ticker.ticks();
        assert!(during >= 5, "{during}");
        drop(busy);

        sleep(EPOCH_TICK * 2);
        let after = ticker.ticks();
        sleep(EPOCH_TICK * 10);
        assert_eq!(ticker.ticks(), after, "it stops once nothing is running");
        assert!(after <= during + 2);

        // Nested guards keep it going until the last one is gone.
        let (a, b) = (ticker.busy(), ticker.busy());
        drop(a);
        let before = ticker.ticks();
        sleep(EPOCH_TICK * 10);
        assert!(ticker.ticks() > before);
        drop(b);
    }

    #[test]
    fn wasm_ticker_drop_stops_an_idle_thread_and_one_that_just_ran() {
        let engine = Engine::default();
        let weak = engine.weak();
        let idle = EpochTicker::start(&engine).unwrap();
        let used = EpochTicker::start(&engine).unwrap();
        drop(used.busy());
        drop(idle);
        drop(used);
        drop(engine);
        // Both threads held an engine handle; joined, they are gone.
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn wasm_deadline_covers_the_whole_time_plus_at_most_one_tick() {
        let limits = |ms| CallLimits {
            deadline: Duration::from_millis(ms),
            ..CallLimits::default()
        };
        assert_eq!(limits(50).deadline_ticks(Budget::Call), 11);
        assert_eq!(limits(51).deadline_ticks(Budget::Call), 12);
        assert_eq!(limits(0).deadline_ticks(Budget::Call), 1);
        assert_eq!(limits(50).deadline_ticks(Budget::Load), 101);
        assert_eq!(limits(50).deadline_ticks(Budget::Migration), 101);
    }

    #[test]
    fn wasm_memory_cap_is_a_total_over_all_memories() {
        let mut limiter = CallLimits {
            memory_bytes: 100,
            ..CallLimits::default()
        }
        .limiter();
        assert!(limiter.memory_growing(0, 60, None).unwrap());
        // A second memory: its own growth is small, the total is what counts.
        let err = limiter.memory_growing(0, 60, None).unwrap_err();
        assert!(err.to_string().contains("memory limit"), "{err}");
        assert!(limiter.memory_growing(60, 100, None).unwrap());
        assert!(limiter.memory_growing(100, 101, None).is_err());
    }
}
