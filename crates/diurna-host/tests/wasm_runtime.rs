//! `WasmRuntime`: loads the sample component built from the tree, calls
//! every hook and compares the answers with the same plugin run natively;
//! rejects components that import more than the allowlist permits; and the
//! per-call limits (fuel, 200 ms deadline, 64 MB memory): a plugin that loops,
//! traps or allocates too much is degraded, others keep running, and it
//! recovers when it behaves again.
//!
//! Needs the target (`rustup target add wasm32-wasip2`); the tests fail with
//! that hint when it is missing, unless `DIURNA_SKIP_WASM=1` is set. The tests
//! that need no real plugin (bad components written as text) always run.

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{view, TimingOne};
use diurna_host::permissions::{report_unknown, unknown};
use diurna_host::{
    CallError, CallLimits, Contract, Health, Level, LogBuffer, LogLine, NativeRuntime,
    PluginRuntime, Registry, Reply, WasmEngine, WasmLoadError, WasmRuntime, CALL_DEADLINE,
    FUEL_PER_CALL, LOAD_BUDGET_FACTOR, MEMORY_LIMIT_BYTES,
};
use diurna_sample_plugin::Sample;
use diurna_sdk::prelude::*;

/// The sample built from the tree: a component of the whole `plugin` world.
/// `None` when `DIURNA_SKIP_WASM=1` and there is no target.
fn sample_component() -> Option<&'static [u8]> {
    diurna_wasm_build::build_plugin_cached("sample", "diurna_sample_plugin.wasm")
}

fn engine() -> WasmEngine {
    WasmEngine::new().unwrap()
}

/// The sample as a WASM runtime and natively, with their log buffers.
struct Pair {
    wasm: WasmRuntime,
    wasm_logs: LogBuffer,
    native: NativeRuntime<Sample>,
    native_logs: LogBuffer,
}

fn pair() -> Option<Pair> {
    let bytes = sample_component()?;
    let wasm_logs = LogBuffer::default();
    let native_logs = LogBuffer::default();
    Some(Pair {
        wasm: WasmRuntime::with_log_buffer(&engine(), bytes, &wasm_logs).unwrap(),
        native: NativeRuntime::<Sample>::with_log_buffer(&native_logs).unwrap(),
        wasm_logs,
        native_logs,
    })
}

fn today() -> Date {
    Date::new(2026, 10, 12).unwrap()
}

/// A task with every kind of plugin data, so the whole item conversion is
/// exercised (the sample ignores the data but the guest decodes it).
fn task(id: &str, minutes: i32) -> Item {
    let mut item = Item::new(
        id,
        "sample/task",
        "Task",
        today(),
        Span::new(540, 540 + minutes),
    );
    item.actual = Some(Span::new(545, 545 + minutes));
    item.occupied = Span::new(530, 540 + minutes);
    item.source = Some("sample:2026-10-12".into());
    item.data = vec![PluginData {
        plugin: "sample".into(),
        plan: vec![
            Field::new("effort", FieldValue::Number(3.0)),
            Field::new("note", FieldValue::Text("hi".into())),
            Field::new("dur", FieldValue::Duration(600)),
            Field::new("pick", FieldValue::Choice("a".into())),
            Field::new("flag", FieldValue::Flag(true)),
            Field::new("day", FieldValue::Day(today())),
            Field::new(
                "segs",
                FieldValue::Segments(vec![Segment {
                    label: "warm-up".into(),
                    minutes: 5,
                }]),
            ),
        ],
        actual: vec![Field::new("effort", FieldValue::Number(4.0))],
    }];
    item
}

fn ctx(items: Vec<Item>, settings: Vec<Field>) -> Context {
    Context::new(today(), 600, today().add_days(7).unwrap(), items, settings)
}

fn messages(lines: &[LogLine]) -> Vec<(Level, String)> {
    lines.iter().map(|l| (l.level, l.message.clone())).collect()
}

#[test]
fn wasm_runtime_unknown_permission_is_reported() {
    let Some(p) = pair() else { return };
    // The sample asks for a `net:` host (known, not granted yet) and for a
    // name no host knows; both are requested, only the second is unknown.
    assert_eq!(
        p.wasm.info().permissions,
        ["net:example.org", "sample:bogus"]
    );
    assert_eq!(unknown(p.wasm.info()), ["sample:bogus"]);
    assert_eq!(unknown(p.wasm.info()), unknown(p.native.info()));

    // Loading writes nothing: a runtime that is never registered (a losing
    // duplicate, a refused install) must not log into the plugin that holds
    // the id. The host reports once the plugin is registered.
    assert!(p.wasm_logs.lines("sample").is_empty());
    assert!(p.native_logs.lines("sample").is_empty());
    report_unknown(p.wasm.info(), &p.wasm_logs);
    let lines = p.wasm_logs.lines("sample");
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0].level, Level::Warn);
    assert!(
        lines[0].message.contains("`sample:bogus`") && lines[0].message.contains("not granted")
    );
}

#[test]
fn wasm_runtime_is_send_sync_and_object_safe() {
    let _: fn(WasmRuntime) -> Box<dyn PluginRuntime> = |rt| Box::new(rt);
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<WasmRuntime>();
    assert_send_sync::<WasmEngine>();
}

#[test]
fn wasm_runtime_plugin_errors_are_plugin_errors_and_the_instance_survives() {
    let Some(p) = pair() else { return };
    let failing = ctx(vec![], vec![Field::new("fail", FieldValue::Flag(true))]);
    assert_eq!(
        p.wasm.plan(&failing),
        Err(CallError::Plugin("sample plugin asked to fail".into()))
    );
    assert_eq!(p.wasm.plan(&failing), p.native.plan(&failing));
    assert_eq!(p.wasm.plan(&ctx(vec![], vec![])).unwrap().len(), 1);
}

