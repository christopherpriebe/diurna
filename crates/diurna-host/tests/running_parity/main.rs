//! Native vs WASM parity of the running plugin: the same plugin as an rlib in
//! a `NativeRuntime` and as a component built for `wasm32-wasip2` in a
//! `WasmRuntime`, called with the same data-rich contexts. Every hook must
//! answer exactly alike: `info`, `plan`, `check`, `summarize` and `timing`
//! for `running/prep`.
//!
//! The plan, summarize and check contexts are built by the host's own
//! `ContextBuilder` over an in-memory calendar (D41 for the check windows),
//! with the running plugin and a travel-time plugin registered, so `occupied`
//! spans (warm-up and cool-down, travel) and the request-shaped history come
//! from the real code and cannot drift from a hand-written copy.
//!
//! The running plugin reads item data heavily (logged km, pace, effort, types,
//! warm-up and cool-down) and settings of every kind, so a conversion mix-up
//! between the host and the guest (swapped fields, a wrong unit, a dropped
//! phase) changes its answers. The sample plugin ignores item data and cannot
//! catch that. The contexts therefore use realistic calendars: several weeks
//! of logged runs, planned nights with late bedtimes, events and blocks, a
//! cutback week, a week in progress, every kind of setting, and calendars
//! that make the jump rule and the consecutive-hard-runs rule warn.
//!
//! Needs the target (`rustup target add wasm32-wasip2`); the tests fail with
//! that hint when it is missing, unless `DIURNA_SKIP_WASM=1` is set.
//!
//! The tests are in this file; the support code is in `running_parity/`:
//! `component` (the two runtimes), `compare` (comparing and timing),
//! `fixtures` (a runner's items), `host` (the in-memory calendar and the
//! host-built contexts) and `scenarios` (the named calendars and the check
//! windows).

#[path = "../common/mod.rs"]
mod common;
mod compare;
mod component;
mod fixtures;
mod host;
mod scenarios;

use std::time::Duration;

use diurna_host::{CallError, CallLimits, PluginRuntime, FUEL_PER_CALL};
use diurna_sdk::prelude::*;

use compare::{native_call, same, wasm_call, Slowest};
use component::{pair, pair_with};
use fixtures::{d, num};
use scenarios::{scenarios, windows};

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[test]
fn running_parity_manifest_matches() {
    let Some(p) = pair() else { return };
    let (wasm, _) = wasm_call("info", || Ok(p.wasm.info()));
    let native = p.native.info();
    assert_eq!(wasm.id, "running");
    // Field by field, so a difference shows where it is.
    assert_eq!(wasm.id, native.id);
    assert_eq!(wasm.name, native.name);
    assert_eq!(wasm.version, native.version);
    same("item_types", &wasm.item_types, &native.item_types);
    same("extensions", &wasm.extensions, &native.extensions);
    same("settings", &wasm.settings, &native.settings);
    assert_eq!(wasm.history, native.history);
    assert_eq!(wasm.permissions, native.permissions);
    assert_eq!(wasm, native);
}

#[test]
fn running_parity_plan_matches_on_every_context() {
    let Some(p) = pair() else { return };
    let mut slowest = Slowest::default();
    let mut proposals = 0;
    for s in scenarios() {
        let what = format!("plan / {}", s.name);
        let (wasm, took) = wasm_call(&what, || p.wasm.plan(&s.ctx));
        slowest.note(&what, took);
        let native = native_call(&what, p.native.plan(&s.ctx));
        same(&what, &wasm, &native);
        proposals += wasm.len();
    }
    // The comparison is not vacuous: the data-rich contexts get real plans.
    assert!(proposals >= 30, "only {proposals} proposals in total");
    slowest.report("plan");
}

#[test]
fn running_parity_the_planner_answers_depend_on_the_data() {
    // Guards the fixtures: the answers differ with item data and settings, so
    // a conversion mix-up could not hide behind identical outputs.
    let Some(p) = pair() else { return };
    let all = scenarios();
    let by_name = |n: &str| &all.iter().find(|s| s.name == n).expect("scenario").ctx;
    let plain = p.wasm.plan(by_name("mid-week, no settings")).expect("plan");
    let set = p
        .wasm
        .plan(by_name("mid-week, every setting"))
        .expect("plan");
    let nights_only = p.wasm.plan(by_name("nights only")).expect("plan");
    assert_ne!(plain, set);
    assert!(nights_only.is_empty());
    assert!(plain.iter().any(|x| x.key.starts_with("run:2026-W43:")));
    assert!(plain.iter().any(|x| x.key.starts_with("run:2026-W44:")));
    // Warm-up and cool-down travel as plan fields of the proposals.
    assert!(set.iter().all(|x| x
        .plan
        .contains(&Field::new("warmup", FieldValue::Number(15.0)))));
}

