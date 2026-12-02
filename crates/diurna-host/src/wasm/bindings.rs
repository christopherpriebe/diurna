//! The generated bindings of the contract the host loads, and the live
//! instance that holds its exports.
//!
//! [`v02`] is `diurna:plugin@0.2.0` (`wit/diurna-plugin.wit`). Only `manifest`
//! is required; the other interfaces are looked up one by one
//! (`<Interface>::GuestIndices`), so a component without `planner` or
//! `validator` still loads and simply does not provide that hook.
//!
//! [`Indices`] is what `prepare` looks up once per component and [`Bound`] what
//! an instance holds. Every [`Bound`] method takes the input already lowered
//! to the contract's types (the `lower_*` functions, which the runtime calls
//! before it arms the deadline) and returns SDK types. A future contract gets
//! its own bindings module and its own `Indices`/`Bound` pair, chosen in
//! `prepare` by the detected contract.

use diurna_sdk::{
    Attachment, Context, Field, FieldValue, Hook, Info, Invocation, Item, Owner, ParseInput,
    Prepared, Problem, Proposal, Reading, Stat, Stored, View, Warning,
};
use wasmtime::component::{Instance, InstancePre};
use wasmtime::Store;

use super::convert::ConvertError;
use super::state::State;

/// The current contract, 0.2.
#[allow(missing_docs, clippy::all, unused)]
pub(super) mod v02 {
    wasmtime::component::bindgen!({
        world: "plugin",
        path: "../../wit",
    });
}

use v02::exports::diurna::plugin::{
    commands, extension, manifest, migrate, parser, planner, rules, stats, validator,
};

/// A WIT `context`, the input of `plan`, `check` and `summarize`.
pub(super) type WitContext = v02::diurna::plugin::types::Context;

/// The input of `timing`, in the contract's types.
pub(super) struct TimingInput {
    /// The items to time.
    items: Vec<v02::diurna::plugin::types::Item>,
    /// The settings handed to the extension.
    settings: Vec<v02::diurna::plugin::types::Field>,
}

/// Lowers a host context to its WIT form. Runs before the call's deadline is
/// armed: marshalling a big history is host work, not plugin time.
pub(super) fn lower_context(ctx: &Context) -> WitContext {
    WitContext::from(ctx.clone())
}

/// Lowers the input of `timing`; see [`lower_context`].
pub(super) fn lower_timing(items: &[Item], settings: &[Field]) -> TimingInput {
    TimingInput {
        items: items.iter().cloned().map(Into::into).collect(),
        settings: settings.iter().cloned().map(Into::into).collect(),
    }
}

/// Lowers the input of `validate`; see [`lower_context`].
pub(super) fn lower_validate(
    owner: &Owner,
    field: &Field,
) -> (validator::Owner, v02::diurna::plugin::types::Field) {
    (validator::Owner::from(owner.clone()), field.clone().into())
}

/// Lowers the input of `upgrade`; see [`lower_context`].
pub(super) fn lower_upgrade(values: &[Stored]) -> Vec<migrate::Stored> {
    values.iter().cloned().map(Into::into).collect()
}

/// Lowers the input of `parse`; see [`lower_context`].
pub(super) fn lower_parse(input: &ParseInput) -> parser::ParseInput {
    parser::ParseInput::from(input.clone())
}

/// Lowers the input of `prepare`; see [`lower_context`].
pub(super) fn lower_invocation(inv: &Invocation) -> commands::Invocation {
    commands::Invocation::from(inv.clone())
}

/// Lowers the view of `summarize`; see [`lower_context`].
pub(super) fn lower_view(view: &View) -> stats::View {
    stats::View::from(*view)
}

/// How a `plan` call can fail besides trapping.
pub(super) enum PlanFailure {
    /// `plan` returned an error for the user.
    Plugin(String),
    /// The answer holds something the host cannot read (a malformed date).
    Output(ConvertError),
}

impl From<ConvertError> for PlanFailure {
    fn from(e: ConvertError) -> Self {
        PlanFailure::Output(e)
    }
}

/// The exports of one live instance: `manifest` is required, the rest is
/// whatever the component exports.
pub(super) struct Bound {
    manifest: manifest::Guest,
    extension: Option<extension::Guest>,
    planner: Option<planner::Guest>,
    rules: Option<rules::Guest>,
    stats: Option<stats::Guest>,
    validator: Option<validator::Guest>,
    migrate: Option<migrate::Guest>,
    parser: Option<parser::Guest>,
    commands: Option<commands::Guest>,
}

