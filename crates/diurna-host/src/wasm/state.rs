//! What the host gives a WASM plugin: the per-instance store data, the
//! deny-all WASI context (DECISIONS D36) and the `host` interface.

use std::sync::Arc;

use wasmtime::component::{HasData, Linker, Resource, ResourceTable};
use wasmtime::ResourceLimiter;
use wasmtime_wasi::cli::{IsTerminal, StdoutStream};
use wasmtime_wasi::p2::bindings::clocks::monotonic_clock;
use wasmtime_wasi::p2::pipe::MemoryOutputPipe;
use wasmtime_wasi::p2::{subscribe, DynPollable, OutputStream, Pollable, StreamResult};
use wasmtime_wasi::{
    async_trait, HostMonotonicClock, HostWallClock, WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView,
};

use super::bindings::v02::diurna::plugin::{host as host_v02, types as types_v02};
use super::convert::v02;
use super::limits::{CallLimits, Limiter};
use crate::logs::{truncate_message, LogSink, MAX_LOG_MESSAGE_BYTES};
use crate::Level;

/// The seed every plugin sees from `wasi:random/insecure-seed`, so that a
/// plugin's `HashMap` iteration order, and with it its output, is the same on
/// every run and every machine.
const INSECURE_SEED: u128 = 0x0d1a_7a5e_ed00_c0ff_ee01_u128;

/// The data of one plugin's wasmtime `Store`: its WASI context, resource
/// table and log destination.
///
/// It also holds the instance's resource limiter: the store hands memory,
/// table and instance requests to [`State::limiter`]. Fuel and the deadline
/// live on the `Store` itself.
pub(crate) struct State {
    wasi: WasiCtx,
    table: ResourceTable,
    plugin_id: Arc<str>,
    sink: Arc<dyn LogSink>,
    limiter: Limiter,
}

impl State {
    /// A fresh state for plugin `plugin_id`, logging to `sink`, whose
    /// resources are capped by `limits`.
    pub(crate) fn new(plugin_id: Arc<str>, sink: Arc<dyn LogSink>, limits: &CallLimits) -> Self {
        State {
            wasi: deny_all_wasi(&plugin_id, &sink),
            table: ResourceTable::new(),
            plugin_id,
            sink,
            limiter: limits.limiter(),
        }
    }

    /// The store's resource limiter (`Store::limiter`).
    pub(crate) fn limiter(&mut self) -> &mut dyn ResourceLimiter {
        &mut self.limiter
    }
}

impl WasiView for State {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
    }
}

impl types_v02::Host for State {}

impl State {
    /// A `host.log` call.
    fn log(&self, level: Level, message: &str) {
        self.sink
            .log(&self.plugin_id, level, truncate_message(message));
    }
}

impl host_v02::Host for State {
    fn log(&mut self, level: host_v02::Level, message: String) {
        State::log(self, v02::level_to_sdk(level), &message);
    }
}

/// The WASI context of D36: nothing to read or reach.
///
/// The builder starts with no preopened directories, environment, arguments
/// or network (socket address checks deny everything, name lookup is off) and
/// an empty stdin; this fixes the rest: stdout and stderr go to the plugin's
/// log, the clocks always read the same instant and the insecure random seed
/// is constant. Randomness from `wasi:random/random` is not importable (the
/// import allowlist leaves it out), so its generator keeps the default.
fn deny_all_wasi(plugin_id: &Arc<str>, sink: &Arc<dyn LogSink>) -> WasiCtx {
    WasiCtxBuilder::new()
        .stdout(LogStream::new(plugin_id, sink, Level::Info))
        .stderr(LogStream::new(plugin_id, sink, Level::Warn))
        .wall_clock(FixedWallClock)
        .monotonic_clock(FixedMonotonicClock)
        .insecure_random_seed(INSECURE_SEED)
        .allow_tcp(false)
        .allow_udp(false)
        .allow_ip_name_lookup(false)
        .build()
}

/// A wall clock that always reads the Unix epoch.
struct FixedWallClock;

impl HostWallClock for FixedWallClock {
    fn resolution(&self) -> std::time::Duration {
        std::time::Duration::from_secs(1)
    }

    fn now(&self) -> std::time::Duration {
        std::time::Duration::ZERO
    }
}