#[test]
fn wasm_runtime_log_lines_reach_the_host_log_like_native_ones() {
    let Some(p) = pair() else { return };
    let c = ctx(vec![task("a", 30)], vec![]);
    let failing = ctx(vec![], vec![Field::new("fail", FieldValue::Flag(true))]);
    for rt in [&p.wasm as &dyn PluginRuntime, &p.native] {
        rt.timing_one("sample/buffer", &task("a", 30)).unwrap();
        rt.plan(&c).unwrap();
        let _ = rt.plan(&failing);
    }
    let wasm = messages(&p.wasm_logs.lines("sample"));
    assert_eq!(wasm, messages(&p.native_logs.lines("sample")));
    assert_eq!(
        wasm,
        [
            (Level::Debug, "timing sample/buffer for a".to_owned()),
            (Level::Info, "planning from 1 items".to_owned()),
            (Level::Error, "the fail setting is on".to_owned()),
        ]
    );
}

#[test]
fn wasm_runtime_calls_from_many_threads_are_serialised_and_correct() {
    let Some(p) = pair() else { return };
    let rt = Arc::new(p.wasm);
    let handles: Vec<_> = (0..4)
        .map(|n| {
            let rt = Arc::clone(&rt);
            std::thread::spawn(move || {
                for _ in 0..5 {
                    let c = ctx((0..n).map(|i| task(&format!("t{i}"), 30)).collect(), vec![]);
                    let stats = rt.summarize(&c, &view()).unwrap();
                    assert_eq!(stats, [Stat::new("Tasks", n.to_string())]);
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
}

#[test]
fn wasm_runtime_registers_next_to_native_plugins() {
    let Some(p) = pair() else { return };
    let registry = Registry::new();
    registry.register(common::native::<common::Good>()).unwrap();
    registry.register(p.wasm).unwrap();
    assert_eq!(registry.list().len(), 2);
    assert_eq!(registry.info("sample").unwrap().name, "Sample");
    let outcome = registry.plan("sample", 0, &ctx(vec![], vec![])).unwrap();
    assert!(!outcome.stale);
    assert_eq!(outcome.value.len(), 1);
    assert!(!registry.plan("good", 0, &common::ctx()).unwrap().stale);
}

#[test]
fn wasm_runtime_trap_is_panicked_and_the_next_call_reinstantiates() {
    let Some(p) = pair() else { return };
    let panicking = ctx(vec![], vec![Field::new("panic", FieldValue::Flag(true))]);
    let err = p.wasm.plan(&panicking).unwrap_err();
    // Only the trap's cause: no wasm backtrace.
    assert!(
        matches!(&err, CallError::Panicked(m) if m.contains("unreachable") && !m.contains("wasm backtrace")),
        "{err:?}"
    );
    // The panic message arrives in the plugin's log as a warning.
    let warnings: Vec<_> = p
        .wasm_logs
        .lines("sample")
        .into_iter()
        .filter(|l| l.level == Level::Warn)
        .collect();
    assert!(
        warnings
            .iter()
            .any(|l| l.message.contains("asked to panic")),
        "{warnings:?}"
    );
    // A trapped instance cannot be entered again; the runtime starts a new one.
    let ok = ctx(vec![task("a", 30)], vec![]);
    assert_eq!(p.wasm.plan(&ok), p.native.plan(&ok));
    assert!(p.wasm.plan(&panicking).is_err());
    assert_eq!(
        p.wasm.summarize(&ok, &view()).unwrap(),
        [Stat::new("Tasks", "1")]
    );
}

#[test]
fn wasm_runtime_a_sleeping_plugin_returns_at_once() {
    let Some(p) = pair() else { return };
    let sleeping = ctx(vec![], vec![Field::new("sleep", FieldValue::Flag(true))]);
    // On a thread, so a regression (a real sleep) fails the test quickly
    // instead of hanging it.
    let (done, answer) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = done.send(p.wasm.plan(&sleeping));
    });
    let plan = answer
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("the plugin's sleep must not wait");
    assert_eq!(plan.unwrap().len(), 1);
}

#[test]
fn wasm_runtime_loads_from_a_file() {
    let Some(bytes) = sample_component() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.wasm");
    std::fs::write(&path, bytes).unwrap();
    let rt = WasmRuntime::load_file(&engine(), &path, Arc::new(LogBuffer::default())).unwrap();
    assert_eq!(rt.info().id, "sample");
    let missing = WasmRuntime::load_file(
        &engine(),
        &dir.path().join("nope.wasm"),
        Arc::new(LogBuffer::default()),
    );
    assert!(matches!(missing, Err(WasmLoadError::Read { .. })));
}

#[test]
fn wasm_runtime_rejects_a_component_importing_the_filesystem() {
    let bad = r#"(component (import "wasi:filesystem/types@0.2.6" (instance)))"#;
    let err = load_text(bad).err().unwrap();
    assert_eq!(
        err,
        WasmLoadError::DisallowedImports(vec!["wasi:filesystem/types@0.2.6".to_owned()])
    );
    assert!(err.to_string().contains("wasi:filesystem/types@0.2.6"));
}

#[test]
fn wasm_runtime_rejects_allowed_interfaces_at_unsupported_versions() {
    let bad = r#"(component (import "wasi:io/streams@0.3.0" (instance)))"#;
    assert!(matches!(
        load_text(bad),
        Err(WasmLoadError::DisallowedImports(names)) if names == ["wasi:io/streams@0.3.0"]
    ));
}

#[test]
fn wasm_runtime_rejects_a_component_of_another_world() {
    assert!(matches!(
        load_text("(component)"),
        Err(WasmLoadError::Instantiate(_))
    ));
}

#[test]
fn wasm_runtime_rejects_bytes_that_are_not_a_component() {
    let result = WasmRuntime::load(&engine(), b"not wasm", Arc::new(LogBuffer::default()));
    assert!(matches!(result, Err(WasmLoadError::Compile(_))));
}

/// Loads a component written in the text format (the `wat` feature is on for
/// tests).
fn load_text(wat: &str) -> Result<WasmRuntime, WasmLoadError> {
    WasmRuntime::load(&engine(), wat.as_bytes(), Arc::new(LogBuffer::default()))
}

// --- limits and failures -----------------------------------------------------

/// Fuel so generous that only the deadline can stop a loop.
const PLENTY_OF_FUEL: u64 = u64::MAX / 2;

/// The sample loaded into an engine with `limits`.
fn sample_with(limits: CallLimits) -> Option<WasmRuntime> {
    let bytes = sample_component()?;
    let engine = WasmEngine::with_limits(limits).unwrap();
    Some(WasmRuntime::load(&engine, bytes, Arc::new(LogBuffer::default())).unwrap())
}

/// A planning context with one flag setting on.
fn with_flag(key: &str) -> Context {
    ctx(vec![], vec![Field::new(key, FieldValue::Flag(true))])
}

#[test]
fn wasm_limits_defaults_are_the_documented_ones() {
    let limits = CallLimits::default();
    assert_eq!(limits.fuel, FUEL_PER_CALL);
    assert_eq!(limits.deadline, CALL_DEADLINE);
    assert_eq!(limits.deadline, Duration::from_millis(200));
    assert_eq!(limits.memory_bytes, MEMORY_LIMIT_BYTES);
    assert_eq!(MEMORY_LIMIT_BYTES, 64 * 1024 * 1024);
}

#[test]
fn wasm_limits_ordinary_calls_use_a_small_fraction_of_the_fuel() {
    // The sample, built like the app builds plugins (the optimised `plugin`
    // profile), spends about 1.7 million on a hundred-item `check`; a tenth of
    // the budget is several times that. The wider claim, for every in-tree
    // plugin and over months of history, is `plugin_headroom.rs`.
    let limits = CallLimits {
        fuel: FUEL_PER_CALL / 10,
        ..CallLimits::default()
    };
    let Some(rt) = sample_with(limits) else {
        return;
    };
    let items: Vec<Item> = (0..100).map(|i| task(&format!("t{i}"), 30)).collect();
    let c = ctx(items, vec![]);
    rt.plan(&c).unwrap();
    rt.check(&c, None).unwrap();
    assert_eq!(
        rt.summarize(&c, &view()).unwrap(),
        [Stat::new("Tasks", "100")]
    );
    rt.timing_one("sample/buffer", &task("a", 30)).unwrap();
}

#[test]
fn wasm_limits_an_endless_loop_is_stopped_by_fuel_or_the_deadline() {
    let Some(rt) = sample_with(CallLimits::default()) else {
        return;
    };
    let started = Instant::now();
    let err = rt.plan(&with_flag("loop")).unwrap_err();
    assert!(
        matches!(err, CallError::OutOfFuel | CallError::Timeout),
        "{err:?}"
    );
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn wasm_limits_a_loop_with_plenty_of_fuel_hits_the_deadline() {
    let Some(rt) = sample_with(CallLimits {
        fuel: PLENTY_OF_FUEL,
        ..CallLimits::default()
    }) else {
        return;
    };
    let started = Instant::now();
    assert_eq!(rt.plan(&with_flag("loop")), Err(CallError::Timeout));
    let took = started.elapsed();
    assert!(took >= CALL_DEADLINE, "{took:?}");
    assert!(took < Duration::from_secs(2), "{took:?}");
}

#[test]
fn wasm_limits_a_loop_with_little_fuel_and_time_to_spare_runs_out_of_fuel() {
    let Some(rt) = sample_with(CallLimits {
        fuel: 5_000_000,
        deadline: Duration::from_secs(60),
        ..CallLimits::default()
    }) else {
        return;
    };
    assert_eq!(rt.plan(&with_flag("loop")), Err(CallError::OutOfFuel));
    // The budget is refilled for the next call.
    assert_eq!(rt.plan(&ctx(vec![], vec![])).unwrap().len(), 1);
    assert_eq!(rt.plan(&ctx(vec![], vec![])).unwrap().len(), 1);
}

/// A hundred-item window: `check` on it costs the checked-in sample (built
/// for release, size-optimised) about 1.7 million fuel, measured by bisection.
fn window_of_100() -> Context {
    ctx(
        (0..100).map(|i| task(&format!("t{i}"), 30)).collect(),
        vec![],
    )
}

#[test]
fn wasm_limits_fuel_is_refilled_before_every_call_on_a_live_instance() {
    // One call costs ~1.7M; a budget of 2.6M (1.5x) covers one call but not
    // two, so the third call below only succeeds if each call starts with a
    // full budget again.
    let Some(rt) = sample_with(CallLimits {
        fuel: 2_600_000,
        deadline: Duration::from_secs(60),
        ..CallLimits::default()
    }) else {
        return;
    };
    let c = window_of_100();
    for _ in 0..3 {
        rt.check(&c, None).unwrap();
    }
    // And the budget is real: well under one call's cost is not enough.
    let Some(starved) = sample_with(CallLimits {
        fuel: 1_000_000,
        deadline: Duration::from_secs(60),
        ..CallLimits::default()
    }) else {
        return;
    };
    assert_eq!(starved.check(&c, None), Err(CallError::OutOfFuel));
}

#[test]
fn wasm_limits_the_deadline_is_set_before_every_call_on_a_live_instance() {
    // Loading arms the live instance with the load budget: LOAD_BUDGET_FACTOR
    // times one call's deadline (2.5 s here). The epoch only advances during
    // a call, so without per-call arming the instance would time out once its
    // calls have run for that long in total. Calls that together run for one
    // and a half load budgets must all succeed, because each call arms its
    // own deadline.
    //
    // A single call must stay far below the deadline even on a loaded
    // machine, or the test would fail for the wrong reason: a 120-item
    // `check` takes a few milliseconds, a fiftieth of the 250 ms deadline,
    // and still spans epoch ticks (5 ms) when the machine is slow.
    let deadline = Duration::from_millis(250);
    let Some(rt) = sample_with(CallLimits {
        fuel: PLENTY_OF_FUEL,
        deadline,
        ..CallLimits::default()
    }) else {
        return;
    };
    let c = ctx(
        (0..120).map(|i| task(&format!("t{i}"), 30)).collect(),
        vec![],
    );
    let load_budget = deadline * LOAD_BUDGET_FACTOR;
    let started = Instant::now();
    while started.elapsed() < load_budget * 3 / 2 {
        rt.check(&c, None).unwrap();
    }
}

#[test]
fn wasm_limits_an_oversize_allocation_traps_naming_the_limit() {
    let Some(rt) = sample_with(CallLimits::default()) else {
        return;
    };
    let err = rt.plan(&with_flag("alloc")).unwrap_err();
    assert!(
        matches!(&err, CallError::Panicked(m) if m.contains("memory")),
        "{err:?}"
    );
    assert_eq!(rt.plan(&ctx(vec![], vec![])).unwrap().len(), 1);
}

/// What a failing trigger should look like to the registry.
struct Trigger {
    flag: &'static str,
    /// Whether `error` is the expected kind of failure.
    expected: fn(&str) -> bool,
}

const TRIGGERS: [Trigger; 3] = [
    Trigger {
        flag: "loop",
        expected: |e| e.contains("fuel") || e.contains("timed out"),
    },
    Trigger {
        flag: "panic",
        expected: |e| e.contains("panicked"),
    },
    Trigger {
        flag: "alloc",
        expected: |e| e.contains("memory"),
    },
];

#[test]
fn wasm_limits_a_failing_plugin_is_degraded_and_others_keep_running() {
    for trigger in TRIGGERS {
        let Some(rt) = sample_with(CallLimits::default()) else {
            return;
        };
        let registry = Registry::new();
        registry.register(common::native::<common::Good>()).unwrap();
        registry.register(rt).unwrap();
        let good_plan = || registry.plan("good", 0, &common::ctx()).unwrap();
        let before = good_plan();
        assert!(!before.stale);

        // Fail: stale (nothing good yet), degraded, with the cause.
        let failed = registry
            .plan("sample", 1, &with_flag(trigger.flag))
            .unwrap();
        assert!(failed.stale, "{}", trigger.flag);
        let error = failed.error.unwrap();
        assert!((trigger.expected)(&error), "{}: {error}", trigger.flag);
        let health = registry.health("sample").unwrap();
        assert!(
            matches!(
                health,
                Health::Degraded {
                    consecutive_failures: 1,
                    ..
                }
            ),
            "{}: {health:?}",
            trigger.flag
        );

        // The neighbour is unaffected, before and after.
        let after = good_plan();
        assert_eq!(after, before, "{}", trigger.flag);
        assert_eq!(
            registry
                .check("good", 2, &common::ctx(), None)
                .unwrap()
                .value
                .len(),
            1
        );

        // Trigger off: the plugin re-instantiates and is healthy again.
        let ok = registry.plan("sample", 3, &ctx(vec![], vec![])).unwrap();
        assert!(!ok.stale, "{}: {:?}", trigger.flag, ok.error);
        assert_eq!(ok.value.len(), 1);
        assert_eq!(registry.health("sample").unwrap(), Health::Healthy);
        let stats = registry
            .summarize("sample", 4, &ctx(vec![task("a", 30)], vec![]), &view())
            .unwrap();
        assert_eq!(stats.value, [Stat::new("Tasks", "1")]);
    }
}

#[test]
fn wasm_limits_repeated_failures_pause_the_plugin_but_not_its_neighbours() {
    let Some(rt) = sample_with(CallLimits::default()) else {
        return;
    };
    let registry = Registry::new();
    registry.register(common::native::<common::Good>()).unwrap();
    registry.register(rt).unwrap();
    for n in 0..3 {
        registry.plan("sample", n, &with_flag("alloc")).unwrap();
    }
    assert!(registry.health("sample").unwrap().is_paused());
    assert!(!registry.plan("good", 9, &common::ctx()).unwrap().stale);
    registry.re_enable("sample").unwrap();
    assert!(
        !registry
            .plan("sample", 10, &ctx(vec![], vec![]))
            .unwrap()
            .stale
    );
}

#[test]
fn wasm_limits_engines_come_and_go_without_hanging() {
    // Each engine has a ticker thread that is joined when its last handle goes.
    for _ in 0..20 {
        drop(WasmEngine::new().unwrap());
    }
}

#[test]
fn wasm_limits_a_runtime_keeps_the_deadline_after_its_engine_handle_is_dropped() {
    let Some(bytes) = sample_component() else {
        return;
    };
    let rt = {
        let engine = WasmEngine::with_limits(CallLimits {
            fuel: PLENTY_OF_FUEL,
            ..CallLimits::default()
        })
        .unwrap();
        WasmRuntime::load(&engine, bytes, Arc::new(LogBuffer::default())).unwrap()
        // The engine handle is gone here; the runtime keeps the ticker alive.
    };
    // On a thread, so a ticker that stopped (an unbounded loop) fails the
    // test after the timeout instead of hanging it.
    let (done, answer) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = done.send(rt.plan(&with_flag("loop")));
    });
    let result = answer
        .recv_timeout(Duration::from_secs(10))
        .expect("the deadline must still fire");
    assert_eq!(result, Err(CallError::Timeout));
}

// --- the plugin built from the tree, optional exports, other contracts ----

use common::base_component::{
    self, base_component, base_component_with_planner, burner_component, BURNER_ANSWER,
};

#[test]
fn wasm_runtime_sample_answers_like_the_native_plugin_on_every_hook() {
    let Some(bytes) = sample_component() else {
        return;
    };
    let inspection = WasmRuntime::inspect(&engine(), bytes).unwrap();
    assert_eq!(inspection.contract, Contract::V0_2);
    assert_eq!(inspection.contract_version, "0.2.0");
    let logs = LogBuffer::default();
    let wasm = WasmRuntime::with_log_buffer(&engine(), bytes, &logs).unwrap();
    let native = NativeRuntime::<Sample>::with_log_buffer(&LogBuffer::default()).unwrap();
    assert_eq!(wasm.info(), native.info());
    assert_eq!(wasm.info().id, "sample");

    let c = ctx(
        vec![task("a", 180), task("b", 30)],
        vec![Field::new("max_minutes", FieldValue::Number(60.0))],
    );
    let (wasm, native): (&dyn PluginRuntime, &dyn PluginRuntime) = (&wasm, &native);
    let plan = wasm.plan(&c).unwrap();
    assert_eq!(plan, native.plan(&c).unwrap());
    assert_eq!(plan[0].key, "sample:2026-10-12");
    let check = wasm.check(&c, None).unwrap();
    assert_eq!(check, native.check(&c, None).unwrap());
    assert_eq!(check.len(), 1);
    // A view other than the week of today reaches the plugin.
    let month = View {
        kind: ViewKind::Month,
        start: today(),
        end: today().add_days(30).unwrap(),
    };
    assert_eq!(
        wasm.summarize(&c, &month).unwrap(),
        native.summarize(&c, &month).unwrap()
    );
    // Batched timing: all items in one call, one answer each, with settings.
    let items = [task("a", 180), task("b", 30)];
    let batch = wasm.timing("sample/buffer", &items, &[]).unwrap();
    assert_eq!(batch, native.timing("sample/buffer", &items, &[]).unwrap());
    assert_eq!(batch.len(), 2);
    let timing = wasm.timing_one("sample/buffer", &items[0]).unwrap();
    assert_eq!(
        timing,
        native.timing_one("sample/buffer", &items[0]).unwrap()
    );
    assert_eq!(timing, [Attachment::new("Buffer", Span::new(530, 540))]);
    // The sample declares no `validate` hook: that interface is exported but
    // never called.
    let field = Field::new("k", FieldValue::Number(1.0));
    assert_eq!(wasm.validate(&Owner::Setting, &field), Ok(vec![]));
}

#[test]
fn wasm_runtime_0_2_sample_command_and_parser_run_through_the_registry() {
    let Some(bytes) = sample_component() else {
        return;
    };
    let registry = Registry::new();
    registry
        .register(WasmRuntime::with_log_buffer(&engine(), bytes, &LogBuffer::default()).unwrap())
        .unwrap();
    let info = registry.info("sample").unwrap();
    assert_eq!(info.commands[0].id, "add-tag");
    assert_eq!(info.parse_keywords, ["sample"]);

    // The command sees the collection it is given and puts a new entry.
    let mut store = diurna_store::Store::open_in_memory().unwrap();
    let rules = diurna_store::CollectionRules::new(Vec::<String>::new(), 100);
    store
        .put_collection_entry(
            "sample",
            "sample/tags",
            &rules,
            None,
            &[Field::new("label", FieldValue::Text("Tag 1".into()))],
        )
        .unwrap();
    let moment = diurna_host::Moment {
        today: today(),
        now: 600,
        now_ms: 0,
    };
    let built = diurna_host::ContextBuilder::new(&registry, &store)
        .command_context(moment, &[], "sample", None)
        .unwrap();
    let inv = Invocation {
        command: "add-tag".into(),
        item: None,
        day: None,
        ctx: built.context,
    };
    let Reply::Done(Ok(prepared)) = registry.prepare("sample", 0, &inv).unwrap() else {
        panic!("the command was not prepared");
    };
    assert_eq!(prepared.summary, "Add the tag \"Tag 2\"");
    assert_eq!(prepared.details, ["1 tags so far"]);
    let [Edit::PutEntry(put)] = prepared.edits.as_slice() else {
        panic!("{:?}", prepared.edits);
    };
    assert_eq!(put.collection, "sample/tags");
    assert_eq!(put.fields[0].value, FieldValue::Text("Tag 2".into()));
    // Unknown commands are declined by the plugin, not counted as a failure.
    let unknown = Invocation {
        command: "nope".into(),
        ..inv
    };
    assert!(matches!(
        registry.prepare("sample", 0, &unknown).unwrap(),
        Reply::Done(Err(_))
    ));
    assert_eq!(registry.health("sample").unwrap(), Health::Healthy);

    // The parser reads the keyword and takes the core's time.
    let input = ParseInput {
        text: "sample review 2pm".into(),
        today: today(),
        now: 600,
        selected: today(),
        core: CoreReading {
            date: today(),
            planned: Some(Span::new(840, 900)),
            words: vec!["sample".into(), "review".into()],
        },
        settings: vec![],
    };
    let Reply::Done(readings) = registry.parse("sample", 0, &input).unwrap() else {
        panic!("not parsed");
    };
    assert_eq!(readings.len(), 1);
    assert_eq!(readings[0].title, "review");
    assert_eq!(readings[0].planned, Some(Span::new(840, 900)));
    assert_eq!(readings[0].plan[0].value, FieldValue::Number(5.0));
}

#[test]
fn wasm_runtime_0_2_every_kind_of_edit_crosses_the_wit_boundary() {
    let Some(bytes) = sample_component() else {
        return;
    };
    let wasm = WasmRuntime::with_log_buffer(&engine(), bytes, &LogBuffer::default()).unwrap();
    let native = NativeRuntime::<Sample>::with_log_buffer(&LogBuffer::default()).unwrap();
    let item = task("a", 30);
    let inv = Invocation {
        command: "all-edits".into(),
        item: Some(item.clone()),
        day: None,
        ctx: ctx(vec![item], vec![]),
    };

    let Ok(Ok(over_wit)) = wasm.prepare(&inv) else {
        panic!("the component's answer was refused");
    };
    let Ok(Ok(direct)) = native.prepare(&inv) else {
        panic!("the native answer was refused");
    };
    // The same edits, field for field, after a trip through the WIT types and
    // the host's validation.
    assert_eq!(over_wit, direct);
    assert_eq!(over_wit.summary, "Every kind of edit");
    assert_eq!(over_wit.details, ["One of each"]);
    let kinds: Vec<&str> = over_wit
        .edits
        .iter()
        .map(|e| match e {
            Edit::SetField(_) => "set-field",
            Edit::ClearField(_) => "clear-field",
            Edit::SetSetting(_) => "set-setting",
            Edit::ClearSetting(_) => "clear-setting",
            Edit::PutEntry(_) => "put-entry",
            Edit::DeleteEntry(_) => "delete-entry",
            Edit::CreateItem(_) => "create-item",
            Edit::LogActual(_) => "log-actual",
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "set-field",
            "clear-field",
            "set-setting",
            "clear-setting",
            "put-entry",
            "delete-entry",
            "create-item",
            "log-actual"
        ]
    );
    let Edit::CreateItem(made) = &over_wit.edits[6] else {
        panic!("the seventh edit creates an item");
    };
    assert_eq!(
        (made.key.as_str(), made.planned),
        ("all", Span::new(600, 630))
    );
    assert_eq!(made.plan[0].value, FieldValue::Number(2.0));
    let Edit::LogActual(log) = &over_wit.edits[7] else {
        panic!("the last edit logs an actual");
    };
    assert_eq!(
        (log.item_id.as_str(), log.actual),
        ("a", Span::new(540, 600))
    );
    let Edit::SetField(set) = &over_wit.edits[0] else {
        panic!("the first edit sets a field");
    };
    assert_eq!(set.phase, Phase::Plan);

    // Without an item the plugin declines, and that crosses the boundary too.
    let none = Invocation { item: None, ..inv };
    assert_eq!(
        wasm.prepare(&none),
        Ok(Err("Select an item first.".to_owned()))
    );
}

#[test]
fn wasm_runtime_0_2_plugin_receives_its_collection_snapshot() {
    let Some(bytes) = sample_component() else {
        return;
    };
    let logs = LogBuffer::default();
    let registry = Registry::new();
    registry
        .register(WasmRuntime::with_log_buffer(&engine(), bytes, &logs).unwrap())
        .unwrap();
    assert_eq!(registry.collection("sample/tags").unwrap().plugin, "sample");

    // Entries in a real store reach the component through the context.
    let mut store = diurna_store::Store::open_in_memory().unwrap();
    let rules = diurna_store::CollectionRules::new(Vec::<String>::new(), 100);
    for label in ["alpha", "beta"] {
        let fields = [Field::new("label", FieldValue::Text(label.into()))];
        store
            .put_collection_entry("sample", "sample/tags", &rules, None, &fields)
            .unwrap();
    }
    let moment = diurna_host::Moment {
        today: today(),
        now: 600,
        now_ms: 0,
    };
    let built = diurna_host::ContextBuilder::new(&registry, &store)
        .pass_for(
            moment,
            &[],
            &diurna_host::PassRequest {
                summarize: &["sample"],
                ..Default::default()
            },
        )
        .unwrap();
    let context = built.summarize_context("sample").unwrap().context;
    assert_eq!(context.collections[0].entries.len(), 2);
    let stats = registry.summarize("sample", 0, &context, &view()).unwrap();
    assert!(!stats.stale, "{:?}", stats.error);
    assert!(
        stats
            .value
            .iter()
            .any(|s| s.label == "Tags" && s.value == "alpha, beta"),
        "{:?}",
        stats.value
    );
}

#[test]
fn wasm_runtime_0_2_missing_optional_export_is_not_provided() {
    // Only `manifest` is required: no planner, rules, stats, ... exported.
    let bare = base_component("bare", &[]);
    let inspection = WasmRuntime::inspect(&engine(), &bare).unwrap();
    assert_eq!(inspection.contract, Contract::V0_2);
    assert_eq!(inspection.exports, ["diurna:plugin/manifest@0.2.0"]);
    assert!(inspection.info.hooks.is_empty());

    let rt = WasmRuntime::load(&engine(), &bare, Arc::new(LogBuffer::default())).unwrap();
    assert_eq!(rt.info().id, "bare");
    // Every hook is simply not provided: empty answers, health untouched.
    let c = ctx(vec![task("a", 30)], vec![]);
    assert_eq!(rt.plan(&c), Ok(vec![]));
    assert_eq!(rt.check(&c, None), Ok(vec![]));
    assert_eq!(rt.summarize(&c, &view()), Ok(vec![]));
    assert_eq!(rt.timing("bare/x", &[task("a", 30)], &[]), Ok(vec![vec![]]));
    let field = Field::new("k", FieldValue::Number(1.0));
    assert_eq!(rt.validate(&Owner::Setting, &field), Ok(vec![]));
    assert_eq!(rt.upgrade(&[]), Ok(vec![]));

    let registry = Registry::new();
    registry.register(rt).unwrap();
    assert!(!registry.plan("bare", 0, &c).unwrap().stale);
    assert_eq!(registry.health("bare").unwrap(), Health::Healthy);
}

#[test]
fn wasm_runtime_declared_hook_not_exported_is_refused() {
    for (hook, name, interface) in [
        (base_component::PLAN, "plan", "diurna:plugin/planner@0.2.x"),
        (base_component::CHECK, "check", "diurna:plugin/rules@0.2.x"),
        (
            base_component::SUMMARIZE,
            "summarize",
            "diurna:plugin/stats@0.2.x",
        ),
        (
            base_component::TIMING,
            "timing",
            "diurna:plugin/extension@0.2.x",
        ),
        (
            base_component::VALIDATE,
            "validate",
            "diurna:plugin/validator@0.2.x",
        ),
        (
            base_component::UPGRADE,
            "upgrade",
            "diurna:plugin/migrate@0.2.x",
        ),
        (base_component::PARSE, "parse", "diurna:plugin/parser@0.2.x"),
        (
            base_component::COMMAND,
            "command",
            "diurna:plugin/commands@0.2.x",
        ),
    ] {
        let liar = base_component("liar", &[hook]);
        let expected = WasmLoadError::HookNotExported {
            hook: name,
            interface: interface.to_owned(),
        };
        let loaded = WasmRuntime::load(&engine(), &liar, Arc::new(LogBuffer::default()));
        assert_eq!(loaded.err(), Some(expected.clone()), "{name}");
        assert_eq!(WasmRuntime::inspect(&engine(), &liar).err(), Some(expected));
    }
}

/// The 0.1 contract is gone (D66): a component whose `manifest` export is at
/// 0.1.0, the smallest one that tells, is refused by `load` and `inspect` alike
/// with the message that names the version the host does load.
#[test]
fn wasm_rejects_a_0_1_component() {
    let component = r#"(component
        (instance $manifest)
        (export "diurna:plugin/manifest@0.1.0" (instance $manifest)))"#;
    let expected = WasmLoadError::UnsupportedContract("0.1.0".to_owned());
    assert_eq!(load_text(component).err(), Some(expected.clone()));
    assert_eq!(
        WasmRuntime::inspect(&engine(), component.as_bytes()).err(),
        Some(expected.clone())
    );
    assert_eq!(
        expected.to_string(),
        "contract 0.1.0 unsupported; this host loads 0.2"
    );

    // A real 0.1 plugin also imports the 0.1 host interface; the contract is
    // still what the error names, not the import.
    let importing = r#"(component
        (import "diurna:plugin/host@0.1.0" (instance))
        (instance $manifest)
        (export "diurna:plugin/manifest@0.1.0" (instance $manifest)))"#;
    assert_eq!(load_text(importing).err(), Some(expected));
}

