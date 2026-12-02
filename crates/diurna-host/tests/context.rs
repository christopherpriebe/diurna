//! Context building (`context_*`): `ContextBuilder` over a real in-memory
//! store.
//!
//! Dates are in October 2026 and today is Monday the 12th, so `d(11)` is
//! yesterday. `Running` (2 days back, 3 ahead) is the planner most tests ask
//! for; `Watcher` has no history request and only takes part in checks.

mod common;

use common::{d, native, new_item, tail_plugin, CountingSource, ShortFields};
use diurna_core::Rule;
use diurna_host::{
    item_id::{self, ItemRef},
    BuiltChecks, BuiltContext, ContextBuilder, ContextError, Moment, OfferedProposal, Registry,
};
use diurna_sdk::prelude::*;
use diurna_store::{EditScope, ItemEdit, NewItem, Store};

/// Today is Monday 2026-10-12, 10:00.
fn moment() -> Moment {
    common::moment(1_000)
}

/// Requests runs and events 2 days back and 3 ahead, has a setting, and
/// declares `run` with fields.
struct Running;
impl Plugin for Running {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("running", "Running", "0.1.0")
            .item_type(ItemType::new("run", "Run", "#e8590c").field(
                "distance",
                Kind::number().unit("km"),
                Phase::Both,
            ))
            .setting(FieldDef::setting("increase", Kind::number()))
            .history(["running/run", "core/event", "core-sleep/night"], 2, 3)
    }
}

/// Asks for nothing and has no settings.
struct Watcher;
impl Plugin for Watcher {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("watcher", "Watcher", "0.1.0")
    }
}

/// Requests nothing.
struct Blind;
impl Plugin for Blind {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("blind", "Blind", "0.1.0")
    }
}

/// Requests tonight's and the coming nights, like a second planner.
struct Sleepy;
impl Plugin for Sleepy {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("core-sleep", "Sleep", "0.1.0")
            .item_type(ItemType::new("night", "Night", "#364fc7"))
            .history(["core-sleep/night"], 0, 3)
    }
}

/// Ten minutes before every item.
struct Overhead;
impl Plugin for Overhead {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("core-overhead", "Overhead", "0.1.0")
            .extension(ExtensionDef::new("steps").applies_to(["*"]))
    }
    fn timing(_: &str, item: &Item, _: &[diurna_sdk::Field]) -> Vec<Attachment> {
        vec![Attachment::new(
            "prep",
            Span::new(item.planned.start - 10, item.planned.start),
        )]
    }
}

/// The plan context of one plugin, from a pass of its own.
fn plan(
    reg: &Registry,
    store: &Store,
    plugin: &str,
    standing: &[OfferedProposal],
) -> Result<BuiltContext, ContextError> {
    ContextBuilder::new(reg, store)
        .pass(moment(), standing, &[plugin], None)?
        .plan_context(plugin)
        .map_err(ContextError::Host)
}

/// The check contexts of all plugins over `from..=to`.
fn checks(
    reg: &Registry,
    store: &Store,
    from: Date,
    to: Date,
    standing: &[OfferedProposal],
) -> BuiltChecks {
    ContextBuilder::new(reg, store)
        .pass(moment(), standing, &[], Some((from, to)))
        .unwrap()
        .check_contexts()
}

fn check_of(built: &BuiltChecks, plugin: &str) -> Context {
    built
        .contexts
        .iter()
        .find(|(id, _)| id == plugin)
        .unwrap()
        .1
        .clone()
}

fn registry() -> Registry {
    let registry = Registry::new();
    registry.register(native::<Running>()).unwrap();
    registry.register(native::<Watcher>()).unwrap();
    registry
}

/// Stores a one-off item and returns its id.
fn add(store: &mut Store, type_id: &str, title: &str, date: Date, start: i32, dur: i32) -> String {
    store
        .create_item(&new_item(type_id, title, date, start, dur))
        .unwrap()
}

/// A daily series starting on the 1st.
fn add_daily(store: &mut Store, type_id: &str, title: &str) -> String {
    store
        .create_item(&NewItem {
            recur: Some(Rule::Daily),
            ..new_item(type_id, title, d(1), 420, 30)
        })
        .unwrap()
}

fn titles(items: &[Item]) -> Vec<&str> {
    items.iter().map(|i| i.title.as_str()).collect()
}

fn standing(plugin: &str, key: &str, type_id: &str, date: Date, planned: Span) -> OfferedProposal {
    OfferedProposal {
        plugin: plugin.into(),
        proposal: Proposal::new(key, type_id, "Night", date, planned, "usual").mode(Mode::Standing),
    }
}

/// The standing proposal `core-sleep` makes for the night starting on
/// October `day`, 23:00 to 07:00.
fn sleep_night(day: u8) -> OfferedProposal {
    standing(
        "core-sleep",
        &format!("sleep:2026-10-{day:02}"),
        "core-sleep/night",
        d(day),
        Span::new(1380, 1860),
    )
}

