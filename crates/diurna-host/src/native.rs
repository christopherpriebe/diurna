//! [`NativeRuntime`]: runs a [`Plugin`] linked into the host binary.

use std::marker::PhantomData;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;

use diurna_sdk::log::with_sink;
use diurna_sdk::{
    Attachment, Context, Date, Field, FieldValue, Hook, Info, Invocation, Item, Owner, ParseInput,
    Plugin, Prepared, Problem, Proposal, Reading, Stat, Stored, View, Warning,
};

use crate::logs::{truncate_message, LogBuffer, LogSink};
use crate::runtime::{finish_parse, finish_plan, finish_prepare, finish_upgrade, panic_message};
use crate::{validate, CallError, HostError, PluginRuntime};

/// Runs the built-in plugin `P` natively.
///
/// - [`NativeRuntime::new`] calls [`Plugin::manifest`] (`describe` with the
///   declared hooks) once and validates the
///   result; the manifest is kept for the runtime's lifetime.
/// - Each hook runs inside [`catch_unwind`], so a panic becomes
///   [`CallError::Panicked`] instead of unwinding into the host. (The default
///   panic hook still prints the panic message to stderr.)
/// - `log` calls made by the hook reach the [`LogSink`] given at
///   construction, tagged with the plugin's id and cut to
///   [`MAX_LOG_MESSAGE_BYTES`](crate::MAX_LOG_MESSAGE_BYTES).
/// - Output is checked with the [`validate`] module before it is returned.
///
/// A hook is called only if the manifest declares it ([`Info::provides`],
/// from [`Plugin::HOOKS`]); the others contribute nothing. `timing` is meant
/// for extensions the plugin declares; the [`Registry`](crate::Registry)
/// checks that before calling. The runtime itself passes the id on unchecked.
///
/// A native call cannot be interrupted, so [`CallError::Timeout`] and
/// [`CallError::OutOfFuel`] are never returned; a plugin that loops forever
/// blocks its pool thread. That is acceptable for built-ins the project
/// ships; third-party plugins run under WASM, where both limits apply.
pub struct NativeRuntime<P: Plugin> {
    info: Info,
    sink: Arc<dyn LogSink>,
    plugin: PhantomData<fn() -> P>,
}

impl<P: Plugin> NativeRuntime<P> {
    /// Loads plugin `P`, sending its log messages to `sink`.
    ///
    /// # Errors
    ///
    /// [`HostError::DescribePanicked`] if `describe` panics, and
    /// [`HostError::InvalidManifest`] if the manifest fails
    /// [`Info::validate`].
    pub fn new(sink: Arc<dyn LogSink>) -> Result<Self, HostError> {
        let info = catch_unwind(P::manifest)
            .map_err(|payload| HostError::DescribePanicked(panic_message(payload.as_ref())))?;
        info.validate()?;
        Ok(NativeRuntime {
            info,
            sink,
            plugin: PhantomData,
        })
    }

    /// Like [`NativeRuntime::new`], logging into `buffer`.
    ///
    /// # Errors
    ///
    /// As [`NativeRuntime::new`].
    pub fn with_log_buffer(buffer: &LogBuffer) -> Result<Self, HostError> {
        Self::new(Arc::new(buffer.clone()))
    }

    /// Runs `hook` with logging routed to the sink, turning a panic into an
    /// error.
    fn guarded<R>(&self, hook: impl FnOnce() -> R) -> Result<R, CallError> {
        let sink = Arc::clone(&self.sink);
        let id = self.info.id.clone();
        catch_unwind(AssertUnwindSafe(|| {
            with_sink(
                move |level, message| sink.log(&id, level, truncate_message(message)),
                hook,
            )
        }))
        .map_err(|payload| CallError::Panicked(panic_message(payload.as_ref())))
    }
}

impl<P: Plugin> PluginRuntime for NativeRuntime<P> {
    fn info(&self) -> &Info {
        &self.info
    }

    fn timing(
        &self,
        extension_id: &str,
        items: &[Item],
        settings: &[Field],
    ) -> Result<Vec<Vec<Attachment>>, CallError> {
        if !self.info.provides(Hook::Timing) {
            return Ok(vec![Vec::new(); items.len()]);
        }
        let out = self.guarded(|| {
            items
                .iter()
                .map(|item| P::timing(extension_id, item, settings))
                .collect::<Vec<_>>()
        })?;
        validate::timing(items.len(), &out)?;
        Ok(out)
    }

    fn plan(&self, ctx: &Context) -> Result<Vec<Proposal>, CallError> {
        if !self.info.provides(Hook::Plan) {
            return Ok(Vec::new());
        }
        let out = self.guarded(|| P::plan(ctx))?.map_err(CallError::Plugin)?;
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
        let out = self.guarded(|| P::check(ctx))?;
        validate::warnings(&self.info, ctx, window, &out)?;
        Ok(out)
    }

    fn summarize(&self, ctx: &Context, view: &View) -> Result<Vec<Stat>, CallError> {
        if !self.info.provides(Hook::Summarize) {
            return Ok(Vec::new());
        }
        let out = self.guarded(|| P::summarize(ctx, view))?;
        validate::stats(&out)?;
        Ok(out)
    }

    fn validate(&self, owner: &Owner, field: &Field) -> Result<Vec<Problem>, CallError> {
        if !self.info.provides(Hook::Validate) {
            return Ok(Vec::new());
        }
        let out = self.guarded(|| P::validate(owner, field))?;
        validate::problems(&out)?;
        Ok(out)
    }

    fn upgrade(&self, values: &[Stored]) -> Result<Vec<Option<FieldValue>>, CallError> {
        if !self.info.provides(Hook::Upgrade) || values.is_empty() {
            return Ok(vec![None; values.len()]);
        }
        let out = self.guarded(|| P::upgrade(values))?;
        finish_upgrade(&self.info, self.sink.as_ref(), values, out)
    }

    fn parse(&self, input: &ParseInput) -> Result<Vec<Reading>, CallError> {
        if !self.info.provides(Hook::Parse) {
            return Ok(Vec::new());
        }
        let out = self.guarded(|| P::parse(input))?;
        finish_parse(&self.info, out)
    }

    fn prepare(&self, inv: &Invocation) -> Result<Result<Prepared, String>, CallError> {
        if !self.info.provides(Hook::Command) {
            return Ok(Err(format!(
                "plugin `{}` provides no commands",
                self.info.id
            )));
        }
        let out = self.guarded(|| P::prepare(inv))?;
        finish_prepare(&self.info, inv, out)
    }
}
