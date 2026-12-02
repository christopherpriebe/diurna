//! The [`Plugin`] trait: the one thing a plugin author implements.
//!
//! The trait's functions line up with the WIT exports: `describe` is
//! `manifest.describe`, `timing` is `extension.timing`, `plan` is
//! `planner.plan`, `check` is `rules.check` and `summarize` is
//! `stats.summarize`; `parse`, `prepare`, `validate` and `upgrade` are the
//! exports of `parser`, `commands`, `validator` and `migrate`. The input and
//! output types live in [`types`](crate::types) and the hook types
//! re-exported at the crate root ([`Context`], [`Proposal`], [`Warning`],
//! [`Stat`], [`Attachment`]).

use crate::testing;
use crate::{
    Attachment, Context, Field, FieldValue, Hook, Info, Invocation, Item, Owner, ParseInput,
    Prepared, Problem, Proposal, Reading, Stat, Stored, View, Warning,
};

/// A Diurna plugin.
///
/// Only [`describe`](Plugin::describe) and [`HOOKS`](Plugin::HOOKS) are
/// required; every hook has a default that contributes nothing, so a plugin
/// implements just the hooks it needs and lists them in `HOOKS`. The functions
/// take no `self`: the host calls them on the type, and all state comes in
/// through the arguments. That matches the shape of the WIT exports, so the
/// same implementation runs natively (built-in plugins, unit tests) and as a
/// WASM component (`diurna_sdk::export!`).
///
/// Guests built through the SDK export every interface of the `plugin` world,
/// so the WASM component cannot tell the host which hooks are real. `HOOKS`
/// does: [`manifest`](Plugin::manifest) copies it into [`Info::hooks`], the
/// host calls only declared hooks, and [`Info::validate`] checks that the
/// manifest declares the hooks it needs (extensions need `Timing`, commands
/// `Command`, parse keywords `Parse`).
///
/// Each default body records that it ran, which
/// [`testing::assert_hooks_match`] uses to check `HOOKS` against the hooks the
/// plugin really implements; call it from a unit test of every plugin.
///
/// All hooks are pure: they may log (see [`log`](crate::log)) but touch
/// nothing else.
///
/// # Examples
///
/// ```
/// use diurna_sdk::prelude::*;
///
/// struct Gym;
///
/// impl Plugin for Gym {
///     const HOOKS: &'static [Hook] = &[Hook::Summarize];
///
///     fn describe() -> Info {
///         Info::new("gym", "Gym", "0.1.0")
///             .item_type(ItemType::new("workout", "Workout", "#2f9e44"))
///     }
///
///     fn summarize(ctx: &Context, _view: &View) -> Vec<Stat> {
///         vec![Stat::new("Workouts", ctx.items.len().to_string())]
///     }
/// }
///
/// let day = Date::new(2026, 10, 11).unwrap();
/// let manifest = Gym::manifest();
/// assert!(manifest.validate().is_ok());
/// assert_eq!(manifest.hooks, [Hook::Summarize]);
/// // Hooks that are not implemented contribute nothing.
/// assert!(Gym::check(&Context::new(day, 0, day, vec![], vec![])).is_empty());
/// ```
pub trait Plugin {
    /// The hooks this plugin provides. The adapter copies them into
    /// [`Info::hooks`]; "Provides" in the plugin list is derived from them, and
    /// the host never calls a hook that is not listed.
    const HOOKS: &'static [Hook];

    /// The manifest: item types, extensions, settings, history request and
    /// permissions. Leave [`Info::hooks`] alone: [`manifest`](Plugin::manifest)
    /// fills it from [`HOOKS`](Plugin::HOOKS).
    fn describe() -> Info;

    /// [`describe`](Plugin::describe) with [`Info::hooks`] set to
    /// [`HOOKS`](Plugin::HOOKS): what the guest adapter and the native runtime
    /// hand to the host.
    fn manifest() -> Info {
        let mut info = Self::describe();
        info.hooks = Self::HOOKS.to_vec();
        info
    }

    /// Time that extension `extension_id` attaches to `item`, e.g. a commute
    /// before it. `extension_id` is the full `<plugin>/<local>` id of one of
    /// this plugin's extensions (e.g. `"core-overhead/steps"`), `settings` the
    /// plugin's settings with defaults merged in. The returned spans are in
    /// minutes relative to the item's date. Defaults to none.
    ///
    /// The WIT hook takes all items at once; the adapter calls this once per
    /// item.
    ///
    /// `settings` are the plugin's stored settings over the defaults its
    /// manifest declares (the host merges them, as in
    /// [`Context::settings`](crate::Context::settings)); a setting with
    /// neither is absent. The host drops what it remembered of this
    /// extension's results when the plugin's settings change.
    fn timing(extension_id: &str, item: &Item, settings: &[Field]) -> Vec<Attachment> {
        let _ = (extension_id, item, settings);
        testing::default_ran(Hook::Timing);
        Vec::new()
    }

    /// Proposals for the planning horizon, from the items named in the history
    /// request. Defaults to none. An `Err` is reported to the user and counts
    /// as a failure of the plugin.
    ///
    /// # Errors
    ///
    /// Implementations return a message for the user when they cannot plan.
    fn plan(ctx: &Context) -> Result<Vec<Proposal>, String> {
        let _ = ctx;
        testing::default_ran(Hook::Plan);
        Ok(Vec::new())
    }

    /// Warnings about items in the visible window, including other plugins',
    /// or in the plugin's own history request. Defaults to none.
    fn check(ctx: &Context) -> Vec<Warning> {
        let _ = ctx;
        testing::default_ran(Hook::Check);
        Vec::new()
    }

    /// Summary lines for the range `view` on screen, over the items in `ctx`.
    /// Defaults to none.
    ///
    /// The host passes the range on screen; before any window is known it is
    /// the week of `ctx.today`.
    fn summarize(ctx: &Context, view: &View) -> Vec<Stat> {
        let _ = (ctx, view);
        testing::default_ran(Hook::Summarize);
        Vec::new()
    }

    /// Readings of a quick-add line that starts with `/<keyword>` of the
    /// manifest's parse keywords or with the slash name of one of the
    /// plugin's item types. Defaults to none.
    fn parse(input: &ParseInput) -> Vec<Reading> {
        let _ = input;
        testing::default_ran(Hook::Parse);
        Vec::new()
    }

    /// What the command `inv.command` will do. The default refuses: a plugin
    /// that declares commands overrides it.
    ///
    /// # Errors
    ///
    /// A message for the user when the command cannot run.
    fn prepare(inv: &Invocation) -> Result<Prepared, String> {
        testing::default_ran(Hook::Command);
        Err(format!("unknown command {:?}", inv.command))
    }

    /// Problems with a value the user is writing to one of the plugin's own
    /// fields or settings, after the host's own checks. Defaults to none.
    fn validate(owner: &Owner, field: &Field) -> Vec<Problem> {
        let _ = (owner, field);
        testing::default_ran(Hook::Validate);
        Vec::new()
    }

    /// New forms of stored values whose kind no longer matches the
    /// declaration; the result has one entry per value, `None` keeps it.
    /// Defaults to keeping everything.
    fn upgrade(values: &[Stored]) -> Vec<Option<FieldValue>> {
        testing::default_ran(Hook::Upgrade);
        vec![None; values.len()]
    }
}