/// Resolution, in nanoseconds, of the fixed monotonic clock.
const CLOCK_RESOLUTION_NS: u64 = 1_000_000_000;

/// A monotonic clock that always reads zero.
struct FixedMonotonicClock;

impl HostMonotonicClock for FixedMonotonicClock {
    fn resolution(&self) -> u64 {
        CLOCK_RESOLUTION_NS
    }

    fn now(&self) -> u64 {
        0
    }
}

/// A pollable that is always ready.
struct Ready;

#[async_trait]
impl Pollable for Ready {
    async fn ready(&mut self) {}
}

/// `wasi:clocks/monotonic-clock` for plugins: time stands still (`now` is 0)
/// and every timer is already due, so `std::thread::sleep` returns at once
/// instead of blocking in host code, where an epoch deadline cannot reach
/// it (DECISIONS D36). wasmtime-wasi's own version waits in real time.
struct ReadyClock<'a> {
    table: &'a mut ResourceTable,
}

impl ReadyClock<'_> {
    fn ready_pollable(&mut self) -> wasmtime::Result<Resource<DynPollable>> {
        let ready = self.table.push(Ready)?;
        subscribe(self.table, ready)
    }
}

impl monotonic_clock::Host for ReadyClock<'_> {
    fn now(&mut self) -> wasmtime::Result<monotonic_clock::Instant> {
        Ok(0)
    }

    fn resolution(&mut self) -> wasmtime::Result<monotonic_clock::Duration> {
        Ok(CLOCK_RESOLUTION_NS)
    }

    fn subscribe_instant(
        &mut self,
        _when: monotonic_clock::Instant,
    ) -> wasmtime::Result<Resource<DynPollable>> {
        self.ready_pollable()
    }

    fn subscribe_duration(
        &mut self,
        _duration: monotonic_clock::Duration,
    ) -> wasmtime::Result<Resource<DynPollable>> {
        self.ready_pollable()
    }
}

struct HasReadyClock;

impl HasData for HasReadyClock {
    type Data<'a> = ReadyClock<'a>;
}

/// Replaces the monotonic clock that `add_to_linker_sync` linked with
/// [`ReadyClock`].
pub(crate) fn shadow_clock(linker: &mut Linker<State>) -> wasmtime::Result<()> {
    linker.allow_shadowing(true);
    let result =
        monotonic_clock::add_to_linker::<State, HasReadyClock>(linker, |state| ReadyClock {
            table: &mut state.table,
        });
    linker.allow_shadowing(false);
    result
}

/// Stdout or stderr of a plugin: every line it writes becomes a log line.
#[derive(Clone)]
struct LogStream {
    plugin_id: Arc<str>,
    sink: Arc<dyn LogSink>,
    level: Level,
}

impl LogStream {
    fn new(plugin_id: &Arc<str>, sink: &Arc<dyn LogSink>, level: Level) -> Self {
        LogStream {
            plugin_id: Arc::clone(plugin_id),
            sink: Arc::clone(sink),
            level,
        }
    }
}

impl IsTerminal for LogStream {
    fn is_terminal(&self) -> bool {
        false
    }
}

impl StdoutStream for LogStream {
    /// Not used: [`StdoutStream::p2_stream`] is overridden, and the plugin
    /// world only reaches WASI through preview 2. A closed pipe stands in.
    fn async_stream(&self) -> Box<dyn tokio::io::AsyncWrite + Send + Sync> {
        Box::new(MemoryOutputPipe::new(0))
    }

    fn p2_stream(&self) -> Box<dyn OutputStream> {
        Box::new(LineWriter {
            target: self.clone(),
            pending: Vec::new(),
        })
    }
}

/// Splits what a plugin writes into lines and passes each to the log. Output
/// without a newline waits for one or for a flush; a line
/// longer than [`MAX_LOG_MESSAGE_BYTES`] is split.
struct LineWriter {
    target: LogStream,
    pending: Vec<u8>,
}

impl LineWriter {
    fn emit(&mut self, mut line: &[u8]) {
        if let Some(stripped) = line.strip_suffix(b"\n") {
            line = stripped;
        }
        if line.is_empty() {
            return;
        }
        let text = String::from_utf8_lossy(line);
        self.target.sink.log(
            &self.target.plugin_id,
            self.target.level,
            truncate_message(&text),
        );
    }