/// `ctx` with the `source` of its items cleared.
fn without_sources(ctx: &Context) -> Context {
    let mut ctx = ctx.clone();
    for item in &mut ctx.items {
        item.source = None;
    }
    ctx
}

#[test]
fn running_parity_accepted_runs_are_not_proposed_again() {
    // The `source` of an item is the key of the proposal it was accepted
    // from; the planner leaves such a proposal out. If a conversion dropped
    // `source`, the WASM side would propose them again.
    let Some(p) = pair() else { return };
    let all = scenarios();
    let ctx = &all
        .iter()
        .find(|s| s.name == "mid-week, no settings")
        .expect("scenario")
        .ctx;
    let accepted: Vec<&str> = ctx
        .items
        .iter()
        .filter(|i| i.date >= d("2026-10-19") && i.date <= d("2026-10-25"))
        .filter_map(|i| i.source.as_deref())
        .collect();
    assert_eq!(accepted, ["run:2026-W43:tempo", "run:2026-W43:easy-1"]);

    let wasm = p.wasm.plan(ctx).expect("plan");
    assert_eq!(wasm, p.native.plan(ctx).expect("plan"));
    let keys: Vec<&str> = wasm.iter().map(|x| x.key.as_str()).collect();
    for key in &accepted {
        assert!(!keys.contains(key), "{key} proposed again: {keys:?}");
    }
    assert!(keys.contains(&"run:2026-W43:long"), "{keys:?}");

    // Without the sources the planner answers differently (it no longer
    // knows which of its proposals the runs came from), on both sides.
    let stripped = without_sources(ctx);
    let changed = p.wasm.plan(&stripped).expect("plan");
    assert_eq!(changed, p.native.plan(&stripped).expect("plan"));
    assert_ne!(changed, wasm, "the plan ignores the source of items");
}

#[test]
fn running_parity_occupied_time_is_what_the_planner_avoids() {
    let Some(p) = pair() else { return };
    let all = scenarios();
    let ctx = &all
        .iter()
        .find(|s| s.name == "mid-week, no settings")
        .expect("scenario")
        .ctx;

    // The host timed the items: accepted runs occupy their warm-up and
    // cool-down, events their travel time.
    let longer = |type_id: &str| {
        ctx.items
            .iter()
            .filter(|i| i.type_id == type_id && i.occupied != i.planned)
            .count()
    };
    assert!(longer("running/run") >= 1, "no run with warm-up");
    assert!(longer("core/event") >= 3, "no event with travel time");
    let easy = ctx
        .items
        .iter()
        .find(|i| i.source.as_deref() == Some("run:2026-W43:easy-1"))
        .expect("accepted easy run");
    assert_eq!(
        easy.occupied,
        Span::new(easy.planned.start - 10, easy.planned.end + 5)
    );

    // Only `occupied` changes: from Sunday on the nights fill the whole
    // planning window, so the runs that are proposed for those days move.
    let mut busy = ctx.clone();
    for item in busy
        .items
        .iter_mut()
        .filter(|i| i.type_id == "core-sleep/night" && i.date >= d("2026-10-25"))
    {
        item.occupied = Span::new(6 * 60, 21 * 60);
    }
    assert!(busy
        .items
        .iter()
        .zip(&ctx.items)
        .all(|(a, b)| a.planned == b.planned));
    let (base, changed) = (
        p.wasm.plan(ctx).expect("plan"),
        p.wasm.plan(&busy).expect("plan"),
    );
    assert_ne!(base, changed, "the plan ignores occupied time");
    assert_eq!(changed, p.native.plan(&busy).expect("plan"));
    assert_eq!(base, p.native.plan(ctx).expect("plan"));
}

#[test]
fn running_parity_check_matches_on_host_shaped_windows() {
    let Some(p) = pair() else { return };
    let mut slowest = Slowest::default();
    let mut warnings = 0;
    for s in scenarios() {
        for (window, from, to) in windows(&s.ctx) {
            let what = format!("check / {} / {window}", s.name);
            let ctx = s.check_context(from, to);
            let (wasm, took) = wasm_call(&what, || p.wasm.check(&ctx, None));
            slowest.note(&what, took);
            let native = native_call(&what, p.native.check(&ctx, None));
            same(&what, &wasm, &native);
            warnings += wasm.len();
        }
    }
    assert!(warnings >= 3, "only {warnings} warnings in total");
    slowest.report("check");
}

