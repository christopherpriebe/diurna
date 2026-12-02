//! The [`PluginRuntime`] trait: how the host calls a plugin, whatever it is
//! made of.

use std::any::Any;

use diurna_sdk::{
    Attachment, Context, Date, Field, FieldValue, Info, Invocation, Item, Owner, ParseInput,
    Prepared, Problem, Proposal, Reading, Stat, Stored, View, Warning,
};

use crate::logs::{Level, LogSink};
use crate::{validate, CallError};

/// One loaded plugin, behind which native and WASM plugins look the same
/// (see "Runtime" in `docs/plugin-architecture.md`).
///
/// A runtime is shared between threads: the app calls hooks synchronously
/// from a blocking thread pool, possibly for several plugins (or several
/// hooks of one plugin) at once, so implementations are `Send + Sync` and the
/// methods take `&self`. A runtime that wraps non-thread-safe state (a WASM
/// instance) guards it with its own lock.
///
/// Implementations call a hook only if the plugin's manifest declares it
/// ([`Info::provides`]); for any other hook they return an empty answer
/// without entering the plugin (an exported but undeclared interface is never
/// called).
///
/// Implementations must never panic or unwind across these methods, and must
/// return only output that passed [`validate`](crate::validate) for their
/// [`Info`]; callers rely on both. They do not track health: that is the
/// [`Registry`](crate::Registry)'s job, and callers go through it.
pub trait PluginRuntime: Send + Sync {
    /// The plugin's validated manifest, read once at construction.
    fn info(&self) -> &Info;

    /// Time that extension `extension_id` attaches to each of `items`, in one
    /// call: `result[i]` belongs to `items[i]`. `settings` are the plugin's
    /// settings with declared defaults merged in.
    ///
    /// `extension_id` must be one of the extensions the plugin declares in
    /// its [`Info`]; the [`Registry`](crate::Registry) checks that and
    /// answers with [`HostError::UnknownExtension`](crate::HostError)
    /// otherwise. Runtimes do not repeat the check.
    ///
    /// # Errors
    ///
    /// The failure of the call; [`CallError::InvalidOutput`] if the answer
    /// does not line up with `items` or an attachment fails validation.
    fn timing(
        &self,
        extension_id: &str,
        items: &[Item],
        settings: &[Field],
    ) -> Result<Vec<Vec<Attachment>>, CallError>;

    /// Proposals for the planning horizon.
    ///
    /// # Errors
    ///
    /// [`CallError::Plugin`] if the plugin returned an error, otherwise the
    /// failure of the call.
    fn plan(&self, ctx: &Context) -> Result<Vec<Proposal>, CallError>;

    /// Warnings about the items in the context, the days of the window or the
    /// plugin. `window` is the visible window `ctx` was built for, if any:
    /// together with the plugin's history ranges it bounds the days a warning
    /// may be about.
    ///
    /// # Errors
    ///
    /// The failure of the call; [`CallError::InvalidOutput`] if a warning
    /// fails [`validate::warnings`](crate::validate::warnings).
    fn check(&self, ctx: &Context, window: Option<(Date, Date)>)
        -> Result<Vec<Warning>, CallError>;

    /// Summary lines over the items in the context, for the range on screen.
    ///
    /// # Errors
    ///
    /// The failure of the call.
    fn summarize(&self, ctx: &Context, view: &View) -> Result<Vec<Stat>, CallError>;

    /// What is wrong with `field`, a value the user is writing to one of the
    /// plugin's own fields or settings (empty if nothing).
    ///
    /// # Errors
    ///
    /// The failure of the call.
    fn validate(&self, owner: &Owner, field: &Field) -> Result<Vec<Problem>, CallError>;

    /// The new form of each stored value whose kind no longer matches the
    /// declaration: `result[i]` is for `values[i]`, `None` keeps the value.
    ///
    /// A migration call: a runtime that limits what a call may use gives it
    /// the migration budget, a multiple of an ordinary call's (D38).
    ///
    /// # Errors
    ///
    /// The failure of the call; [`CallError::InvalidOutput`] if a result does
    /// not fit the field it is for.
    fn upgrade(&self, values: &[Stored]) -> Result<Vec<Option<FieldValue>>, CallError>;