#[test]
fn context_plan_respects_history_types_and_range() {
    let mut store = Store::open_in_memory().unwrap();
    add(&mut store, "running/run", "too early", d(9), 420, 30);
    add(&mut store, "running/run", "first day", d(10), 420, 30);
    add(&mut store, "core/event", "meeting", d(12), 540, 60);
    add(&mut store, "running/run", "last day", d(15), 420, 30);
    add(&mut store, "running/run", "too late", d(16), 420, 30);
    add(&mut store, "other/thing", "not requested", d(12), 480, 30);

    let reg = registry();
    let built = plan(&reg, &store, "running", &[]).unwrap();
    let ctx = built.context;

    assert_eq!(titles(&ctx.items), ["first day", "meeting", "last day"]);
    assert_eq!((ctx.today, ctx.now), (d(12), 600));
    assert_eq!(ctx.horizon_end, d(15));
    assert_eq!(built.attachments.len(), ctx.items.len());
}

#[test]
fn context_plan_with_no_history_request_has_no_items() {
    let mut store = Store::open_in_memory().unwrap();
    add(&mut store, "running/run", "run", d(12), 420, 30);
    let reg = registry();
    reg.register(native::<Blind>()).unwrap();
    let ctx = plan(&reg, &store, "blind", &[]).unwrap().context;
    assert!(ctx.items.is_empty());
    assert_eq!(ctx.horizon_end, d(12));
}

#[test]
fn context_unknown_plugin_is_an_error() {
    let store = Store::open_in_memory().unwrap();
    let reg = registry();
    // Unknown in the request.
    assert!(matches!(
        plan(&reg, &store, "nobody", &[]),
        Err(ContextError::Host(_))
    ));
    // Known plugin, but not part of the pass.
    let pass = ContextBuilder::new(&reg, &store)
        .pass(moment(), &[], &["running"], None)
        .unwrap();
    assert!(pass.plan_context("watcher").is_err());
}

#[test]
fn context_items_carry_calendar_data() {
    let mut store = Store::open_in_memory().unwrap();
    let id = add(&mut store, "running/run", "Tempo", d(12), 420, 45);
    store.set_actual(&id, d(12), Span::new(425, 480)).unwrap();
    let reg = registry();
    let item = &plan(&reg, &store, "running", &[]).unwrap().context.items[0];
    assert_eq!(item.id, id);
    assert_eq!(item.type_id, "running/run");
    assert_eq!(item.date, d(12));
    assert_eq!(item.planned, Span::new(420, 465));
    assert_eq!(item.actual, Some(Span::new(425, 480)));
    assert_eq!(item.source, None);
    // The logged actual (425..480) is busy too: the plan joined by what happened.
    assert_eq!(item.occupied, Span::new(420, 480));
}

#[test]
fn context_series_occurrence_ids_are_stable_and_map_back() {
    let mut store = Store::open_in_memory().unwrap();
    let series = add_daily(&mut store, "running/run", "Daily");
    let detached = store
        .edit_occurrence(
            &series,
            d(13),
            EditScope::This,
            &ItemEdit {
                title: Some("Moved".into()),
                ..ItemEdit::default()
            },
        )
        .unwrap();
    let reg = registry();
    let build = || plan(&reg, &store, "running", &[]).unwrap().context;
    let first = build();
    let second = build();

    let all: Vec<_> = first.items.iter().map(|i| i.id.clone()).collect();
    assert_eq!(
        all,
        second
            .items
            .iter()
            .map(|i| i.id.clone())
            .collect::<Vec<_>>()
    );
    assert!(all.contains(&format!("{series}@2026-10-12")));
    assert!(all.contains(&format!("{series}@2026-10-14")));
    // The detached copy is a one-off: its own id, and the series day is gone.
    assert!(all.contains(&detached));
    assert!(!all.contains(&format!("{series}@2026-10-13")));
    let unique: std::collections::HashSet<_> = all.iter().collect();
    assert_eq!(unique.len(), all.len());

    assert_eq!(
        item_id::parse(&format!("{series}@2026-10-12")),
        ItemRef::Occurrence {
            item_id: series,
            date: d(12)
        }
    );
    assert_eq!(item_id::parse(&detached), ItemRef::Item { id: detached });
}

#[test]
fn context_per_day_fields_are_merged_into_item_data() {
    let mut store = Store::open_in_memory().unwrap();
    let series = add_daily(&mut store, "running/run", "Daily");
    let set = |store: &mut Store, plugin: &str, day, key, phase, v| {
        store
            .set_field(&series, day, plugin, key, phase, &FieldValue::Number(v))
            .unwrap()
    };
    set(&mut store, "running", None, "distance", Phase::Plan, 8.0);
    set(
        &mut store,
        "running",
        Some(d(13)),
        "distance",
        Phase::Plan,
        12.0,
    );
    set(&mut store, "other", None, "load", Phase::Plan, 3.0);

    let reg = registry();
    let items = plan(&reg, &store, "running", &[]).unwrap().context.items;
    let on = |day| items.iter().find(|i| i.date == day).unwrap();
    let distance = |item: &Item| {
        item.data
            .iter()
            .find(|p| p.plugin == "running")
            .unwrap()
            .plan[0]
            .value
            .clone()
    };
    assert_eq!(distance(on(d(12))), FieldValue::Number(8.0));
    assert_eq!(distance(on(d(13))), FieldValue::Number(12.0));
    // All plugins' data is present, not just the requester's.
    assert!(on(d(12)).data.iter().any(|p| p.plugin == "other"));
}