#[test]
fn running_parity_check_warns_about_jumps_and_consecutive_hard_runs() {
    let Some(p) = pair() else { return };
    let all = scenarios();
    let check = |name: &str| {
        let s = all.iter().find(|s| s.name == name).expect("scenario");
        let week = Week::containing(&s.ctx.today);
        let ctx = s.check_context(week.start(), week.end());
        let wasm = p.wasm.check(&ctx, None).expect("check");
        assert_eq!(wasm, p.native.check(&ctx, None).expect("check"));
        wasm
    };
    let jump = check("weekly jump warning");
    assert!(
        jump.iter().any(|w| w.message.starts_with("Week 2026-W43")),
        "{jump:#?}"
    );
    let hard = check("consecutive hard runs");
    assert!(
        hard.iter()
            .any(|w| w.message.starts_with("Hard runs on consecutive days")),
        "{hard:#?}"
    );
    assert!(check("mid-week, no settings").is_empty());
}

#[test]
fn running_parity_summarize_matches_on_every_context() {
    let Some(p) = pair() else { return };
    let mut slowest = Slowest::default();
    let mut races = 0;
    for s in scenarios() {
        let what = format!("summarize / {}", s.name);
        let (wasm, took) = wasm_call(&what, || {
            p.wasm.summarize(&s.ctx, &View::week_of(s.ctx.today))
        });
        slowest.note(&what, took);
        let native = native_call(
            &what,
            p.native.summarize(&s.ctx, &View::week_of(s.ctx.today)),
        );
        same(&what, &wasm, &native);
        races += wasm.iter().filter(|st| st.label == "Goal race").count();
        assert!(!wasm.is_empty(), "{what}: no stats");
    }
    assert!(races >= 2, "the race countdown was shown {races} times");
    slowest.report("summarize");
}

/// A run item for `timing`, with plan fields for the `running` plugin.
fn prep_item(planned: Span, plan: Vec<Field>, actual: Vec<Field>) -> Item {
    let mut item = Item::new("r", "running/run", "Run", d("2026-10-21"), planned);
    // Occupied and actual differ from planned, so a field mix-up shows.
    item.occupied = Span::new(planned.start - 12, planned.end + 7);
    item.actual = Some(Span::new(planned.start + 2, planned.end + 4));
    item.source = Some("run:2026-W43:easy-1".into());
    item.data = vec![
        PluginData {
            plugin: "running".into(),
            plan,
            actual,
        },
        PluginData {
            plugin: "other".into(),
            plan: vec![
                Field::new("warmup", FieldValue::Number(77.0)),
                Field::new("cooldown", FieldValue::Number(66.0)),
            ],
            actual: vec![],
        },
    ];
    item
}

/// Plan fields for a warm-up and a cool-down, each only if given.
fn prep(warmup: Option<f64>, cooldown: Option<f64>) -> Vec<Field> {
    let mut out = vec![];
    if let Some(w) = warmup {
        out.push(num("warmup", w));
    }
    if let Some(c) = cooldown {
        out.push(num("cooldown", c));
    }
    out
}

/// Items for `timing` with and without warm-up and cool-down and at the edges
/// of the values and of the span window.
fn timing_items() -> Vec<(&'static str, Item)> {
    let run = Span::new(7 * 60, 7 * 60 + 45);
    vec![
        ("both", prep_item(run, prep(Some(10.0), Some(5.0)), vec![])),
        (
            "warm-up only",
            prep_item(run, prep(Some(20.0), None), vec![]),
        ),
        (
            "cool-down only",
            prep_item(run, prep(None, Some(8.0)), vec![]),
        ),
        ("neither", prep_item(run, vec![], vec![])),
        ("zeros", prep_item(run, prep(Some(0.0), Some(0.0)), vec![])),
        (
            "maximum",
            prep_item(run, prep(Some(120.0), Some(120.0)), vec![]),
        ),
        (
            "over the maximum clamps",
            prep_item(run, prep(Some(5000.0), Some(130.0)), vec![]),
        ),
        (
            "negative counts as none",
            prep_item(run, prep(Some(-5.0), Some(-1.0)), vec![]),
        ),
        (
            "fractions round",
            prep_item(run, prep(Some(7.5), Some(2.4)), vec![]),
        ),
        (
            "infinite counts as none",
            prep_item(
                run,
                prep(Some(f64::INFINITY), Some(f64::NEG_INFINITY)),
                vec![],
            ),
        ),
        (
            "wrong kind counts as none",
            prep_item(
                run,
                vec![
                    Field::new("warmup", FieldValue::Text("ten".into())),
                    Field::new("cooldown", FieldValue::Duration(300)),
                ],
                vec![],
            ),
        ),
        (
            "only the actual phase has values",
            prep_item(run, vec![], prep(Some(10.0), Some(5.0))),
        ),
        (
            "plan and actual differ",
            prep_item(
                run,
                prep(Some(10.0), Some(5.0)),
                prep(Some(30.0), Some(30.0)),
            ),
        ),
        (
            "starts at midnight",
            prep_item(Span::new(0, 40), prep(Some(15.0), Some(15.0)), vec![]),
        ),
        (
            "starts near the start of the window",
            prep_item(
                Span::new(diurna_sdk::SPAN_MIN + 10, diurna_sdk::SPAN_MIN + 50),
                prep(Some(30.0), Some(5.0)),
                vec![],
            ),
        ),
        (
            "ends at the end of the window",
            prep_item(
                Span::new(diurna_sdk::SPAN_MAX - 50, diurna_sdk::SPAN_MAX),
                prep(Some(5.0), Some(30.0)),
                vec![],
            ),
        ),
        (
            "late bedtime run past midnight",
            prep_item(Span::new(1500, 1560), prep(Some(10.0), Some(10.0)), vec![]),
        ),
        (
            "empty planned span",
            prep_item(Span::new(600, 600), prep(Some(10.0), Some(10.0)), vec![]),
        ),
        (
            "item without data",
            Item::new("bare", "running/run", "Run", d("2026-10-21"), run),
        ),
    ]
}

