//! Test plugins, calendar sources and helpers shared by the integration
//! tests.
//!
//! Plugins whose behaviour is switched through statics ([`flaky!`],
//! [`timed!`], [`tail_plugin!`], [`Slow`], [`Scripted`]) cannot be shared
//! between tests that run in parallel; the macros stamp out one type per
//! test, the others are used by a single test or serialised with a lock.
//!
//! [`CountingSource`] and [`ShortFields`] stand in for the calendar in the
//! context tests. [`d`], [`moment`], [`new_item`], [`ids`] and [`batch_of`] are
//! the small fixtures of the context, scheduler and recompute tests;
//! [`recompute_all`], [`visible_week`] and [`occupancy_of`] those of the
//! occupancy tests. Tests that run a plugin as a component build it with
//! `diurna_wasm_build::build_plugin`.
#![allow(dead_code, unused_macros, unused_imports)]

use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

use diurna_host::{
    recompute, Batch, CalendarEntry, CalendarError, CalendarSource, CallError, HostError,
    ItemOccupancy, LogBuffer, Moment, NativeRuntime, PluginRuntime, ProposalCache, RecomputeResult,
    Registry,
};
use diurna_sdk::prelude::*;
use diurna_store::{NewItem, Store};

pub mod base_component;

/// Loads plugin `P` natively, logging into a throwaway buffer.
pub fn native<P: Plugin>() -> NativeRuntime<P> {
    NativeRuntime::<P>::with_log_buffer(&LogBuffer::default()).unwrap()
}

/// October 2026. The tests of the recompute loop treat Monday the 12th as
/// today.
pub fn d(day: u8) -> Date {
    Date::new(2026, 10, day).unwrap()
}

/// Monday 2026-10-12, 10:00, at `now_ms` epoch milliseconds.
pub fn moment(now_ms: u64) -> Moment {
    Moment {
        today: d(12),
        now: 600,
        now_ms,
    }
}

/// A one-off item the user created, `dur` minutes long from minute `start`.
pub fn new_item(type_id: &str, title: &str, date: Date, start: i32, dur: i32) -> NewItem {
    NewItem::one_off(type_id, title, date, start, dur)
}

/// Plugin ids as the owned strings batches and results hold.
pub fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

/// A batch of the given plugins.
pub fn batch_of(plan: &[&str], check: &[&str]) -> Batch {
    Batch {
        plan: ids(plan),
        summarize: ids(plan),
        check: ids(check),
        occupancy: false,
    }
}

/// A batch with its own `summarize` set.
pub fn batch_with(plan: &[&str], summarize: &[&str], check: &[&str]) -> Batch {
    Batch {
        plan: ids(plan),
        summarize: ids(summarize),
        check: ids(check),
        occupancy: false,
    }
}

/// The view the tests summarize: the week of Sunday 2026-10-11.
pub fn view() -> View {
    View::week_of(Date::new(2026, 10, 11).unwrap())
}

/// Times one item through a runtime, for the tests that were written when
/// `timing` took one.
pub trait TimingOne {
    /// `timing` for a batch of one item, with no settings.
    fn timing_one(&self, extension_id: &str, item: &Item) -> Result<Vec<Attachment>, CallError>;
}

impl<T: PluginRuntime + ?Sized> TimingOne for T {
    fn timing_one(&self, extension_id: &str, item: &Item) -> Result<Vec<Attachment>, CallError> {
        let mut batch = self.timing(extension_id, std::slice::from_ref(item), &[])?;
        Ok(batch.pop().unwrap_or_default())
    }
}

/// Asserts that `result` is [`CallError::InvalidOutput`] with a message that
/// mentions `needle`.
pub fn invalid<T: std::fmt::Debug>(result: Result<T, CallError>, needle: &str) {
    match result {
        Err(CallError::InvalidOutput(m)) => {
            assert!(m.contains(needle), "`{m}` should mention `{needle}`")
        }
        other => panic!("expected InvalidOutput({needle}), got {other:?}"),
    }
}