    fn emit_pending(&mut self) {
        let pending = std::mem::take(&mut self.pending);
        self.emit(&pending);
    }
}

#[async_trait]
impl Pollable for LineWriter {
    async fn ready(&mut self) {}
}

impl OutputStream for LineWriter {
    fn write(&mut self, bytes: bytes::Bytes) -> StreamResult<()> {
        for chunk in bytes.split_inclusive(|b| *b == b'\n') {
            self.pending.extend_from_slice(chunk);
            // A line longer than a log message is passed on in pieces
            // instead of growing without bound.
            while self.pending.len() > MAX_LOG_MESSAGE_BYTES {
                // Cut before the byte at MAX unless it continues a character.
                let mut at = MAX_LOG_MESSAGE_BYTES;
                while at > 0 && self.pending[at] & 0xC0 == 0x80 {
                    at -= 1;
                }
                let rest = self.pending.split_off(at.max(1));
                self.emit_pending();
                self.pending = rest;
            }
            if chunk.ends_with(b"\n") {
                self.emit_pending();
            }
        }
        Ok(())
    }

    fn flush(&mut self) -> StreamResult<()> {
        self.emit_pending();
        Ok(())
    }

    fn check_write(&mut self) -> StreamResult<usize> {
        Ok(MAX_LOG_MESSAGE_BYTES)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LogBuffer;

    fn writer(buffer: &LogBuffer, level: Level) -> Box<dyn OutputStream> {
        let sink: Arc<dyn LogSink> = Arc::new(buffer.clone());
        LogStream::new(&Arc::from("p"), &sink, level).p2_stream()
    }

    fn lines(buffer: &LogBuffer) -> Vec<(Level, String)> {
        buffer
            .lines("p")
            .into_iter()
            .map(|l| (l.level, l.message))
            .collect()
    }

    #[test]
    fn wasm_stdio_lines_become_log_lines() {
        let buffer = LogBuffer::default();
        let mut out = writer(&buffer, Level::Info);
        out.write(bytes::Bytes::from_static(b"one\ntw")).unwrap();
        assert_eq!(lines(&buffer), [(Level::Info, "one".to_owned())]);
        out.write(bytes::Bytes::from_static(b"o\n\nthree")).unwrap();
        out.flush().unwrap();
        let got: Vec<_> = lines(&buffer).into_iter().map(|(_, m)| m).collect();
        assert_eq!(got, ["one", "two", "three"]);
    }

    #[test]
    fn wasm_stdio_stderr_is_a_warning_and_long_lines_are_cut() {
        let buffer = LogBuffer::default();
        let mut err = writer(&buffer, Level::Warn);
        err.write(bytes::Bytes::from(vec![b'x'; MAX_LOG_MESSAGE_BYTES + 10]))
            .unwrap();
        err.flush().unwrap();
        let got = lines(&buffer);
        assert!(got.iter().all(|(level, _)| *level == Level::Warn));
        assert_eq!(got[0].1.len(), MAX_LOG_MESSAGE_BYTES);
        assert_eq!(got[1].1.len(), 10);
    }

    #[test]
    fn wasm_stdio_long_lines_split_at_character_boundaries() {
        let buffer = LogBuffer::default();
        let mut out = writer(&buffer, Level::Info);
        // Two-byte characters, so a cut at the limit would fall inside one.
        let text = "é".repeat(MAX_LOG_MESSAGE_BYTES);
        out.write(bytes::Bytes::from(text.clone().into_bytes()))
            .unwrap();
        out.flush().unwrap();
        let got: Vec<_> = lines(&buffer).into_iter().map(|(_, m)| m).collect();
        assert!(got.len() >= 2);
        assert!(got
            .iter()
            .all(|m| !m.contains('\u{fffd}') && m.len() <= MAX_LOG_MESSAGE_BYTES));
        assert_eq!(got.concat(), text);
    }

    #[test]
    fn wasm_clocks_always_read_the_same_instant() {
        assert_eq!(FixedWallClock.now(), FixedWallClock.now());
        assert_eq!(FixedMonotonicClock.now(), 0);
        assert_eq!(FixedMonotonicClock.resolution(), CLOCK_RESOLUTION_NS);
    }
}