#[test]
fn context_settings_of_the_plugin_are_included() {
    let mut store = Store::open_in_memory().unwrap();
    store
        .set_setting("running", "increase", &FieldValue::Number(0.1))
        .unwrap();
    store
        .set_setting("watcher", "quiet", &FieldValue::Flag(true))
        .unwrap();
    let reg = registry();

    let planned = plan(&reg, &store, "running", &[]).unwrap().context;
    assert_eq!(
        planned.settings,
        [Field::new("increase", FieldValue::Number(0.1))]
    );
    let check = check_of(&checks(&reg, &store, d(12), d(12), &[]), "watcher");
    assert_eq!(
        check.settings,
        [Field::new("quiet", FieldValue::Flag(true))]
    );
}

#[test]
fn context_occupied_includes_attachments_of_extensions() {
    let mut store = Store::open_in_memory().unwrap();
    add(&mut store, "running/run", "Run", d(12), 420, 30);
    let reg = registry();
    reg.register(native::<Overhead>()).unwrap();
    let built = plan(&reg, &store, "running", &[]).unwrap();
    assert_eq!(built.context.items[0].occupied, Span::new(410, 450));
    assert_eq!(built.attachments[0][0].label, "prep");
}

#[test]
fn context_standing_proposals_become_items_with_d22_ids() {
    let store = Store::open_in_memory().unwrap();
    let reg = registry();
    reg.register(native::<Overhead>()).unwrap();
    let mut night = sleep_night(13);
    night.proposal = night
        .proposal
        .field("quality", FieldValue::Choice("good".into()));
    let ghost = OfferedProposal {
        proposal: Proposal::new(
            "sleep:2026-10-14",
            "core-sleep/night",
            "Night",
            d(14),
            Span::new(1380, 1860),
            "usual",
        ),
        ..night.clone()
    };
    let last_night = sleep_night(11);
    let tonight = sleep_night(12);
    let beyond = sleep_night(20);
    let unrequested = standing(
        "other",
        "o:2026-10-13",
        "other/thing",
        d(13),
        Span::new(600, 660),
    );

    let ctx = plan(
        &reg,
        &store,
        "running",
        &[
            night.clone(),
            ghost,
            last_night,
            tonight,
            beyond,
            unrequested,
        ],
    )
    .unwrap()
    .context;

    let found: Vec<_> = ctx.items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(
        found,
        [
            // Last night's runs into this morning (D24).
            "proposal:core-sleep:sleep:2026-10-11",
            "proposal:core-sleep:sleep:2026-10-12",
            "proposal:core-sleep:sleep:2026-10-13"
        ]
    );
    let item = &ctx.items[2];
    assert_eq!(item.source.as_deref(), Some("sleep:2026-10-13"));
    assert_eq!(item.type_id, "core-sleep/night");
    assert_eq!(
        (item.date, item.planned, item.actual),
        (d(13), Span::new(1380, 1860), None)
    );
    // Extensions apply to proposals too.
    assert_eq!(item.occupied, Span::new(1370, 1860));
    assert_eq!(
        item.data,
        [PluginData {
            plugin: "core-sleep".into(),
            plan: vec![Field::new("quality", FieldValue::Choice("good".into()))],
            actual: vec![],
        }]
    );
    assert_eq!(
        item_id::parse(&item.id),
        ItemRef::Proposal {
            plugin: "core-sleep".into(),
            key: "sleep:2026-10-13".into()
        }
    );
}

#[test]
fn context_accepted_standing_proposal_is_not_listed_twice() {
    let mut store = Store::open_in_memory().unwrap();
    store
        .create_item(&NewItem {
            source: Some("sleep:2026-10-13".into()),
            ..new_item("core-sleep/night", "Night", d(13), 1380, 480)
        })
        .unwrap();
    let reg = registry();
    let proposals = [sleep_night(13), sleep_night(14)];
    let ctx = plan(&reg, &store, "running", &proposals).unwrap().context;
    let found: Vec<_> = ctx
        .items
        .iter()
        .map(|i| (i.id.starts_with("proposal:"), i.source.clone().unwrap()))
        .collect();
    assert_eq!(
        found,
        [
            (false, "sleep:2026-10-13".to_string()),
            (true, "sleep:2026-10-14".to_string())
        ]
    );
}

