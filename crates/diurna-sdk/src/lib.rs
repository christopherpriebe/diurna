//! SDK for Diurna plugin authors.
//!
//! A Diurna plugin is a type that implements [`Plugin`]. It describes itself
//! with a manifest and answers the host's hooks; the host does everything
//! else (storage, scheduling, drawing). This crate is the plugin author's
//! entry point (see "Repo layout" in `docs/plugin-architecture.md`): native
//! Rust types for the WIT contract (`wit/diurna-plugin.wit`, package
//! `diurna:plugin@0.2.0`, see [`CONTRACT_VERSION`]), the [`Plugin`] trait, builders and a log facade.
//!
//! # From manifest to hooks
//!
//! 1. **Describe the plugin.** [`Plugin::describe`] returns an [`Info`]
//!    (WIT `manifest.info`): the [`ItemType`]s the plugin adds to the
//!    calendar, the [`ExtensionDef`]s it adds to other plugins' types, its
//!    settings ([`FieldDef`]), the [`HistoryRequest`] saying which items it
//!    wants to see, its collections, commands and parse keywords, and its
//!    permissions. The hooks it provides are declared once, as
//!    [`Plugin::HOOKS`]; [`Plugin::manifest`] copies them into the
//!    [`Info`]. Item types and extensions are
//!    identified as `<plugin>/<local>` (`"running/run"`); the builders take
//!    the local part and prefix the plugin id for you. [`Info::validate`]
//!    checks the result, and the host runs it when it loads the plugin.
//! 2. **Receive items.** The host passes hooks a [`Context`]: today's date and
//!    time, the planning horizon, the plugin's settings and a list of
//!    [`Item`]s. Each item carries its planned and actual [`Span`] and the
//!    field values ([`PluginData`] of [`Field`]s holding [`FieldValue`]s) that
//!    plugins stored on it.
//! 3. **Answer the hooks.** Every hook but `describe` has a default that
//!    contributes nothing, so implement the ones you need and list them in
//!    [`Plugin::HOOKS`]:
//!
//!    | Hook | Input | Output |
//!    | --- | --- | --- |
//!    | [`Plugin::timing`] | an extension id, an [`Item`] and the settings | [`Attachment`]s: time attached to the item |
//!    | [`Plugin::plan`] | [`Context`] | [`Proposal`]s, or an error message for the user |
//!    | [`Plugin::check`] | [`Context`] | [`Warning`]s about items, days or the plugin, any plugin's items |
//!    | [`Plugin::summarize`] | [`Context`] and the [`View`] on screen | [`Stat`]s: label and value lines |
//!    | [`Plugin::parse`] | [`ParseInput`] | [`Reading`]s of quick-add text |
//!    | [`Plugin::prepare`] | [`Invocation`] | [`Prepared`]: a preview and the [`Edit`]s to apply |
//!    | [`Plugin::validate`] | an [`Owner`] and a [`Field`] | [`Problem`]s with the value |
//!    | [`Plugin::upgrade`] | [`Stored`] values | new forms of the values |
//!
//!    Hooks are pure: they may log through [`log`] and nothing else.
//!
//! # Example
//!
//! The running plugin from the architecture doc, with a manifest and three
//! hooks (the host drops anything that is not in `HOOKS`):
//!
//! ```
//! use diurna_sdk::prelude::*;
//!
//! struct Running;
//!
//! impl Plugin for Running {
//!     const HOOKS: &'static [Hook] = &[Hook::Plan, Hook::Check, Hook::Summarize];
//!
//!     fn describe() -> Info {
//!         Info::new("running", "Running", "0.1.0")
//!             .item_type(ItemType::new("run", "Run", "#e8590c")
//!                 .field("type", Kind::choice(["easy", "tempo", "intervals", "long"]), Phase::Plan)
//!                 .field("distance", Kind::number().unit("km"), Phase::Both)
//!                 .field("pace", Kind::duration().unit("/km"), Phase::Both)
//!                 .field("effort", Kind::number().range(1.0, 10.0), Phase::Actual))
//!             .history(["running/run", "core-sleep/night", "core/event", "core/block"], 28, 14)
//!     }
//!
//!     // Suggest an easy run two days after the latest one in the history.
//!     fn plan(ctx: &Context) -> Result<Vec<Proposal>, String> {
//!         let last = ctx
//!             .items
//!             .iter()
//!             .filter(|item| item.type_id == "running/run")
//!             .max_by_key(|item| item.date)
//!             .ok_or("no runs to base a plan on")?;
//!         let day = last.date.add_days(2).map_err(|e| e.to_string())?;
//!         diurna_sdk::log::info!("planning an easy run for {day}");
//!         Ok(vec![Proposal::new(
//!             format!("run:{day}:easy"),
//!             "running/run",
//!             "Easy run",
//!             day,
//!             Span::new(7 * 60, 8 * 60),
//!             format!("Two days after {}", last.title),
//!         )
//!         .field("type", FieldValue::Choice("easy".into()))])
//!     }
//!
//!     // Note runs longer than two hours.
//!     fn check(ctx: &Context) -> Vec<Warning> {
//!         ctx.items
//!             .iter()
//!             .filter(|item| item.type_id == "running/run" && item.planned.duration() > 120)
//!             .map(|item| Warning::item(&item.id, Severity::Info, "Long run: plan some fuel"))
//!             .collect()
//!     }
//!
//!     fn summarize(ctx: &Context, _view: &View) -> Vec<Stat> {
//!         let runs = ctx.items.iter().filter(|item| item.type_id == "running/run").count();
//!         vec![Stat::new("Runs", runs.to_string())]
//!     }
//! }
//!
//! // The manifest is valid and the hooks can be called directly, which is how
//! // you unit-test a plugin.
//! assert!(Running::manifest().validate().is_ok());
//!
//! let today = Date::new(2026, 10, 11).unwrap();
//! let run = Item::new("r1", "running/run", "Long run", today, Span::new(480, 640));
//! let ctx = Context::new(today, 600, Date::new(2026, 10, 25).unwrap(), vec![run], vec![]);
//! assert_eq!(Running::plan(&ctx).unwrap()[0].key, "run:2026-10-13:easy");
//! assert_eq!(Running::check(&ctx).len(), 1);
//! assert_eq!(Running::summarize(&ctx, &View::week_of(today)), [Stat::new("Runs", "1")]);
//! ```
//!
//! # Map of the crate
//!
//! The types mirror the WIT interfaces one to one. They are all
//! `serde`-serialisable with the WIT field names (kebab-case written as
//! snake_case) so the host can store and compare them. Dates, minutes and
//! spans are `diurna-core`'s [`Date`], [`Minutes`] and [`Span`], which have the
//! WIT shapes.
//!
//! | WIT interface | Rust |
//! | --- | --- |
//! | `types` | [`types`]: [`Item`], [`Field`], [`FieldValue`], [`Row`], [`Cell`], [`CellValue`], [`Segment`], [`PluginData`], [`Context`], [`Collection`], [`Entry`] |
//! | `manifest` | [`Info`], [`ItemType`], [`ExtensionDef`], [`CollectionDef`], [`CommandDef`], [`FieldDef`], [`FieldKind`] (alias [`Kind`]), [`CellKind`], [`ColumnDef`], [`RowsSpec`], [`NumberSpec`], [`DurationSpec`], [`TextSpec`], [`HistoryRequest`], [`HistoryRange`], [`Hook`], [`Layer`], [`Phase`]; [`Info::validate`] and [`ManifestError`]; [`FieldDef::check`] and [`FieldError`] check a value against a field |
//! | `extension` | [`Plugin::timing`], [`Attachment`] |
//! | `planner` | [`Plugin::plan`], [`Proposal`], [`Mode`] |
//! | `rules` | [`Plugin::check`], [`Warning`], [`Subject`], [`FieldRef`], [`Severity`] |
//! | `stats` | [`Plugin::summarize`], [`Stat`], [`View`], [`ViewKind`] |
//! | `parser` | [`Plugin::parse`], [`ParseInput`], [`CoreReading`], [`Reading`] |
//! | `commands` | [`Plugin::prepare`], [`Invocation`], [`Prepared`], [`Edit`] |
//! | `validator` | [`Plugin::validate`], [`Owner`], [`Problem`] |
//! | `migrate` | [`Plugin::upgrade`], [`Stored`] |
//! | `host` | [`log`] |
//!
//! The [`prelude`] re-exports everything a plugin normally needs.
//!
//! # Helpers
//!
//! Planners mostly think in weeks and free time, so the SDK has pure helpers
//! for both (no clock, no host calls):
//!
//! - [`Week`]: an ISO week with `containing`, `prev`, `next`, `days` and a
//!   `key()` like `"2026-W43"` for proposal keys.
//! - [`Context::totals`] and [`Context::average`]: sums and means of a number
//!   or duration field over the items of a type in a week, plan and actual
//!   apart ([`Totals`]).
//! - [`Context::free_slots`] and [`Context::free_slots_with`]: the free time
//!   in a week or a set of days ([`FreeSlot`], [`SlotOptions`]), after the
//!   `occupied` time of every item in the context (e.g. planned sleep, if the
//!   history request names it).
//! - [`Item::planned_in_frame_of`], [`Item::occupied_in_frame_of`] and
//!   [`merge_spans`]: compare spans of items on different dates, and add up
//!   overlaps without counting a minute twice.
//! - [`Context::setting`], [`Context::setting_number`],
//!   [`Context::setting_whole`] and [`Context::weekdays_setting`]: read a
//!   setting, treating a value of the wrong kind or outside its range as
//!   unset.
//! - [`Item::field`] and [`Item::field_text`]: one field a plugin stores on an
//!   item, in the plan or the actual phase.
//! - [`Context::streaks_over`] (built on [`day_streaks`]): the days that
//!   break a "too many in a row" limit.
//! - [`NIGHT_CUTOFF`], [`night_clock`] and [`Context::bedtime_on`]: the
//!   night-filing rule and the bedtime on a date.
//! - [`Context::time_stat`]: the "logged of planned" time line of a [`View`].
//! - [`unreadable_entries_warning`], [`unreadable_rows_warning`] and
//!   [`parse_entries`]: report the entries of a text field, or the rows of a
//!   rows field, that a plugin cannot read.
//! - [`Stored::item_type_text`]: the old text of a field in an `upgrade`.
//!
//! ```
//! use diurna_sdk::prelude::*;
//!
//! let today = Date::new(2026, 10, 21).unwrap();
//! let ctx = Context::new(today, 0, Date::new(2026, 11, 4).unwrap(), vec![], vec![]);
//!
//! // The shape of the running planner in the architecture doc.
//! let week = Week::containing(&ctx.today);
//! let last = ctx.totals("running/run", "distance", week.prev());
//! assert_eq!(last.items, 0);
//! assert_eq!(ctx.free_slots(week.next()).len(), 7);
//! assert_eq!(format!("run:{}:long", week.next().key()), "run:2026-W44:long");
//! ```
//!
//! # Building a plugin
//!
//! A plugin is a `cdylib` crate that implements [`Plugin`] and calls
//! [`export!`] once. It depends on this crate only (no `wit-bindgen`, no WIT
//! file):
//!
//! ```toml
//! [lib]
//! crate-type = ["cdylib", "rlib"]
//!
//! [dependencies]
//! diurna-sdk = { path = "../../crates/diurna-sdk" }
//! ```
//!
//! ```ignore
//! use diurna_sdk::prelude::*;
//!
//! struct Hello;
//! impl Plugin for Hello {
//!     const HOOKS: &'static [Hook] = &[];
//!
//!     fn describe() -> Info {
//!         Info::new("hello", "Hello", "0.1.0")
//!     }
//! }
//!
//! diurna_sdk::export!(Hello);
//! ```
//!
//! Build it with `cargo build --target wasm32-wasip2 -p <crate>` (after
//! `rustup target add wasm32-wasip2`); the component is
//! `target/wasm32-wasip2/<profile>/<crate_name>.wasm`. `export!` generates the
//! `wit-bindgen` guest bindings for the `diurna:plugin@0.2.0` `plugin` world (the WIT
//! is read from `wit/` in this repo when the SDK itself is built, so external
//! crates need no copy), converts between the generated types and the SDK's,
//! and routes [`log`] to the host's `log` import. On other targets `export!`
//! only checks that the type implements [`Plugin`], so the same crate still
//! builds and unit-tests natively.
//!
//! `export!` expands only on `wasm32`. The bindings and conversions in the
//! `guest` module are compiled for `wasm32` only; the `guest` cargo feature
//! also compiles them on the host so the SDK's own conversion tests can run
//! (`cargo test -p diurna-sdk --features guest`), but it never makes `export!`
//! export anything there.
//!
//! A component may import only `diurna:plugin/host` (and `types`) and the WASI
//! baseline Rust std needs; [`ALLOWED_IMPORTS`] lists them and [`is_allowed_import`] checks a
//! name (the host and `xtask validate` reject anything else).
//!
//! The host runs the component in a deny-all WASI sandbox: environment and
//! arguments are empty, stdin is empty, stdout and stderr go to the plugin's
//! log, and clocks are fixed (a plugin sees no time; use [`Context::today`]
//! and [`Context::now`]). Crates that use `getrandom`, `rand` or `uuid`, the
//! file system (`std::fs`), sockets or the network import interfaces outside
//! the allowlist and are rejected.

