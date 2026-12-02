//! Test helpers for plugin authors.
//!
//! [`Plugin::HOOKS`] is what the host believes; the methods a plugin overrides
//! are what it does. Rust cannot list the overridden methods of a trait impl,
//! so the two can drift apart: a plugin that implements `parse` but leaves it
//! out of `HOOKS` is never asked to parse, and one that lists `Hook::Plan`
//! without implementing `plan` is asked and answers with the empty default.
//!
//! The default body of every [`Plugin`] hook records that it ran.
//! [`hook_mismatches`] calls each hook once with a trivial input and reads the
//! record: a hook whose default did not run is implemented, one whose default
//! ran is not. Compare that with `HOOKS` and the disagreement is exact, with no
//! guessing about what an implementation returns.
//!
//! A panic inside an override is caught with `catch_unwind`, which cannot catch
//! a panic on a `panic=abort` target such as `wasm32`, so run these helpers in
//! native tests, not in a test built for the plugin's wasm target.
//!
//! # Example
//!
//! Call [`assert_hooks_match`] from a unit test of every plugin:
//!
//! ```
//! use diurna_sdk::prelude::*;
//!
//! struct Gym;
//!
//! impl Plugin for Gym {
//!     const HOOKS: &'static [Hook] = &[Hook::Summarize];
//!
//!     fn describe() -> Info {
//!         Info::new("gym", "Gym", "0.1.0")
//!     }
//!
//!     fn summarize(_ctx: &Context, _view: &View) -> Vec<Stat> {
//!         Vec::new()
//!     }
//! }
//!
//! diurna_sdk::testing::assert_hooks_match::<Gym>();
//! ```

use std::cell::Cell;
use std::fmt;
use std::panic::{catch_unwind, AssertUnwindSafe};

use crate::{
    Context, CoreReading, Date, Field, Hook, Invocation, Item, Owner, ParseInput, Plugin, Span,
    View,
};

const _: () = assert!(
    Hook::ALL.len() <= u16::BITS as usize,
    "DEFAULT_RAN has one bit per hook; widen it"
);

thread_local! {
    /// Bit `hook as usize` is set while the default body of that hook has run
    /// since the last [`take_default_ran`].
    static DEFAULT_RAN: Cell<u16> = const { Cell::new(0) };
}

/// Called by the default body of every hook of [`Plugin`]: this hook is not
/// implemented.
pub(crate) fn default_ran(hook: Hook) {
    DEFAULT_RAN.with(|ran| ran.set(ran.get() | (1 << hook as usize)));
}

/// Whether the default body of `hook` ran since the last call; clears the
/// record.
fn take_default_ran(hook: Hook) -> bool {
    DEFAULT_RAN.with(|ran| {
        let bit = 1 << hook as usize;
        let was = ran.get() & bit != 0;
        ran.set(ran.get() & !bit);
        was
    })
}

/// A disagreement between [`Plugin::HOOKS`] and the methods a plugin overrides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookMismatch {
    /// The plugin overrides the hook but does not list it in `HOOKS`: the host
    /// would never call it.
    ImplementedButUndeclared(Hook),
    /// The plugin lists the hook in `HOOKS` but leaves the default in place:
    /// the host would call it and always get nothing.
    DeclaredButNotImplemented(Hook),
}

impl fmt::Display for HookMismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HookMismatch::ImplementedButUndeclared(hook) => write!(
                f,
                "implements `{}` but does not list Hook::{hook:?} in HOOKS",
                hook.name()
            ),
            HookMismatch::DeclaredButNotImplemented(hook) => write!(
                f,
                "lists Hook::{hook:?} in HOOKS but does not implement `{}`",
                hook.name()
            ),
        }
    }
}

/// Whether `P` overrides `hook`: calls it with a trivial input and checks that
/// the default body did not run. A panic inside an override counts as
/// implemented.
fn implemented<P: Plugin>(hook: Hook, day: Date) -> bool {
    let ctx = Context::new(day, 0, day, Vec::new(), Vec::new());
    let item = Item::new("x/1", "x/t", "x", day, Span::new(540, 600));
    take_default_ran(hook);
    let _ = catch_unwind(AssertUnwindSafe(|| match hook {
        Hook::Timing => drop(P::timing("x/e", &item, &[])),
        Hook::Plan => drop(P::plan(&ctx)),
        Hook::Check => drop(P::check(&ctx)),
        Hook::Summarize => drop(P::summarize(&ctx, &View::week_of(day))),
        Hook::Parse => drop(P::parse(&ParseInput {
            text: String::new(),
            today: day,
            now: 0,
            selected: day,
            core: CoreReading {
                date: day,
                planned: None,
                words: Vec::new(),
            },
            settings: Vec::new(),
        })),
        Hook::Command => drop(P::prepare(&Invocation {
            command: String::new(),
            item: None,
            day: None,
            ctx: ctx.clone(),
        })),
        Hook::Validate => drop(P::validate(
            &Owner::Setting,
            &Field::new("x", crate::FieldValue::Flag(false)),
        )),
        Hook::Upgrade => drop(P::upgrade(&[])),
    }));
    !take_default_ran(hook)
}