#[test]
fn context_check_includes_all_plugins_items_in_the_window() {
    let mut store = Store::open_in_memory().unwrap();
    add(&mut store, "running/run", "run", d(12), 420, 30);
    add(&mut store, "other/thing", "other", d(13), 480, 30);
    add(&mut store, "core/event", "late", d(15), 480, 30);
    // Starts the evening before the window and runs into it.
    add(
        &mut store,
        "core-sleep/night",
        "last night",
        d(11),
        1380,
        480,
    );
    add(&mut store, "core-sleep/night", "ancient", d(9), 1380, 480);
    let reg = registry();
    let tonight = sleep_night(12);
    let outside = sleep_night(16);

    let built = checks(&reg, &store, d(12), d(14), &[tonight, outside]);
    let ctx = check_of(&built, "watcher");

    // The request-less plugin still sees every plugin's items. "last night"
    // started on 11th and runs into the window; "ancient" does not.
    assert_eq!(titles(&ctx.items), ["last night", "run", "Night", "other"]);
    assert_eq!(ctx.horizon_end, d(14));
    assert_eq!((ctx.today, ctx.now), (d(12), 600));
    assert_eq!(built.attachments.len(), built.contexts.len());
    for ((_, ctx), attachments) in built.contexts.iter().zip(&built.attachments) {
        assert_eq!(attachments.len(), ctx.items.len());
    }
}

#[test]
fn context_check_includes_the_plugins_history_request_once() {
    // Running asks for runs, events and nights from 2 days back to 3 ahead
    // (today is the 12th); the window is just the 14th.
    let mut store = Store::open_in_memory().unwrap();
    add(&mut store, "running/run", "hist", d(10), 420, 30);
    add(&mut store, "other/thing", "unrequested", d(10), 420, 30);
    add(&mut store, "core/event", "event", d(13), 540, 60);
    add(&mut store, "running/run", "in window", d(14), 420, 30);
    add(&mut store, "other/thing", "other in window", d(14), 480, 30);
    add(&mut store, "core/event", "past the horizon", d(16), 540, 60);
    let reg = registry();
    let built = checks(&reg, &store, d(14), d(14), &[]);

    // History items first by date, the item in both ranges once.
    assert_eq!(
        titles(&check_of(&built, "running").items),
        ["hist", "event", "in window", "other in window"]
    );
    // A plugin without a request sees the window only.
    assert_eq!(
        titles(&check_of(&built, "watcher").items),
        ["in window", "other in window"]
    );
    assert_eq!(built.attachments[0].len(), 4);
    assert_eq!(built.attachments[1].len(), 2);
}

#[test]
fn context_check_history_takes_standing_proposals_of_requested_types_from_today() {
    let store = Store::open_in_memory().unwrap();
    let reg = registry();
    // The 13th is in running's range but outside the window; the 16th is
    // past its horizon.
    let proposals = [sleep_night(13), sleep_night(16)];
    let built = checks(&reg, &store, d(14), d(14), &proposals);
    assert_eq!(
        check_of(&built, "running")
            .items
            .iter()
            .map(|i| i.source.clone().unwrap())
            .collect::<Vec<_>>(),
        ["sleep:2026-10-13"]
    );
    // The watcher has no request: it gets the 13th only as the night that
    // runs into the window, and never the one past it.
    assert_eq!(check_of(&built, "watcher").items.len(), 1);
}

#[test]
fn context_check_contexts_share_items_and_differ_in_settings() {
    let mut store = Store::open_in_memory().unwrap();
    add(&mut store, "running/run", "run", d(12), 420, 30);
    store
        .set_setting("running", "increase", &FieldValue::Number(0.2))
        .unwrap();
    let reg = registry();
    reg.register(native::<Overhead>()).unwrap();
    let built = checks(&reg, &store, d(12), d(12), &[]);

    let names: Vec<_> = built.contexts.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(names, ["running", "watcher", "core-overhead"]);
    let (_, running) = &built.contexts[0];
    let (_, watcher) = &built.contexts[1];
    assert_eq!(running.items, watcher.items);
    assert_eq!(running.items[0].occupied, Span::new(410, 450));
    assert_eq!(running.settings.len(), 1);
    assert!(watcher.settings.is_empty());
}

#[test]
fn context_stale_timing_is_reported_but_the_context_is_built() {
    use std::sync::atomic::Ordering::SeqCst;
    tail_plugin!(Fragile, "fragile", 5, DOWN, FRAGILE_CALLS);
    let mut store = Store::open_in_memory().unwrap();
    add(&mut store, "running/run", "run", d(12), 420, 30);
    let reg = registry();
    reg.register(native::<Fragile>()).unwrap();
    let builder = ContextBuilder::new(&reg, &store);
    let fresh = builder.pass(moment(), &[], &["running"], None).unwrap();
    assert!(fresh.stale().is_empty());

    DOWN.store(true, SeqCst);
    let pass = builder.pass(moment(), &[], &["running"], None).unwrap();
    assert_eq!(pass.stale().len(), 1);
    assert_eq!(pass.stale()[0].extension, "fragile/tail");
    let built = pass.plan_context("running").unwrap();
    assert_eq!(built.context.items[0].occupied, Span::new(420, 455));
}