#[test]
fn running_parity_timing_matches_for_the_prep_extension() {
    let Some(p) = pair() else { return };
    let mut slowest = Slowest::default();
    let mut attachments = 0;
    for (name, item) in timing_items() {
        let what = format!("timing running/prep / {name}");
        let (wasm, took) = wasm_call(&what, || p.wasm.timing_one("running/prep", &item));
        slowest.note(&what, took);
        let native = native_call(&what, p.native.timing_one("running/prep", &item));
        same(&what, &wasm, &native);
        attachments += wasm.len();
    }
    assert!(attachments >= 12, "only {attachments} attachments");
    // Also the proposals of the planner, as a host would show them.
    for s in scenarios() {
        for proposal in native_call("plan", p.native.plan(&s.ctx)) {
            let mut item = Item::new(
                "proposal",
                &proposal.type_id,
                &proposal.title,
                proposal.date,
                proposal.planned,
            );
            item.data = vec![PluginData {
                plugin: "running".into(),
                plan: proposal.plan.clone(),
                actual: vec![],
            }];
            let what = format!("timing / {} / {}", s.name, proposal.key);
            let (wasm, took) = wasm_call(&what, || p.wasm.timing_one("running/prep", &item));
            slowest.note(&what, took);
            same(
                &what,
                &wasm,
                &native_call(&what, p.native.timing_one("running/prep", &item)),
            );
        }
    }
    // Other extension ids get nothing, on both sides.
    let (_, item) = timing_items().remove(0);
    assert_eq!(
        p.wasm.timing_one("running/other", &item).expect("timing"),
        []
    );
    assert_eq!(
        p.native.timing_one("running/other", &item).expect("timing"),
        []
    );
    slowest.report("timing");
}

#[test]
fn running_parity_timing_attaches_the_expected_spans() {
    // Pins a few answers, so "both sides agree" cannot mean "both are wrong".
    let Some(p) = pair() else { return };
    let items = timing_items();
    let get = |name: &str| &items.iter().find(|(n, _)| *n == name).expect("item").1;
    assert_eq!(
        p.wasm
            .timing_one("running/prep", get("both"))
            .expect("timing"),
        [
            Attachment::new("Warm-up", Span::new(410, 420)),
            Attachment::new("Cool-down", Span::new(465, 470)),
        ]
    );
    assert_eq!(
        p.wasm
            .timing_one("running/prep", get("maximum"))
            .expect("timing"),
        [
            Attachment::new("Warm-up", Span::new(300, 420)),
            Attachment::new("Cool-down", Span::new(465, 585)),
        ]
    );
    assert_eq!(
        p.wasm
            .timing_one("running/prep", get("only the actual phase has values"))
            .expect("timing"),
        []
    );
    assert_eq!(
        p.wasm
            .timing_one("running/prep", get("fractions round"))
            .expect("timing"),
        [
            Attachment::new("Warm-up", Span::new(412, 420)),
            Attachment::new("Cool-down", Span::new(465, 467)),
        ]
    );
}