#[test]
fn wasm_runtime_other_contract_versions_are_unsupported() {
    for version in ["0.3.0", "1.0.0", "0.0.1"] {
        let text = format!(
            r#"(component (instance $i) (export "diurna:plugin/manifest@{version}" (instance $i)))"#
        );
        let err = load_text(&text).err().unwrap();
        assert_eq!(err, WasmLoadError::UnsupportedContract(version.to_owned()));
        assert_eq!(
            err.to_string(),
            format!("contract {version} unsupported; this host loads 0.2")
        );
    }
}

#[test]
fn wasm_runtime_exported_but_undeclared_interface_is_never_called() {
    // The component exports `planner`, whose `plan` fails when called, but its
    // manifest declares no hook.
    let bytes = base_component_with_planner("quiet", &[]);
    let inspection = WasmRuntime::inspect(&engine(), &bytes).unwrap();
    assert!(inspection
        .exports
        .contains(&"diurna:plugin/planner@0.2.0".to_owned()));
    assert!(inspection.info.hooks.is_empty());

    let rt = WasmRuntime::load(&engine(), &bytes, Arc::new(LogBuffer::default())).unwrap();
    let c = ctx(vec![], vec![]);
    assert_eq!(rt.plan(&c), Ok(vec![]), "never entered");
    let registry = Registry::new();
    registry.register(rt).unwrap();
    let outcome = registry.plan("quiet", 0, &c).unwrap();
    assert!(!outcome.stale && outcome.value.is_empty());
    assert_eq!(registry.health("quiet").unwrap(), Health::Healthy);

    // Declared, the same interface is called (and here fails as scripted).
    let declared = base_component_with_planner("loud", &[base_component::PLAN]);
    let rt = WasmRuntime::load(&engine(), &declared, Arc::new(LogBuffer::default())).unwrap();
    assert_eq!(
        rt.plan(&c),
        Err(CallError::Plugin(base_component::PLANNER_ANSWER.to_owned()))
    );
}

