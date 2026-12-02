//! Guest side of the WIT contract: bindings generated from
//! `wit/diurna-plugin.wit`, conversions to and from the SDK types, and the
//! adapter behind [`export!`](crate::export).
//!
//! Compiled for `wasm32` targets, and on the host only with the `guest`
//! feature (which exists so the conversions can be tested natively; the host
//! and store crates never enable it).
//!
//! Plugin authors do not use this module directly: implement
//! [`Plugin`] and call `diurna_sdk::export!(MyPlugin);`.

use std::marker::PhantomData;

use crate::{log, Context, Field, Invocation, Item, Owner, ParseInput, Plugin, Stored, View};

mod convert;

pub use convert::ConvertError;
#[doc(hidden)]
pub use wit_bindgen::rt;

/// The bindings `wit-bindgen` generates for the `plugin` world. Hidden: the
/// generated names are not part of the SDK's API.
#[doc(hidden)]
#[allow(missing_docs, clippy::all, unused)]
pub mod bindings {
    wit_bindgen::generate!({
        world: "plugin",
        path: "../../wit",
        runtime_path: "::diurna_sdk::guest::rt",
        pub_export_macro: true,
        export_macro_name: "__export_plugin",
        default_bindings_module: "diurna_sdk::guest::bindings",
    });
}

use bindings::exports::diurna::plugin::{
    commands, extension, manifest, migrate, parser, planner, rules, stats, validator,
};

/// Adapts a [`Plugin`] to the generated `Guest` traits. `export!` instantiates
/// it as `Adapter<YourPlugin>`.
#[doc(hidden)]
pub struct Adapter<P>(PhantomData<P>);

/// Runs a hook with the SDK's log facade routed to the host's `log` import.
/// Off `wasm32` the import does not exist, so the closure runs with whatever
/// sink the caller installed (the native tests use this to observe logs).
fn with_host_log<R>(f: impl FnOnce() -> R) -> R {
    #[cfg(target_arch = "wasm32")]
    {
        log::with_sink(
            |level, message| bindings::diurna::plugin::host::log(level.into(), message),
            f,
        )
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        f()
    }
}

/// Converts host input for a hook that has no error channel. A malformed
/// value is a host bug the guest cannot recover from, so it logs an error and
/// traps (the host marks the plugin degraded). Call it inside
/// [`with_host_log`] so the message reaches the host.
fn from_host<A, B: TryFrom<A, Error = ConvertError>>(value: A) -> B {
    B::try_from(value).unwrap_or_else(|e| {
        log::log(log::Level::Error, &e.to_string());
        panic!("{e}")
    })
}

/// Converts host input for a hook with an error channel: malformed input comes
/// back as the error message.
fn from_host_or_err<A, B: TryFrom<A, Error = ConvertError>>(value: A) -> Result<B, String> {
    B::try_from(value).map_err(|e| {
        log::log(log::Level::Error, &e.to_string());
        e.to_string()
    })
}

impl<P: Plugin> manifest::Guest for Adapter<P> {
    fn describe() -> manifest::Info {
        with_host_log(P::manifest).into()
    }
}

impl<P: Plugin> extension::Guest for Adapter<P> {
    /// The WIT hook is batched; the SDK trait is per item.
    fn timing(
        extension_id: String,
        items: Vec<bindings::diurna::plugin::types::Item>,
        settings: Vec<bindings::diurna::plugin::types::Field>,
    ) -> Vec<Vec<extension::Attachment>> {
        with_host_log(|| {
            let settings: Vec<Field> = settings.into_iter().map(from_host).collect();
            items
                .into_iter()
                .map(|item| {
                    let item: Item = from_host(item);
                    P::timing(&extension_id, &item, &settings)
                        .into_iter()
                        .map(Into::into)
                        .collect()
                })
                .collect()
        })
    }
}

impl<P: Plugin> planner::Guest for Adapter<P> {
    /// Malformed host input comes back through the WIT error channel.
    fn plan(
        ctx: bindings::diurna::plugin::types::Context,
    ) -> Result<Vec<planner::Proposal>, String> {
        with_host_log(|| {
            let ctx: Context = from_host_or_err(ctx)?;
            P::plan(&ctx)
        })
        .map(|v| v.into_iter().map(Into::into).collect())
    }
}

impl<P: Plugin> rules::Guest for Adapter<P> {
    fn check(ctx: bindings::diurna::plugin::types::Context) -> Vec<rules::Warning> {
        with_host_log(|| P::check(&from_host::<_, Context>(ctx)))
            .into_iter()
            .map(Into::into)
            .collect()
    }
}

impl<P: Plugin> stats::Guest for Adapter<P> {
    fn summarize(
        ctx: bindings::diurna::plugin::types::Context,
        view: stats::View,
    ) -> Vec<stats::Stat> {
        with_host_log(|| P::summarize(&from_host::<_, Context>(ctx), &from_host::<_, View>(view)))
            .into_iter()
            .map(Into::into)
            .collect()
    }
}

impl<P: Plugin> parser::Guest for Adapter<P> {
    fn parse(input: parser::ParseInput) -> Vec<parser::Reading> {
        with_host_log(|| P::parse(&from_host::<_, ParseInput>(input)))
            .into_iter()
            .map(Into::into)
            .collect()
    }
}

impl<P: Plugin> commands::Guest for Adapter<P> {
    /// Malformed host input comes back through the WIT error channel.
    fn prepare(inv: commands::Invocation) -> Result<commands::Prepared, String> {
        with_host_log(|| {
            let inv: Invocation = from_host_or_err(inv)?;
            P::prepare(&inv)
        })
        .map(Into::into)
    }
}

impl<P: Plugin> validator::Guest for Adapter<P> {
    fn validate(
        owner: validator::Owner,
        field: bindings::diurna::plugin::types::Field,
    ) -> Vec<validator::Problem> {
        with_host_log(|| P::validate(&Owner::from(owner), &from_host::<_, Field>(field)))
            .into_iter()
            .map(Into::into)
            .collect()
    }
}

impl<P: Plugin> migrate::Guest for Adapter<P> {
    fn upgrade(
        values: Vec<migrate::Stored>,
    ) -> Vec<Option<bindings::diurna::plugin::types::FieldValue>> {
        with_host_log(|| {
            let values: Vec<Stored> = values.into_iter().map(from_host).collect();
            let mut upgraded = P::upgrade(&values);
            // One answer per value, whatever the plugin returned.
            upgraded.resize(values.len(), None);
            upgraded
        })
        .into_iter()
        .map(|v| v.map(Into::into))
        .collect()
    }
}

/// Host-only stand-in for the `cabi_realloc` symbol. `wit-bindgen`'s
/// runtime references it on targets whose `target_env` is `""` or `"p1"`
/// (which includes the host triples we build for), where it would otherwise
/// fail to link. On `wasm32-wasip2` the generated export code defines the real
/// one; on the host nothing exports the plugin (the `guest` feature is for
/// native tests), so this is never called and exists only so test binaries link.
#[cfg(not(target_arch = "wasm32"))]
#[doc(hidden)]
#[no_mangle]
pub extern "C" fn cabi_realloc(
    _old_ptr: *mut u8,
    _old_len: usize,
    _align: usize,
    _new_len: usize,
) -> *mut u8 {
    panic!("cabi_realloc is only available in WASM components")
}