/// A context with one item, `i1` of type `good/thing`.
pub fn ctx() -> Context {
    Context::new(
        Date::new(2026, 10, 11).unwrap(),
        600,
        Date::new(2026, 10, 25).unwrap(),
        vec![item("good/thing")],
        vec![],
    )
}

/// An item of the given type.
pub fn item(type_id: &str) -> Item {
    Item::new(
        "i1",
        type_id,
        "Thing",
        Date::new(2026, 10, 11).unwrap(),
        Span::new(540, 600),
    )
}

/// A proposal for `<plugin>/thing` with the given key.
pub fn proposal(plugin: &str, key: &str) -> Proposal {
    Proposal::new(
        key,
        format!("{plugin}/thing"),
        "Thing",
        Date::new(2026, 10, 12).unwrap(),
        Span::new(480, 540),
        "because",
    )
}

/// Manifest of a plugin `id` with one item type `thing` and one extension
/// `pad`.
pub fn info(id: &str) -> Info {
    Info::new(id, id, "0.1.0")
        .item_type(ItemType::new("thing", "Thing", "#2f9e44"))
        .extension(ExtensionDef::new("pad").applies_to(["*"]))
}

/// Returns data from every hook.
pub struct Good;
impl Plugin for Good {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        info("good")
    }
    fn timing(_: &str, _: &Item, _: &[diurna_sdk::Field]) -> Vec<Attachment> {
        vec![Attachment::new("pad", Span::new(-10, 0))]
    }
    fn plan(_: &Context) -> Result<Vec<Proposal>, String> {
        Ok(vec![proposal("good", "a"), proposal("good", "b")])
    }
    fn check(_: &Context) -> Vec<Warning> {
        vec![Warning::item("i1", Severity::Warn, "careful")]
    }
    fn summarize(_: &Context, _: &diurna_sdk::View) -> Vec<Stat> {
        vec![Stat::new("Things", "2")]
    }
}

/// Plans fine until told to fail, then returns an error; counts calls. One
/// type per test, because the switches are statics.
macro_rules! flaky {
    ($name:ident, $id:literal, $fail:ident, $calls:ident) => {
        pub static $fail: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        pub static $calls: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        pub struct $name;
        impl Plugin for $name {
            const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

            fn describe() -> Info {
                $crate::common::info($id)
            }
            fn plan(_: &Context) -> Result<Vec<Proposal>, String> {
                $calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if $fail.load(std::sync::atomic::Ordering::SeqCst) {
                    Err("backend unavailable".into())
                } else {
                    Ok(vec![$crate::common::proposal($id, "k")])
                }
            }
            fn check(_: &Context) -> Vec<Warning> {
                if $fail.load(std::sync::atomic::Ordering::SeqCst) {
                    panic!("check unavailable");
                }
                vec![Warning::item("i1", Severity::Info, "fine")]
            }
            fn summarize(_: &Context, _: &diurna_sdk::View) -> Vec<Stat> {
                if $fail.load(std::sync::atomic::Ordering::SeqCst) {
                    panic!("summarize unavailable");
                }
                vec![Stat::new("Things", "1")]
            }
        }
    };
}
pub(crate) use flaky;

/// `plan` always returns an error.
pub struct Erroring;
impl Plugin for Erroring {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        info("erroring")
    }
    fn plan(_: &Context) -> Result<Vec<Proposal>, String> {
        Err("no data".into())
    }
}

/// Every hook panics.
pub struct Panicking;
impl Plugin for Panicking {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        info("panicking")
    }
    fn timing(_: &str, _: &Item, _: &[diurna_sdk::Field]) -> Vec<Attachment> {
        panic!("timing boom")
    }
    fn plan(_: &Context) -> Result<Vec<Proposal>, String> {
        panic!("plan boom")
    }
    fn check(_: &Context) -> Vec<Warning> {
        std::panic::panic_any(42_u8)
    }
    fn summarize(_: &Context, _: &diurna_sdk::View) -> Vec<Stat> {
        panic!("{}", "summarize boom")
    }
}