#![warn(missing_docs)]

mod commands;
#[cfg(any(target_arch = "wasm32", feature = "guest"))]
pub mod guest;
mod helpers;
mod hooks;
mod imports;
pub mod log;
mod manifest;
mod parser;
mod plugin;
pub mod prelude;
pub mod testing;
pub mod types;
mod validator;
mod week;
mod wit_convert;

/// The plugin contract version these types mirror: the version of the WIT
/// package `diurna:plugin` in `wit/diurna-plugin.wit`. Not the plugin's own
/// version ([`Info::version`]). The host loads this and the previous minor.
pub const CONTRACT_VERSION: &str = "0.2.0";

pub use commands::{
    ActualEdit, Edit, EntryDelete, EntryPut, FieldClear, FieldEdit, Invocation, Prepared,
    UPGRADE_COMMAND,
};
pub use diurna_core::builtin;
pub use diurna_core::{fmt_dur, fmt_time, Date, Minutes, Span, Weekday, MINUTES_PER_DAY};
pub use helpers::{
    day_streaks, merge_spans, night_clock, parse_entries, quoted, truncated,
    unreadable_entries_warning, unreadable_rows_warning, EntryError, FreeSlot, SlotOptions, Totals,
    NIGHT_CUTOFF,
};
pub use hooks::{
    in_span_window, Attachment, Context, FieldRef, Mode, Proposal, Severity, Stat, Subject, View,
    ViewKind, Warning, SPAN_MAX, SPAN_MIN,
};
pub use imports::{is_allowed_import, ALLOWED_IMPORTS};
pub use manifest::{
    CellKind, CollectionDef, ColumnDef, CommandDef, CommandTarget, DurationPrecision, DurationSpec,
    ExtensionDef, FieldDef, FieldError, FieldKind, HistoryRange, HistoryRequest, Hook, Info,
    ItemType, Kind, Layer, ManifestError, NumberSpec, Phase, RowsSpec, TextSpec, ALL_TYPES,
    MAX_COLLECTION_ENTRIES, MAX_COLUMNS, MAX_DETAILS, MAX_EDITS, MAX_EDITS_BYTES, MAX_ENTRIES,
    MAX_FIELD_STRING_BYTES, MAX_HELP_BYTES, MAX_HISTORY_RANGES, MAX_READINGS, MAX_ROWS,
    MAX_SEGMENTS, MAX_SEGMENT_MINUTES, MAX_SNAPSHOT_ENTRIES, MAX_VALUE_BYTES,
};
pub use parser::{CoreReading, ParseInput, Reading};
pub use plugin::Plugin;
pub use types::{
    Cell, CellValue, Collection, Entry, Field, FieldValue, Item, PluginData, Row, Segment,
};
pub use validator::{Owner, Problem, Stored};
pub use week::Week;

