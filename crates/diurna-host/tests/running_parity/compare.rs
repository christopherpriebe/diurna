//! Comparing the two sides and reporting how long the WASM calls took.

use std::fmt::Debug;
use std::time::{Duration, Instant};

use diurna_host::CallError;

/// Asserts both sides gave the same list, entry by entry, printing the
/// differing entries pretty-printed.
pub fn same<T: Debug + PartialEq>(what: &str, wasm: &[T], native: &[T]) {
    assert_eq!(
        wasm.len(),
        native.len(),
        "{what}: different counts\nwasm: {wasm:#?}\nnative: {native:#?}"
    );
    for (i, (w, n)) in wasm.iter().zip(native).enumerate() {
        assert!(
            w == n,
            "{what}[{i}] differs\nwasm:   {w:#?}\nnative: {n:#?}"
        );
    }
}

/// The time the slowest WASM call took, per hook, over a run.
#[derive(Default)]
pub struct Slowest(Vec<(String, Duration)>);

impl Slowest {
    /// Records one call. The runtime itself enforces the deadline (a call
    /// over it fails with `CallError::Timeout`, which `wasm_call` turns into
    /// a failure), so the time is only for the report: it includes making the
    /// instance and, with tests running in parallel, waiting for the others.
    pub fn note(&mut self, what: &str, took: Duration) {
        self.0.push((what.to_owned(), took));
    }

    /// Prints the slowest call (visible with `--nocapture`).
    pub fn report(&self, hook: &str) {
        if let Some((what, took)) = self.0.iter().max_by_key(|(_, t)| *t) {
            eprintln!(
                "{hook}: {} WASM calls, slowest {took:?} ({what})",
                self.0.len()
            );
        }
    }
}

/// Calls `f` on the WASM side, failing the test on any `CallError`, and
/// returns the answer and the time it took.
pub fn wasm_call<T>(what: &str, f: impl FnOnce() -> Result<T, CallError>) -> (T, Duration) {
    let start = Instant::now();
    let answer = f();
    let took = start.elapsed();
    match answer {
        Ok(v) => (v, took),
        Err(e) => panic!("{what}: WASM call failed: {e:?}"),
    }
}

/// Unwraps the answer of a native call, failing the test on any `CallError`.
pub fn native_call<T>(what: &str, answer: Result<T, CallError>) -> T {
    match answer {
        Ok(v) => v,
        Err(e) => panic!("{what}: native call failed: {e:?}"),
    }
}