/// `describe` panics.
pub struct DescribePanics;
impl Plugin for DescribePanics {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        panic!("describe boom")
    }
}

/// The manifest is invalid (bad colour).
pub struct BadManifest;
impl Plugin for BadManifest {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("bad", "Bad", "0.1.0").item_type(ItemType::new("thing", "Thing", "green"))
    }
}

/// Proposes an item type of another plugin.
pub struct ForeignType;
impl Plugin for ForeignType {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        info("foreign")
    }
    fn plan(_: &Context) -> Result<Vec<Proposal>, String> {
        Ok(vec![proposal("someone-else", "a")])
    }
}

/// Two proposals with the same key.
pub struct DuplicateKeys;
impl Plugin for DuplicateKeys {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        info("dupkeys")
    }
    fn plan(_: &Context) -> Result<Vec<Proposal>, String> {
        Ok(vec![
            proposal("dupkeys", "same"),
            proposal("dupkeys", "same"),
        ])
    }
}

/// An empty proposal key.
pub struct EmptyKey;
impl Plugin for EmptyKey {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        info("emptykey")
    }
    fn plan(_: &Context) -> Result<Vec<Proposal>, String> {
        Ok(vec![proposal("emptykey", "")])
    }
}

/// A NaN field value.
pub struct NanField;
impl Plugin for NanField {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        info("nan")
    }
    fn plan(_: &Context) -> Result<Vec<Proposal>, String> {
        Ok(vec![
            proposal("nan", "a").field("distance", FieldValue::Number(f64::NAN))
        ])
    }
}

/// An infinite field value.
pub struct InfField;
impl Plugin for InfField {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        info("inf")
    }
    fn plan(_: &Context) -> Result<Vec<Proposal>, String> {
        Ok(vec![
            proposal("inf", "a").field("distance", FieldValue::Number(f64::INFINITY))
        ])
    }
}

/// An inverted proposal span, an empty warning item id, an inverted
/// attachment.
pub struct BadSpans;
impl Plugin for BadSpans {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        info("badspans")
    }
    fn timing(_: &str, _: &Item, _: &[diurna_sdk::Field]) -> Vec<Attachment> {
        vec![Attachment::new("pad", Span::new(10, -10))]
    }
    fn plan(_: &Context) -> Result<Vec<Proposal>, String> {
        let mut p = proposal("badspans", "a");
        p.planned = Span::new(600, 500);
        Ok(vec![p])
    }
    fn check(_: &Context) -> Vec<Warning> {
        vec![Warning::item("", Severity::Info, "about nothing")]
    }
}

/// Logs at every level from `plan`.
pub struct Chatty;
impl Plugin for Chatty {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        info("chatty")
    }
    fn plan(_: &Context) -> Result<Vec<Proposal>, String> {
        diurna_sdk::log::debug!("d {}", 1);
        diurna_sdk::log::info!("i");
        diurna_sdk::log::warn!("w");
        diurna_sdk::log::error!("e");
        Ok(vec![])
    }
}

/// Logs one message too long for the log sink, cut in the middle of a
/// character, and a short one.
pub struct Loud;
impl Plugin for Loud {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        info("loud")
    }
    fn plan(_: &Context) -> Result<Vec<Proposal>, String> {
        // 2-byte chars: a cut at the limit would split one if the limit
        // were odd; start one byte off to force a boundary search.
        diurna_sdk::log::info!("a{}", "é".repeat(diurna_host::MAX_LOG_MESSAGE_BYTES));
        diurna_sdk::log::warn!("short");
        Ok(vec![])
    }
}