// Counts `timing` calls per item and fails the batch when told to.
tail_plugin!(Counting, "counting", 5, FAIL, CALLS);

#[test]
fn context_pass_asks_each_extension_once_for_all_contexts() {
    use std::sync::atomic::Ordering::SeqCst;
    let mut store = Store::open_in_memory().unwrap();
    // Both plan windows and the check window cover these two items.
    add(&mut store, "running/run", "run", d(12), 420, 30);
    add(&mut store, "core-sleep/night", "night", d(13), 1380, 480);
    let reg = registry();
    reg.register(native::<Sleepy>()).unwrap();
    reg.register(native::<Counting>()).unwrap();

    CALLS.store(0, SeqCst);
    let pass = ContextBuilder::new(&reg, &store)
        .pass(
            moment(),
            &[],
            &["running", "core-sleep"],
            Some((d(12), d(14))),
        )
        .unwrap();
    let running = pass.plan_context("running").unwrap();
    let sleep = pass.plan_context("core-sleep").unwrap();
    let checks = pass.check_contexts();

    // Each item was timed once, though three kinds of context were built.
    assert_eq!(CALLS.load(SeqCst), 2);
    assert_eq!(running.context.items.len(), 2);
    assert_eq!(sleep.context.items.len(), 1);
    assert_eq!(checks.contexts.len(), 4);
    assert!(running
        .context
        .items
        .iter()
        .all(|i| i.occupied.end == i.planned.end + 5));

    // One batch is one health event: a failing pass counts a single failure.
    FAIL.store(true, SeqCst);
    let pass = ContextBuilder::new(&reg, &store)
        .pass(
            moment(),
            &[],
            &["running", "core-sleep"],
            Some((d(12), d(14))),
        )
        .unwrap();
    FAIL.store(false, SeqCst);
    assert_eq!(pass.stale().len(), 1);
    assert_eq!(reg.health("counting").unwrap().consecutive_failures(), 1);
}

#[test]
fn context_plan_excludes_the_requesters_own_standing_proposals() {
    let store = Store::open_in_memory().unwrap();
    let reg = registry();
    reg.register(native::<Sleepy>()).unwrap();
    let own = sleep_night(13);
    let theirs = standing(
        "someone",
        "night:2026-10-14",
        "core-sleep/night",
        d(14),
        Span::new(1380, 1860),
    );
    let proposals = [own, theirs];

    let pass = ContextBuilder::new(&reg, &store)
        .pass(
            moment(),
            &proposals,
            &["running", "core-sleep"],
            Some((d(12), d(15))),
        )
        .unwrap();
    let ids_of = |ctx: &Context| ctx.items.iter().map(|i| i.id.clone()).collect::<Vec<_>>();

    // Sleep's own proposal is not fed back to it; the other one is.
    assert_eq!(
        ids_of(&pass.plan_context("core-sleep").unwrap().context),
        ["proposal:someone:night:2026-10-14"]
    );
    // Other planners and rules see both.
    assert_eq!(
        ids_of(&pass.plan_context("running").unwrap().context).len(),
        2
    );
    let checks = pass.check_contexts();
    assert_eq!(ids_of(&check_of(&checks, "core-sleep")).len(), 2);
}

#[test]
fn context_plan_includes_yesterdays_proposal_that_runs_into_today() {
    let store = Store::open_in_memory().unwrap();
    let reg = registry();
    let crossing = sleep_night(11);
    let ends_before_midnight = standing(
        "core-sleep",
        "early:2026-10-11",
        "core-sleep/night",
        d(11),
        Span::new(1200, 1380),
    );
    let older = sleep_night(10);

    let ctx = plan(
        &reg,
        &store,
        "running",
        &[crossing, ends_before_midnight, older],
    )
    .unwrap()
    .context;
    let found: Vec<_> = ctx.items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(found, ["proposal:core-sleep:sleep:2026-10-11"]);
}

#[test]
fn context_proposal_whose_attachments_cross_midnight_counts_as_crossing() {
    let store = Store::open_in_memory().unwrap();
    let reg = registry();
    struct Wake;
    impl Plugin for Wake {
        const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

        fn describe() -> Info {
            Info::new("wake", "Wake", "0.1.0")
                .extension(ExtensionDef::new("after").applies_to(["core-sleep/night"]))
        }
        fn timing(_: &str, item: &Item, _: &[diurna_sdk::Field]) -> Vec<Attachment> {
            vec![Attachment::new(
                "w",
                Span::new(item.planned.end, item.planned.end + 90),
            )]
        }
    }
    reg.register(native::<Wake>()).unwrap();
    // The plan ends at 23:30, the attachment carries it past midnight.
    let late = standing(
        "core-sleep",
        "nap:2026-10-11",
        "core-sleep/night",
        d(11),
        Span::new(1300, 1410),
    );
    let ctx = plan(&reg, &store, "running", &[late]).unwrap().context;
    assert_eq!(ctx.items.len(), 1);
    assert_eq!(ctx.items[0].occupied, Span::new(1300, 1500));
}