/// The lookups behind [`Bound`], made once per component.
#[derive(Clone)]
pub(super) struct Indices {
    manifest: manifest::GuestIndices,
    extension: Option<extension::GuestIndices>,
    planner: Option<planner::GuestIndices>,
    rules: Option<rules::GuestIndices>,
    stats: Option<stats::GuestIndices>,
    validator: Option<validator::GuestIndices>,
    migrate: Option<migrate::GuestIndices>,
    parser: Option<parser::GuestIndices>,
    commands: Option<commands::GuestIndices>,
}

/// An optional interface's lookup: absent is `None`. An interface that is
/// exported but wrong (it lacks a function of the contract) is an error, so a
/// malformed export is refused at load instead of being taken for a missing
/// one.
fn optional<T>(lookup: wasmtime::Result<T>) -> wasmtime::Result<Option<T>> {
    match lookup {
        Ok(found) => Ok(Some(found)),
        Err(e) if is_missing_interface(&e) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Whether `error` is the generated lookup's "no exported instance named ..."
/// (the interface is not exported at all).
fn is_missing_interface(error: &wasmtime::Error) -> bool {
    error
        .to_string()
        .starts_with("no exported instance named `")
}

impl Indices {
    /// Looks the interfaces up; a missing optional one is `None`, a missing
    /// `manifest` or a malformed optional interface is the error.
    pub(super) fn new(pre: &InstancePre<State>) -> wasmtime::Result<Self> {
        Ok(Indices {
            manifest: manifest::GuestIndices::new(pre)?,
            extension: optional(extension::GuestIndices::new(pre))?,
            planner: optional(planner::GuestIndices::new(pre))?,
            rules: optional(rules::GuestIndices::new(pre))?,
            stats: optional(stats::GuestIndices::new(pre))?,
            validator: optional(validator::GuestIndices::new(pre))?,
            migrate: optional(migrate::GuestIndices::new(pre))?,
            parser: optional(parser::GuestIndices::new(pre))?,
            commands: optional(commands::GuestIndices::new(pre))?,
        })
    }

    /// Type-checks the exports of `instance` and loads them.
    pub(super) fn load(
        &self,
        store: &mut Store<State>,
        instance: &Instance,
    ) -> wasmtime::Result<Bound> {
        // An interface the component does not export stays `None`.
        macro_rules! load_optional {
            ($field:ident) => {
                self.$field
                    .as_ref()
                    .map(|indices| indices.load(&mut *store, instance))
                    .transpose()?
            };
        }
        Ok(Bound {
            manifest: self.manifest.load(&mut *store, instance)?,
            extension: load_optional!(extension),
            planner: load_optional!(planner),
            rules: load_optional!(rules),
            stats: load_optional!(stats),
            validator: load_optional!(validator),
            migrate: load_optional!(migrate),
            parser: load_optional!(parser),
            commands: load_optional!(commands),
        })
    }
}

/// The error for a hook whose interface the component does not export; the
/// runtime never calls such a hook (load refuses a manifest that declares it).
fn not_exported(interface: &str) -> wasmtime::Error {
    wasmtime::Error::msg(format!("the component does not export `{interface}`"))
}

impl Bound {
    /// Calls `describe`.
    pub(super) fn describe(
        &self,
        store: &mut Store<State>,
    ) -> wasmtime::Result<Result<Info, ConvertError>> {
        Ok(Info::try_from(self.manifest.call_describe(store)?))
    }

    /// Calls `timing` for all of `items`.
    pub(super) fn timing(
        &self,
        store: &mut Store<State>,
        extension_id: &str,
        input: &TimingInput,
    ) -> wasmtime::Result<Vec<Vec<Attachment>>> {
        let guest = self
            .extension
            .as_ref()
            .ok_or_else(|| not_exported(Hook::Timing.interface()))?;
        let out = guest.call_timing(store, extension_id, &input.items, &input.settings)?;
        Ok(out
            .into_iter()
            .map(|list| list.into_iter().map(Into::into).collect())
            .collect())
    }

    /// Calls `plan`.
    pub(super) fn plan(
        &self,
        store: &mut Store<State>,
        wit: &WitContext,
    ) -> wasmtime::Result<Result<Vec<Proposal>, PlanFailure>> {
        let guest = self
            .planner
            .as_ref()
            .ok_or_else(|| not_exported(Hook::Plan.interface()))?;
        Ok(match guest.call_plan(store, wit)? {
            Ok(list) => list
                .into_iter()
                .map(Proposal::try_from)
                .collect::<Result<_, _>>()
                .map_err(PlanFailure::from),
            Err(message) => Err(PlanFailure::Plugin(message)),
        })
    }

    /// Calls `check`.
    pub(super) fn check(
        &self,
        store: &mut Store<State>,
        wit: &WitContext,
    ) -> wasmtime::Result<Result<Vec<Warning>, ConvertError>> {
        let guest = self
            .rules
            .as_ref()
            .ok_or_else(|| not_exported(Hook::Check.interface()))?;
        Ok(guest
            .call_check(store, wit)?
            .into_iter()
            .map(Warning::try_from)
            .collect())
    }

    /// Calls `summarize`.
    pub(super) fn summarize(
        &self,
        store: &mut Store<State>,
        wit: &WitContext,
        view: &stats::View,
    ) -> wasmtime::Result<Vec<Stat>> {
        let guest = self
            .stats
            .as_ref()
            .ok_or_else(|| not_exported(Hook::Summarize.interface()))?;
        let out = guest.call_summarize(store, wit, view)?;
        Ok(out.into_iter().map(Into::into).collect())
    }

    /// Calls `validate`.
    pub(super) fn validate(
        &self,
        store: &mut Store<State>,
        owner: &validator::Owner,
        field: &v02::diurna::plugin::types::Field,
    ) -> wasmtime::Result<Vec<Problem>> {
        let guest = self
            .validator
            .as_ref()
            .ok_or_else(|| not_exported(Hook::Validate.interface()))?;
        let out = guest.call_validate(store, owner, field)?;
        Ok(out.into_iter().map(Into::into).collect())
    }

    /// Calls `upgrade`.
    pub(super) fn upgrade(
        &self,
        store: &mut Store<State>,
        wit: &[migrate::Stored],
    ) -> wasmtime::Result<Result<Vec<Option<FieldValue>>, ConvertError>> {
        let guest = self
            .migrate
            .as_ref()
            .ok_or_else(|| not_exported(Hook::Upgrade.interface()))?;
        let out = guest.call_upgrade(store, wit)?;
        Ok(out
            .into_iter()
            .map(|v| v.map(FieldValue::try_from).transpose())
            .collect())
    }

    /// Calls `parse`.
    pub(super) fn parse(
        &self,
        store: &mut Store<State>,
        input: &parser::ParseInput,
    ) -> wasmtime::Result<Result<Vec<Reading>, ConvertError>> {
        let guest = self
            .parser
            .as_ref()
            .ok_or_else(|| not_exported(Hook::Parse.interface()))?;
        let out = guest.call_parse(store, input)?;
        Ok(out.into_iter().map(Reading::try_from).collect())
    }

    /// Calls `prepare`.
    pub(super) fn prepare(
        &self,
        store: &mut Store<State>,
        inv: &commands::Invocation,
    ) -> wasmtime::Result<Result<Result<Prepared, String>, ConvertError>> {
        let guest = self
            .commands
            .as_ref()
            .ok_or_else(|| not_exported(Hook::Command.interface()))?;
        let out = guest.call_prepare(store, inv)?;
        Ok(match out {
            Ok(prepared) => Prepared::try_from(prepared).map(Ok),
            Err(message) => Ok(Err(message)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wasm_optional_interface_lookup_tells_missing_from_malformed() {
        let missing = Err::<(), _>(wasmtime::Error::msg(
            "no exported instance named `diurna:plugin/planner@0.2.0`",
        ));
        assert!(matches!(optional(missing), Ok(None)));
        let malformed = Err::<(), _>(wasmtime::Error::msg(
            "instance export `diurna:plugin/planner@0.2.0` does not have export `plan`",
        ));
        let err = optional(malformed).unwrap_err();
        assert!(err.to_string().contains("does not have export `plan`"));
        assert!(matches!(optional(Ok(1)), Ok(Some(1))));
    }
}