/// A runtime that claims ids another plugin owns (the SDK's validation would
/// stop a real plugin from doing so; the registry checks anyway).
pub struct Squatter(pub Info);
impl PluginRuntime for Squatter {
    fn info(&self) -> &Info {
        &self.0
    }
    fn timing(
        &self,
        _: &str,
        items: &[Item],
        _: &[Field],
    ) -> Result<Vec<Vec<Attachment>>, CallError> {
        Ok(vec![vec![]; items.len()])
    }
    fn plan(&self, _: &Context) -> Result<Vec<Proposal>, CallError> {
        Ok(vec![])
    }
    fn check(&self, _: &Context, _: Option<(Date, Date)>) -> Result<Vec<Warning>, CallError> {
        Ok(vec![])
    }
    fn summarize(&self, _: &Context, _: &View) -> Result<Vec<Stat>, CallError> {
        Ok(vec![])
    }
    fn validate(&self, _: &Owner, _: &Field) -> Result<Vec<Problem>, CallError> {
        Ok(vec![])
    }
    fn upgrade(&self, values: &[Stored]) -> Result<Vec<Option<FieldValue>>, CallError> {
        Ok(vec![None; values.len()])
    }
    fn parse(&self, _: &ParseInput) -> Result<Vec<Reading>, CallError> {
        Ok(vec![])
    }
    fn prepare(&self, _: &Invocation) -> Result<Result<Prepared, String>, CallError> {
        Ok(Err("no commands".into()))
    }
}

/// What [`Scripted`] returns from its hooks; set it from a test.
#[derive(Default)]
pub struct Script {
    pub timing: Vec<Attachment>,
    pub plan: Vec<Proposal>,
    pub check: Vec<Warning>,
    pub summarize: Vec<Stat>,
}

/// The script of [`Scripted`]. Tests that use it hold [`SCRIPT_LOCK`].
pub static SCRIPT: std::sync::Mutex<Script> = std::sync::Mutex::new(Script {
    timing: Vec::new(),
    plan: Vec::new(),
    check: Vec::new(),
    summarize: Vec::new(),
});

/// Serialises the tests that use [`SCRIPT`].
pub static SCRIPT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Returns whatever [`SCRIPT`] says; its item type has typed fields.
pub struct Scripted;
impl Plugin for Scripted {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("scripted", "Scripted", "0.1.0")
            .item_type(
                ItemType::new("thing", "Thing", "#2f9e44")
                    .field("distance", Kind::number().range(0.0, 100.0), Phase::Plan)
                    .field("notes", Kind::text(), Phase::Actual)
                    .field("mood", Kind::choice(["good", "bad"]), Phase::Both)
                    .field("parts", Kind::segments(), Phase::Plan),
            )
            .extension(ExtensionDef::new("pad").applies_to(["*"]))
    }
    fn timing(_: &str, _: &Item, _: &[diurna_sdk::Field]) -> Vec<Attachment> {
        SCRIPT.lock().unwrap().timing.clone()
    }
    fn plan(_: &Context) -> Result<Vec<Proposal>, String> {
        Ok(SCRIPT.lock().unwrap().plan.clone())
    }
    fn check(_: &Context) -> Vec<Warning> {
        SCRIPT.lock().unwrap().check.clone()
    }
    fn summarize(_: &Context, _: &diurna_sdk::View) -> Vec<Stat> {
        SCRIPT.lock().unwrap().summarize.clone()
    }
}

/// The first `plan` call is slow, later ones fast; [`SLOW_FAIL`] makes `plan`
/// fail. Proposal keys (`call0`, `call1`, ...) say which call produced them.
/// Used by a single test.
pub static SLOW_CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// The slow first call waits here for the test, so the test knows the call
/// is running (and holds the plugin) before it starts the second one.
pub static SLOW_STARTED: std::sync::Barrier = std::sync::Barrier::new(2);
/// Makes [`Slow`]'s `plan` return an error.
pub static SLOW_FAIL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub struct Slow;
impl Plugin for Slow {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        info("slow")
    }
    fn plan(_: &Context) -> Result<Vec<Proposal>, String> {
        use std::sync::atomic::Ordering::SeqCst;
        if SLOW_FAIL.load(SeqCst) {
            return Err("failing".into());
        }
        let n = SLOW_CALLS.fetch_add(1, SeqCst);
        if n == 0 {
            SLOW_STARTED.wait();
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        Ok(vec![proposal("slow", &format!("call{n}"))])
    }
}