#[test]
fn running_parity_every_call_stays_within_the_limits_with_room_to_spare() {
    // Fuel is deterministic, so unlike the deadline it makes a stable
    // measure: the heaviest call of this suite must fit in a tenth of the
    // budget, which leaves room for bigger calendars than the fixtures.
    let tenth = CallLimits {
        fuel: FUEL_PER_CALL / 10,
        // Only fuel is under test here; a loaded machine must not trip the
        // deadline.
        deadline: Duration::from_secs(10),
        ..CallLimits::default()
    };
    let Some(p) = pair_with(tenth) else { return };
    for s in scenarios() {
        let what = format!("plan / {}", s.name);
        let (plan, _) = wasm_call(&what, || p.wasm.plan(&s.ctx));
        assert!(plan.len() < 100);
        let what = format!("summarize / {}", s.name);
        wasm_call(&what, || {
            p.wasm.summarize(&s.ctx, &View::week_of(s.ctx.today))
        });
        for (window, from, to) in windows(&s.ctx) {
            let what = format!("check / {} / {window}", s.name);
            let ctx = s.check_context(from, to);
            wasm_call(&what, || p.wasm.check(&ctx, None));
        }
    }
}

/// Times one item through a runtime, with no settings.
trait TimingOne {
    fn timing_one(&self, extension_id: &str, item: &Item) -> Result<Vec<Attachment>, CallError>;
}

impl<T: PluginRuntime + ?Sized> TimingOne for T {
    fn timing_one(&self, extension_id: &str, item: &Item) -> Result<Vec<Attachment>, CallError> {
        let mut batch = self.timing(extension_id, std::slice::from_ref(item), &[])?;
        Ok(batch.pop().unwrap_or_default())
    }
}

/// Runs `plan`, `check`, `summarize` and `timing` of both runtimes over every
/// scenario and compares them. Returns how many proposals the plugin made.
fn answers_alike(p: &component::Pair) -> usize {
    let mut proposals = 0;
    for s in scenarios() {
        let plan = p.wasm.plan(&s.ctx).expect("plan");
        same(
            &format!("{} / plan", s.name),
            &plan,
            &p.native.plan(&s.ctx).expect("plan"),
        );
        proposals += plan.len();
        let view = View::week_of(s.ctx.today);
        same(
            &format!("{} / summarize", s.name),
            &p.wasm.summarize(&s.ctx, &view).expect("summarize"),
            &p.native.summarize(&s.ctx, &view).expect("summarize"),
        );
        let week = Week::containing(&s.ctx.today);
        let check = s.check_context(week.start(), week.end());
        same(
            &format!("{} / check", s.name),
            &p.wasm.check(&check, None).expect("check"),
            &p.native.check(&check, None).expect("check"),
        );
    }
    proposals
}

#[test]
fn running_parity_0_2_build_from_the_tree_matches_native() {
    let Some(p) = pair() else { return };
    assert_eq!(p.wasm.info(), p.native.info());
    assert!(answers_alike(p) > 0, "the scenarios plan something");
}

#[test]
fn running_parity_0_2_choices_settings_and_defaults_match_native() {
    // Contract 0.2 settings (run days as choices, declared defaults merged by
    // the host) reach the guest and the rlib alike.
    let Some(p) = pair() else { return };
    let all = scenarios();
    let base = &all
        .iter()
        .find(|s| s.name == "mid-week, no settings")
        .expect("scenario")
        .ctx;
    let mut chosen = base.clone();
    chosen.settings = vec![
        Field::new(
            "run_days",
            FieldValue::Choices(vec!["mon".into(), "wed".into(), "fri".into()]),
        ),
        Field::new("long_run_day", FieldValue::Choice("fri".into())),
        Field::new("weekly_increase", FieldValue::Number(10.0)),
        Field::new("cutback_every", FieldValue::Number(4.0)),
        Field::new("warmup_minutes", FieldValue::Number(10.0)),
        Field::new("cooldown_minutes", FieldValue::Number(5.0)),
    ];
    let wasm = p.wasm.plan(&chosen).expect("plan");
    assert_eq!(wasm, p.native.plan(&chosen).expect("plan"));
    let weekdays: Vec<_> = wasm
        .iter()
        .filter(|x| x.key.starts_with("run:2026-W43:"))
        .map(|x| x.date.weekday())
        .collect();
    assert!(!weekdays.is_empty());
    assert!(
        weekdays
            .iter()
            .all(|w| matches!(w, Weekday::Mon | Weekday::Wed | Weekday::Fri)),
        "{weekdays:?}"
    );
    let view = View::week_of(chosen.today);
    assert_eq!(
        p.wasm.summarize(&chosen, &view).expect("summarize"),
        p.native.summarize(&chosen, &view).expect("summarize")
    );
}