#[test]
fn context_check_takes_previous_day_items_only_when_they_cross_midnight() {
    let mut store = Store::open_in_memory().unwrap();
    // On visible_from - 1: one crossing, one not. On visible_from - 2: one
    // that crosses two midnights' worth would still be before the lookback.
    add(&mut store, "core/event", "crosses", d(11), 1380, 120);
    add(&mut store, "core/event", "stays inside", d(11), 600, 60);
    add(&mut store, "core/event", "two days back", d(10), 1380, 120);
    add(&mut store, "core/event", "today", d(12), 600, 60);
    let reg = registry();
    let crossing_proposal = standing(
        "core-sleep",
        "sleep:2026-10-11",
        "core-sleep/night",
        d(11),
        Span::new(1400, 1860),
    );
    let inside_proposal = standing(
        "core-sleep",
        "nap:2026-10-11",
        "core-sleep/night",
        d(11),
        Span::new(600, 660),
    );

    let built = checks(
        &reg,
        &store,
        d(12),
        d(12),
        &[crossing_proposal, inside_proposal],
    );
    let ctx = check_of(&built, "watcher");
    assert_eq!(titles(&ctx.items), ["crosses", "Night", "today"]);
}

#[test]
fn context_check_lookback_excludes_an_item_ending_exactly_at_midnight() {
    let mut store = Store::open_in_memory().unwrap();
    // Ends at 1440: the last minute of the day, nothing runs into the 12th.
    add(&mut store, "core/event", "ends 1440", d(11), 1380, 60);
    // Ends at 1441: one minute into the 12th.
    add(&mut store, "core/event", "ends 1441", d(11), 1381, 60);
    add(&mut store, "core/event", "today", d(12), 600, 60);
    let reg = registry();

    let built = checks(&reg, &store, d(12), d(12), &[]);
    let ctx = check_of(&built, "watcher");
    assert_eq!(titles(&ctx.items), ["ends 1441", "today"]);
}

#[test]
fn context_plan_takes_real_items_from_the_day_before_history_only_if_they_cross_midnight() {
    /// History starts today (days_back = 0).
    struct TodayOnly;
    impl Plugin for TodayOnly {
        const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

        fn describe() -> Info {
            Info::new("today-only", "Today only", "0.1.0").history(
                ["core-sleep/night", "core/event"],
                0,
                1,
            )
        }
    }
    let mut store = Store::open_in_memory().unwrap();
    add(
        &mut store,
        "core-sleep/night",
        "logged night",
        d(11),
        1380,
        480,
    );
    add(&mut store, "core/event", "yesterday noon", d(11), 720, 60);
    add(
        &mut store,
        "core-sleep/night",
        "two nights ago",
        d(10),
        1380,
        480,
    );
    add(&mut store, "core/event", "today", d(12), 600, 60);
    let reg = registry();
    reg.register(native::<TodayOnly>()).unwrap();

    let ctx = plan(&reg, &store, "today-only", &[]).unwrap().context;
    assert_eq!(titles(&ctx.items), ["logged night", "today"]);
}

#[test]
fn context_plan_lookback_excludes_an_item_ending_exactly_at_midnight() {
    /// History starts today (days_back = 0).
    struct TodayOnly;
    impl Plugin for TodayOnly {
        const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

        fn describe() -> Info {
            Info::new("today-only", "Today only", "0.1.0").history(["core/event"], 0, 1)
        }
    }
    let mut store = Store::open_in_memory().unwrap();
    add(&mut store, "core/event", "ends 1440", d(11), 1380, 60);
    add(&mut store, "core/event", "ends 1441", d(11), 1381, 60);
    add(&mut store, "core/event", "today", d(12), 600, 60);
    let reg = registry();
    reg.register(native::<TodayOnly>()).unwrap();

    let ctx = plan(&reg, &store, "today-only", &[]).unwrap().context;
    assert_eq!(titles(&ctx.items), ["ends 1441", "today"]);
}

#[test]
fn context_pass_times_only_the_requested_windows_not_the_gap_between() {
    use std::sync::atomic::Ordering::SeqCst;
    // Attaches nothing (an empty span), but counts the items it is asked about.
    tail_plugin!(Count, "count-gap", 0, DOWN, TIMED);
    let day = |m, d| Date::new(2026 + i32::from(m < 6), m, d).unwrap();
    let mut store = Store::open_in_memory().unwrap();
    add(&mut store, "running/run", "near", d(12), 420, 30);
    add(&mut store, "running/run", "in the gap", day(12, 1), 420, 30);
    add(&mut store, "core/event", "far", day(4, 11), 540, 60);
    // Near the plan window but not in it: a requested type one day past the
    // horizon, and an unrequested type inside it. Neither is loaded or timed.
    add(&mut store, "core/event", "past the horizon", d(16), 540, 60);
    add(&mut store, "other/thing", "unrequested", d(12), 480, 30);
    let reg = registry();
    reg.register(native::<Count>()).unwrap();

    TIMED.store(0, SeqCst);
    // The visible window is six months after today; running looks 2 days
    // back and 3 ahead.
    let pass = ContextBuilder::new(&reg, &store)
        .pass(moment(), &[], &["running"], Some((day(4, 10), day(4, 12))))
        .unwrap();
    assert_eq!(TIMED.load(SeqCst), 2);
    assert_eq!(
        titles(&pass.plan_context("running").unwrap().context.items),
        ["near"]
    );
    let checks = pass.check_contexts();
    // Its own history ("near") comes along with the far window (D41).
    assert_eq!(titles(&check_of(&checks, "running").items), ["near", "far"]);
}