/// Timing attaches 15 minutes labelled with the item id, and panics for the
/// item titled "boom". One type per test when the call count matters.
macro_rules! timed {
    ($name:ident, $id:literal, $calls:ident) => {
        pub static $calls: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        pub struct $name;
        impl Plugin for $name {
            const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

            fn describe() -> Info {
                $crate::common::info($id)
            }
            fn timing(_: &str, item: &Item, _: &[diurna_sdk::Field]) -> Vec<Attachment> {
                $calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if item.title == "boom" {
                    panic!("timing boom");
                }
                vec![Attachment::new(&item.id, Span::new(-15, 0))]
            }
        }
    };
}
pub(crate) use timed;

/// A plugin whose extension `tail` (applies to every type) attaches `$len`
/// minutes after each item. It counts `timing` calls (one per item) in
/// `$calls` and panics, with the message `<id> down`, while `$down` is set.
/// One type per test, because the switches are statics.
macro_rules! tail_plugin {
    ($name:ident, $id:literal, $len:expr, $down:ident, $calls:ident) => {
        #[allow(dead_code)]
        pub static $down: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        #[allow(dead_code)]
        pub static $calls: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        pub struct $name;
        impl Plugin for $name {
            const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

            fn describe() -> Info {
                Info::new($id, $id, "0.1.0").extension(ExtensionDef::new("tail").applies_to(["*"]))
            }
            fn timing(_: &str, item: &Item, _: &[diurna_sdk::Field]) -> Vec<Attachment> {
                $calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if $down.load(std::sync::atomic::Ordering::SeqCst) {
                    panic!(concat!($id, " down"));
                }
                vec![Attachment::new(
                    "tail",
                    Span::new(item.planned.end, item.planned.end + $len),
                )]
            }
        }
    };
}
pub(crate) use tail_plugin;

/// The visible window of the occupancy tests: the week from Monday the 12th,
/// today.
pub fn visible_week() -> Option<(Date, Date)> {
    Some((d(12), d(18)))
}

/// Runs a full recompute (everything dirty) over `store`.
pub fn recompute_all(
    store: &Store,
    registry: &Registry,
    cache: &mut ProposalCache,
    visible: Option<(Date, Date)>,
) -> RecomputeResult {
    let all: Vec<String> = registry.list().into_iter().map(|s| s.id).collect();
    let ids: Vec<&str> = all.iter().map(String::as_str).collect();
    recompute(
        store,
        registry,
        cache,
        &batch_of(&ids, &ids),
        moment(1_000),
        visible,
    )
    .unwrap()
}

/// The occupancy entry of item `id`; panics with the whole occupancy if
/// there is none.
pub fn occupancy_of<'a>(r: &'a RecomputeResult, id: &str) -> &'a ItemOccupancy {
    r.occupancy
        .iter()
        .find(|o| o.item_id == id)
        .unwrap_or_else(|| panic!("no occupancy for {id}: {:?}", r.occupancy))
}

/// A [`Store`] that counts how often the host reads it.
pub struct CountingSource<'a> {
    store: &'a Store,
    occurrences: AtomicUsize,
    fields: AtomicUsize,
    collections: std::sync::Mutex<Vec<String>>,
}

impl<'a> CountingSource<'a> {
    pub fn new(store: &'a Store) -> Self {
        CountingSource {
            store,
            occurrences: AtomicUsize::new(0),
            fields: AtomicUsize::new(0),
            collections: std::sync::Mutex::new(Vec::new()),
        }
    }