    /// Readings of the quick-add text in `input`, for a plugin whose parse
    /// keywords the text contains (the app decides that; D55). Empty for a
    /// plugin that does not provide `parse`.
    ///
    /// # Errors
    ///
    /// The failure of the call; [`CallError::InvalidOutput`] if a reading
    /// fails [`validate::readings`](crate::validate::readings).
    fn parse(&self, input: &ParseInput) -> Result<Vec<Reading>, CallError>;

    /// What the command `inv.command` will do, with the edits to apply (D55).
    /// The outer result is the call; the inner one is the plugin's own answer: an
    /// `Err` is the plugin declining the command with a message for the user
    /// (nothing selected, nothing to do), which is not a failure of the
    /// plugin. A plugin that does not provide `command` declines.
    ///
    /// # Errors
    ///
    /// The failure of the call; [`CallError::InvalidOutput`] if the edits fail
    /// [`validate::prepared`](crate::validate::prepared), in which case the
    /// whole command is refused.
    fn prepare(&self, inv: &Invocation) -> Result<Result<Prepared, String>, CallError>;

    /// Like [`PluginRuntime::prepare`], for the reserved `upgrade` command
    /// (D56), whose context reaches the plugin's whole history: a runtime
    /// that limits what a call may use gives it the migration budget, a
    /// multiple of an ordinary call's (D38). The default is for runtimes
    /// without such limits, such as the native one: the same as `prepare`.
    ///
    /// # Errors
    ///
    /// As [`PluginRuntime::prepare`].
    fn prepare_migration(&self, inv: &Invocation) -> Result<Result<Prepared, String>, CallError> {
        self.prepare(inv)
    }
}

/// The message of a panic payload (`panic!("...")` carries a `&str` or a
/// `String`). Shared by the runtimes, which both turn a panic into
/// [`CallError::Panicked`].
pub(crate) fn panic_message(payload: &(dyn Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_owned()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "panic with a non-string payload".to_owned()
    }
}

/// The checks both runtimes make on the answer of a `plan` call of the plugin
/// described by `info`: the proposals are validated, then their plan fields
/// put into declared form.
///
/// # Errors
///
/// [`CallError::InvalidOutput`] as [`validate::proposals`].
pub(crate) fn finish_plan(
    info: &Info,
    mut proposals: Vec<Proposal>,
) -> Result<Vec<Proposal>, CallError> {
    validate::proposals(info, &proposals)?;
    validate::normalise_proposals(info, &mut proposals);
    Ok(proposals)
}

/// The checks both runtimes make on the answer of an `upgrade` call of the
/// plugin described by `info` for `values`: answers the host cannot accept
/// are dropped (kept as `None`) and each drop is logged to `sink` as a
/// warning of the plugin.
///
/// # Errors
///
/// [`CallError::InvalidOutput`] as [`validate::upgraded`].
pub(crate) fn finish_upgrade(
    info: &Info,
    sink: &dyn LogSink,
    values: &[Stored],
    mut answers: Vec<Option<FieldValue>>,
) -> Result<Vec<Option<FieldValue>>, CallError> {
    for message in validate::upgraded(info, values, &mut answers)? {
        sink.log(&info.id, Level::Warn, &message);
    }
    Ok(answers)
}

/// The checks both runtimes make on the answer of a `parse` call of the
/// plugin described by `info`: the readings are validated, then their plan
/// fields put into declared form.
///
/// # Errors
///
/// [`CallError::InvalidOutput`] as [`validate::readings`].
pub(crate) fn finish_parse(
    info: &Info,
    mut readings: Vec<Reading>,
) -> Result<Vec<Reading>, CallError> {
    validate::readings(info, &mut readings)?;
    Ok(readings)
}

/// The checks both runtimes make on the answer of a `prepare` call of the
/// plugin described by `info` for `inv`: the edits are validated as a whole
/// and put into declared form. A refusal by the plugin passes through, cut to
/// the string limit.
///
/// # Errors
///
/// [`CallError::InvalidOutput`] as [`validate::prepared`].
pub(crate) fn finish_prepare(
    info: &Info,
    inv: &Invocation,
    answer: Result<Prepared, String>,
) -> Result<Result<Prepared, String>, CallError> {
    match answer {
        Ok(mut prepared) => {
            validate::prepared(info, inv, &mut prepared)?;
            Ok(Ok(prepared))
        }
        Err(message) => Ok(Err(truncate_to(message, validate::MAX_STRING_BYTES))),
    }
}

/// `text` cut to at most `max` bytes on a character boundary.
fn truncate_to(mut text: String, max: usize) -> String {
    text.truncate(text.floor_char_boundary(max));
    text
}