// The guest bindings name this crate by its external path.
#[cfg(any(target_arch = "wasm32", feature = "guest"))]
extern crate self as diurna_sdk;

/// Exports a [`Plugin`] as a WASM component: `diurna_sdk::export!(MyPlugin);`.
///
/// Call it once, at the top level of the plugin's `cdylib` crate. It
/// generates the guest bindings of the `diurna:plugin@0.2.0` `plugin` world and
/// delegates every export to `MyPlugin`'s [`Plugin`] functions. See the crate
/// docs for the build command.
///
/// On other targets (a host build, also with the `guest` feature) the macro
/// only checks that the type implements [`Plugin`].
#[cfg(target_arch = "wasm32")]
#[macro_export]
macro_rules! export {
    ($plugin:ty) => {
        // The generated export macro takes the adapter as a bare identifier.
        #[doc(hidden)]
        type __DiurnaExported = $crate::guest::Adapter<$plugin>;
        $crate::guest::bindings::__export_plugin!(
            __DiurnaExported with_types_in $crate::guest::bindings
        );
    };
}

/// Exports a [`Plugin`] as a WASM component: `diurna_sdk::export!(MyPlugin);`.
///
/// Call it once, at the top level of the plugin's `cdylib` crate. This host
/// build exports nothing; the macro only checks that the type
/// implements [`Plugin`], so the plugin crate still compiles and tests
/// natively. Build for `wasm32-wasip2` to get the component.
#[cfg(not(target_arch = "wasm32"))]
#[macro_export]
macro_rules! export {
    ($plugin:ty) => {
        const _: fn() = || {
            fn assert_plugin<P: $crate::Plugin>() {}
            assert_plugin::<$plugin>();
        };
    };
}