#[test]
fn context_pass_merges_overlapping_windows_without_duplicating_items() {
    let mut store = Store::open_in_memory().unwrap();
    add(&mut store, "running/run", "shared", d(13), 420, 30);
    let reg = registry();
    let source = CountingSource::new(&store);
    let pass = ContextBuilder::new(&reg, &source)
        .pass(moment(), &[], &["running"], Some((d(12), d(14))))
        .unwrap();
    assert_eq!(
        titles(&pass.plan_context("running").unwrap().context.items),
        ["shared"]
    );
    assert_eq!(
        titles(&check_of(&pass.check_contexts(), "running").items),
        ["shared"]
    );
    // The plan and check windows overlap: one read of each kind serves both.
    assert_eq!(source.occurrence_reads(), 1);
    assert_eq!(source.field_reads(), 1);
}

#[test]
fn context_source_returning_too_few_field_entries_is_an_error() {
    let mut store = Store::open_in_memory().unwrap();
    add(&mut store, "running/run", "run", d(12), 420, 30);
    let reg = registry();
    let source = ShortFields(&store);
    let result = ContextBuilder::new(&reg, &source).pass(moment(), &[], &["running"], None);
    assert!(matches!(result, Err(ContextError::Calendar(_))));
}

// --- 0.2: defaults, dismissed keys, ranges, "*" and the summarize view ---------

/// Has a setting with a default and one without.
struct Defaulted;
impl Plugin for Defaulted {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("defaulted", "Defaulted", "0.1.0")
            .setting(
                FieldDef::setting("limit", Kind::number().range(0.0, 10.0))
                    .default(FieldValue::Number(5.0)),
            )
            .setting(FieldDef::setting("note", Kind::text()))
            .setting(FieldDef::setting("at", Kind::time()).default(FieldValue::Time(480)))
            .extension(ExtensionDef::new("pad").applies_to(["*"]))
            .history(["defaulted/thing"], 1, 1)
    }
}

fn settings_of(ctx: &Context) -> Vec<(&str, &FieldValue)> {
    ctx.settings
        .iter()
        .map(|f| (f.key.as_str(), &f.value))
        .collect()
}

#[test]
fn context_settings_include_declared_defaults() {
    let store = Store::open_in_memory().unwrap();
    let reg = Registry::new();
    reg.register(native::<Defaulted>()).unwrap();

    // Nothing stored: the defaults, ordered by key; a setting without a
    // default stays absent.
    let ctx = plan(&reg, &store, "defaulted", &[]).unwrap().context;
    assert_eq!(
        settings_of(&ctx),
        [
            ("at", &FieldValue::Time(480)),
            ("limit", &FieldValue::Number(5.0))
        ]
    );

    // A stored value wins over the default; the others stay.
    let mut store = store;
    store
        .set_setting("defaulted", "limit", &FieldValue::Number(9.0))
        .unwrap();
    store
        .set_setting("defaulted", "note", &FieldValue::Text("hi".into()))
        .unwrap();
    for ctx in [
        plan(&reg, &store, "defaulted", &[]).unwrap().context,
        check_of(&checks(&reg, &store, d(12), d(12), &[]), "defaulted"),
    ] {
        assert_eq!(
            settings_of(&ctx),
            [
                ("at", &FieldValue::Time(480)),
                ("limit", &FieldValue::Number(9.0)),
                ("note", &FieldValue::Text("hi".into()))
            ]
        );
    }
}