// --- the migration budget (M4-09) ---------------------------------------------

/// Loop iterations the burner runs per hook call: about 1.2 million fuel (6
/// instructions an iteration), more than a call budget of
/// [`BURNER_CALL_FUEL`], less than ten of them, far more than ten of
/// [`BURNER_TOO_LITTLE`].
const BURNER_ITERATIONS: u32 = 200_000;
/// A call's fuel that the burner overruns but ten times it covers.
const BURNER_CALL_FUEL: u64 = 300_000;
/// A call's fuel that the burner overruns even ten times over.
const BURNER_TOO_LITTLE: u64 = 30_000;

/// The burner under `fuel` per call and a deadline that never fires.
fn burner(fuel: u64) -> WasmRuntime {
    let engine = WasmEngine::with_limits(CallLimits {
        fuel,
        deadline: Duration::from_secs(60),
        ..CallLimits::default()
    })
    .unwrap();
    let bytes = burner_component("burner", BURNER_ITERATIONS);
    WasmRuntime::load(&engine, &bytes, Arc::new(LogBuffer::default())).unwrap()
}

/// The reserved `upgrade` command on an empty context.
fn upgrade_invocation() -> Invocation {
    Invocation {
        command: "upgrade".into(),
        item: None,
        day: None,
        ctx: ctx(vec![], vec![]),
    }
}