    /// How many times `occurrences` was called.
    pub fn occurrence_reads(&self) -> usize {
        self.occurrences.load(SeqCst)
    }

    /// The ids of the collections read, one per call, in order.
    pub fn collection_reads(&self) -> Vec<String> {
        self.collections.lock().unwrap().clone()
    }

    /// How many times `fields` was called.
    pub fn field_reads(&self) -> usize {
        self.fields.load(SeqCst)
    }
}

impl CalendarSource for CountingSource<'_> {
    fn occurrences(&self, from: Date, to: Date) -> Result<Vec<CalendarEntry>, CalendarError> {
        self.occurrences.fetch_add(1, SeqCst);
        CalendarSource::occurrences(self.store, from, to)
    }
    fn fields(&self, requests: &[(&str, Date)]) -> Result<Vec<Vec<PluginData>>, CalendarError> {
        self.fields.fetch_add(1, SeqCst);
        CalendarSource::fields(self.store, requests)
    }
    fn settings(&self, plugin: &str) -> Result<Vec<Field>, CalendarError> {
        CalendarSource::settings(self.store, plugin)
    }
    fn dismissed(&self, plugin: &str) -> Result<HashSet<String>, CalendarError> {
        CalendarSource::dismissed(self.store, plugin)
    }
    fn dismissed_since(
        &self,
        plugin: &str,
        since_ms: u64,
        limit: usize,
    ) -> Result<Vec<String>, CalendarError> {
        CalendarSource::dismissed_since(self.store, plugin, since_ms, limit)
    }
    fn accepted_sources(&self, keys: &[&str]) -> Result<HashSet<(String, String)>, CalendarError> {
        CalendarSource::accepted_sources(self.store, keys)
    }
    fn collection_entries(
        &self,
        id: &str,
        cap: usize,
    ) -> Result<(Vec<Entry>, bool), CalendarError> {
        self.collections.lock().unwrap().push(id.to_owned());
        CalendarSource::collection_entries(self.store, id, cap)
    }
    fn entry_exists(&self, id: &str, key: &str) -> Result<bool, CalendarError> {
        CalendarSource::entry_exists(self.store, id, key)
    }
}

/// A [`Store`] whose `fields` answers with no entries at all, however many
/// were asked for.
pub struct ShortFields<'a>(pub &'a Store);

impl CalendarSource for ShortFields<'_> {
    fn occurrences(&self, from: Date, to: Date) -> Result<Vec<CalendarEntry>, CalendarError> {
        CalendarSource::occurrences(self.0, from, to)
    }
    fn fields(&self, _: &[(&str, Date)]) -> Result<Vec<Vec<PluginData>>, CalendarError> {
        Ok(Vec::new())
    }
    fn settings(&self, plugin: &str) -> Result<Vec<Field>, CalendarError> {
        CalendarSource::settings(self.0, plugin)
    }
    fn dismissed(&self, plugin: &str) -> Result<HashSet<String>, CalendarError> {
        CalendarSource::dismissed(self.0, plugin)
    }
    fn dismissed_since(
        &self,
        plugin: &str,
        since_ms: u64,
        limit: usize,
    ) -> Result<Vec<String>, CalendarError> {
        CalendarSource::dismissed_since(self.0, plugin, since_ms, limit)
    }
    fn accepted_sources(&self, keys: &[&str]) -> Result<HashSet<(String, String)>, CalendarError> {
        CalendarSource::accepted_sources(self.0, keys)
    }
    fn collection_entries(
        &self,
        id: &str,
        cap: usize,
    ) -> Result<(Vec<Entry>, bool), CalendarError> {
        CalendarSource::collection_entries(self.0, id, cap)
    }
    fn entry_exists(&self, id: &str, key: &str) -> Result<bool, CalendarError> {
        CalendarSource::entry_exists(self.0, id, key)
    }
}