#[test]
fn context_plan_carries_dismissed_keys() {
    let mut store = Store::open_in_memory().unwrap();
    let reg = Registry::new();
    reg.register(native::<Running>()).unwrap();
    reg.register(native::<Watcher>()).unwrap();
    // `moment()` is 2026-10-12 10:00 at 1_000 ms; day = 86_400_000 ms. Running
    // looks 2 days back: from the midnight of the 10th.
    let day_ms = 86_400_000_u64;
    let m = Moment {
        today: d(12),
        now: 600,
        now_ms: 5 * day_ms,
    };
    let start = 5 * day_ms - 600 * 60_000 - 2 * day_ms;
    let at = |offset: i64| i64::try_from(start).unwrap() + offset;
    store.dismiss_proposal("running", "old", at(-1)).unwrap();
    store.dismiss_proposal("running", "first", at(0)).unwrap();
    store.dismiss_proposal("running", "second", at(10)).unwrap();
    store.dismiss_proposal("running", "newest", at(20)).unwrap();
    // Watcher looks back no days: from today's midnight.
    store
        .dismiss_proposal(
            "watcher",
            "not mine",
            at(i64::try_from(2 * day_ms).unwrap()),
        )
        .unwrap();

    let pass = ContextBuilder::new(&reg, &store)
        .pass(m, &[], &["running", "watcher"], None)
        .unwrap();
    let running = pass.plan_context("running").unwrap().context;
    // Newest first, own keys only, only inside the history window.
    assert_eq!(running.dismissed, ["newest", "second", "first"]);
    assert_eq!(
        pass.plan_context("watcher").unwrap().context.dismissed,
        ["not mine"]
    );

    // Check and summarize contexts do not carry them.
    let checks = pass.check_contexts();
    assert!(checks.contexts.is_empty());
    let pass = ContextBuilder::new(&reg, &store)
        .pass_for(
            m,
            &[],
            &diurna_host::PassRequest {
                summarize: &["running"],
                ..Default::default()
            },
        )
        .unwrap();
    assert!(pass
        .summarize_context("running")
        .unwrap()
        .context
        .dismissed
        .is_empty());
}

/// Two ranges: events a week back and nothing ahead, runs only ahead.
struct TwoRanges;
impl Plugin for TwoRanges {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("ranges", "Ranges", "0.1.0")
            .history(["core/event"], 7, 0)
            .history_range(["core/block"], 0, 3)
    }
}

/// Asks for every type, two days back.
struct Everything;
impl Plugin for Everything {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("everything", "Everything", "0.1.0").history(["*"], 2, 1)
    }
}

fn ctx_titles(ctx: &Context) -> Vec<&str> {
    ctx.items.iter().map(|i| i.title.as_str()).collect()
}

#[test]
fn context_history_ranges_apply_each_to_its_own_types() {
    let mut store = Store::open_in_memory().unwrap();
    let reg = Registry::new();
    reg.register(native::<TwoRanges>()).unwrap();
    for (title, type_id, date) in [
        ("old event", "core/event", d(7)),
        ("future event", "core/event", d(13)),
        ("old block", "core/block", d(7)),
        ("block ahead", "core/block", d(14)),
        ("block too far", "core/block", d(16)),
    ] {
        store
            .create_item(&new_item(type_id, title, date, 600, 60))
            .unwrap();
    }
    let ctx = plan(&reg, &store, "ranges", &[]).unwrap().context;
    // Events: 5th to the 12th. Blocks: the 12th to the 15th.
    assert_eq!(ctx_titles(&ctx), ["old event", "block ahead"]);
    assert_eq!(ctx.horizon_end, d(15), "the widest range ahead");
}

#[test]
fn context_history_of_all_types_takes_every_item_in_its_window() {
    let mut store = Store::open_in_memory().unwrap();
    let reg = Registry::new();
    reg.register(native::<Everything>()).unwrap();
    for (title, type_id, date) in [
        ("event", "core/event", d(11)),
        ("night", "core-sleep/night", d(12)),
        ("whatever", "someone/else", d(13)),
        ("out of range", "core/event", d(9)),
    ] {
        store
            .create_item(&new_item(type_id, title, date, 600, 60))
            .unwrap();
    }
    let ctx = plan(&reg, &store, "everything", &[]).unwrap().context;
    assert_eq!(ctx_titles(&ctx), ["event", "night", "whatever"]);
}

/// Wants runs over the view, nothing else.
struct Viewer;
impl Plugin for Viewer {
    const HOOKS: &'static [diurna_sdk::Hook] = &[Hook::Summarize];

    fn describe() -> Info {
        Info::new("viewer", "Viewer", "0.1.0").history(["core/event"], 1, 0)
    }
}

#[test]
fn context_summarize_adds_the_requested_types_over_the_view() {
    let mut store = Store::open_in_memory().unwrap();
    let reg = Registry::new();
    reg.register(native::<Viewer>()).unwrap();
    for (title, type_id, date) in [
        ("yesterday", "core/event", d(11)),
        ("this month", "core/event", d(3)),
        ("other type", "core/block", d(3)),
        ("after the view", "core/event", d(5)),
    ] {
        store
            .create_item(&new_item(type_id, title, date, 600, 60))
            .unwrap();
    }
    let view = View {
        kind: ViewKind::Month,
        start: d(1),
        end: d(4),
    };
    let pass = ContextBuilder::new(&reg, &store)
        .pass_for(
            moment(),
            &[],
            &diurna_host::PassRequest {
                summarize: &["viewer"],
                view: Some(view),
                ..Default::default()
            },
        )
        .unwrap();
    let ctx = pass.summarize_context("viewer").unwrap().context;
    // The history request (yesterday) plus the requested type over the view.
    assert_eq!(ctx_titles(&ctx), ["this month", "yesterday"]);
    // Not asked for in this pass.
    assert!(pass.plan_context("viewer").is_err());
}