/// One stored setting value for the `upgrade` hook.
fn one_stored() -> Stored {
    Stored {
        owner: Owner::Setting,
        key: "k".into(),
        value: FieldValue::Number(1.0),
    }
}

#[test]
fn upgrade_command_uses_the_migration_budget() {
    let rt = burner(BURNER_CALL_FUEL);
    let inv = upgrade_invocation();
    // An ordinary call is stopped by the call budget ...
    assert_eq!(rt.prepare(&inv), Err(CallError::OutOfFuel));
    // ... the migration call of the very same plugin fits the larger one ...
    assert_eq!(
        rt.prepare_migration(&inv),
        Ok(Err(BURNER_ANSWER.to_owned()))
    );
    // ... the value `upgrade` hook is a migration call, too ...
    assert_eq!(rt.upgrade(&[one_stored()]), Ok(vec![None]));
    // ... and neither leaves the instance on the larger budget.
    assert_eq!(rt.prepare(&inv), Err(CallError::OutOfFuel));
    assert_eq!(
        rt.prepare_migration(&inv),
        Ok(Err(BURNER_ANSWER.to_owned()))
    );

    // The migration budget is a multiple, not unlimited.
    let starved = burner(BURNER_TOO_LITTLE);
    assert_eq!(starved.prepare_migration(&inv), Err(CallError::OutOfFuel));
    assert_eq!(starved.upgrade(&[one_stored()]), Err(CallError::OutOfFuel));
}