/// Every disagreement between `P::HOOKS` and the hooks `P` implements, in
/// [`Hook::ALL`] order. Empty when they agree.
///
/// # Panics
///
/// Never in practice: the fixed probe date is valid. `Date` has no infallible
/// constructor, so the unreachable failure branch panics rather than returns.
pub fn hook_mismatches<P: Plugin>() -> Vec<HookMismatch> {
    let day = match Date::new(2026, 1, 5) {
        Ok(day) => day,
        Err(e) => panic!("the probe date is valid: {e}"),
    };
    Hook::ALL
        .iter()
        .filter_map(
            |&hook| match (P::HOOKS.contains(&hook), implemented::<P>(hook, day)) {
                (false, true) => Some(HookMismatch::ImplementedButUndeclared(hook)),
                (true, false) => Some(HookMismatch::DeclaredButNotImplemented(hook)),
                _ => None,
            },
        )
        .collect()
}

/// Panics, naming every disagreement, unless `P::HOOKS` lists exactly the
/// hooks `P` implements. Call it from a unit test of each plugin.
///
/// # Panics
///
/// When [`hook_mismatches`] is not empty.
pub fn assert_hooks_match<P: Plugin>() {
    let mismatches = hook_mismatches::<P>();
    assert!(
        mismatches.is_empty(),
        "{}: {}",
        std::any::type_name::<P>(),
        mismatches
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("; ")
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Info, Proposal, Warning};

    struct Agrees;
    impl Plugin for Agrees {
        const HOOKS: &'static [Hook] = &[Hook::Plan, Hook::Check];
        fn describe() -> Info {
            Info::new("agrees", "Agrees", "0.1.0")
        }
        fn plan(_ctx: &Context) -> Result<Vec<Proposal>, String> {
            Ok(Vec::new())
        }
        fn check(_ctx: &Context) -> Vec<Warning> {
            Vec::new()
        }
    }

    /// Implements `parse` but leaves it out of `HOOKS`; lists `Summarize`
    /// without implementing it.
    struct Drifted;
    impl Plugin for Drifted {
        const HOOKS: &'static [Hook] = &[Hook::Summarize];
        fn describe() -> Info {
            Info::new("drifted", "Drifted", "0.1.0")
        }
        fn parse(_input: &ParseInput) -> Vec<crate::Reading> {
            Vec::new()
        }
    }

    struct Panics;
    impl Plugin for Panics {
        const HOOKS: &'static [Hook] = &[Hook::Check];
        fn describe() -> Info {
            Info::new("panics", "Panics", "0.1.0")
        }
        fn check(_ctx: &Context) -> Vec<Warning> {
            panic!("boom")
        }
    }

    #[test]
    fn matching_declarations_are_clean() {
        assert_eq!(hook_mismatches::<Agrees>(), []);
        assert_hooks_match::<Agrees>();
    }

    #[test]
    fn undeclared_implemented_hook_is_reported() {
        assert_eq!(
            hook_mismatches::<Drifted>(),
            [
                HookMismatch::DeclaredButNotImplemented(Hook::Summarize),
                HookMismatch::ImplementedButUndeclared(Hook::Parse),
            ]
        );
    }

    #[test]
    #[should_panic(expected = "does not implement `summarize`")]
    fn assert_hooks_match_panics_on_a_mismatch() {
        assert_hooks_match::<Drifted>();
    }

    #[test]
    fn a_panicking_override_counts_as_implemented() {
        assert_eq!(hook_mismatches::<Panics>(), []);
    }

    #[test]
    fn a_plugin_with_no_hooks_is_clean() {
        struct Bare;
        impl Plugin for Bare {
            const HOOKS: &'static [Hook] = &[];
            fn describe() -> Info {
                Info::new("bare", "Bare", "0.1.0")
            }
        }
        assert_hooks_match::<Bare>();
    }
}