#[test]
fn migration_calls_through_the_registry_use_the_migration_budget() {
    let registry = Registry::new();
    registry.register(burner(BURNER_CALL_FUEL)).unwrap();
    let inv = upgrade_invocation();
    assert!(matches!(
        registry.prepare("burner", 0, &inv).unwrap(),
        Reply::Failed(_)
    ));
    assert_eq!(
        registry.prepare_migration("burner", 1, &inv).unwrap(),
        Reply::Done(Err(BURNER_ANSWER.to_owned()))
    );
    assert_eq!(
        registry.upgrade("burner", 2, &[one_stored()]).unwrap(),
        Reply::Done(vec![None])
    );
}

#[test]
fn migration_failures_are_logged_but_never_pause_the_plugin() {
    let log = LogBuffer::default();
    let registry = Registry::with_failure_log(log.clone());
    registry.register(burner(BURNER_TOO_LITTLE)).unwrap();
    let inv = upgrade_invocation();
    for at in 0..2 * u64::from(diurna_host::MAX_CONSECUTIVE_FAILURES) {
        let Reply::Failed(message) = registry.prepare_migration("burner", at, &inv).unwrap() else {
            panic!("the migration command should have run out of fuel");
        };
        assert!(message.contains("fuel"), "{message}");
        assert!(matches!(
            registry.upgrade("burner", at, &[one_stored()]).unwrap(),
            Reply::Failed(_)
        ));
    }
    // Twelve failures: still healthy, still asked, and every one logged.
    assert_eq!(registry.health("burner").unwrap(), Health::Healthy);
    assert!(matches!(
        registry.prepare_migration("burner", 99, &inv).unwrap(),
        Reply::Failed(_)
    ));
    let lines = log.lines("burner");
    assert_eq!(lines.len(), 13, "{lines:?}");
    assert!(
        lines.iter().all(|l| l.level == Level::Warn && !l.paused),
        "{lines:?}"
    );
    let hooks: Vec<_> = lines.iter().filter_map(|l| l.hook.as_deref()).collect();
    assert!(
        hooks.contains(&"command") && hooks.contains(&"upgrade"),
        "{hooks:?}"
    );

    // Failures of ordinary calls of the same plugin still pause it.
    for at in 0..diurna_host::MAX_CONSECUTIVE_FAILURES {
        registry.prepare("burner", u64::from(at), &inv).unwrap();
    }
    assert!(registry.health("burner").unwrap().is_paused());
    assert_eq!(
        registry.prepare_migration("burner", 100, &inv).unwrap(),
        Reply::Skipped
    );
}

#[test]
fn a_successful_migration_call_does_not_end_the_failure_streak_of_ordinary_commands() {
    let registry = Registry::new();
    registry.register(burner(BURNER_CALL_FUEL)).unwrap();
    let inv = upgrade_invocation();
    for at in 0..2 {
        assert!(matches!(
            registry.prepare("burner", at, &inv).unwrap(),
            Reply::Failed(_)
        ));
    }
    // The migration call of the same hook succeeds in between ...
    assert_eq!(
        registry.prepare_migration("burner", 2, &inv).unwrap(),
        Reply::Done(Err(BURNER_ANSWER.to_owned()))
    );
    assert_eq!(registry.health("burner").unwrap().consecutive_failures(), 2);
    // ... so the third ordinary failure is still the third in a row.
    assert!(matches!(
        registry.prepare("burner", 3, &inv).unwrap(),
        Reply::Failed(_)
    ));
    assert!(registry.health("burner").unwrap().is_paused());
}
