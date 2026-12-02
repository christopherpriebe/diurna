//! Native unit tests of the running plugin, written against the `Plugin`
//! trait only (the same surface the host calls), one file per topic.
//!
//! This module holds the fixtures they share: item and context builders, the
//! host's check context (D41), and helpers that accept proposals.

use diurna_sdk::prelude::*;

use crate::Running;

mod jump_agreement;
mod manifest;
mod placement;
mod prep;
mod proposals;
mod rules;
mod sizing;
mod split;
mod stats;

/// The date written `YYYY-MM-DD`.
fn d(s: &str) -> Date {
    Date::parse(s).expect("valid date")
}

/// A run item for the tests: the plan and, if `actual` is given, the logged
/// `(km, effort, minutes)`. Spans start at 07:00.
fn run(id: &str, date: &str, kind: &str, plan_km: f64, actual: Option<(f64, f64, i32)>) -> Item {
    let mut item = Item::new(id, "running/run", "Run", d(date), Span::new(420, 480));
    let mut data = PluginData {
        plugin: "running".into(),
        plan: vec![
            Field::new("type", FieldValue::Choice(kind.into())),
            Field::new("distance", FieldValue::Number(plan_km)),
        ],
        actual: vec![],
    };
    if let Some((km, effort, minutes)) = actual {
        data.actual = vec![
            Field::new("distance", FieldValue::Number(km)),
            Field::new("effort", FieldValue::Number(effort)),
        ];
        item.actual = Some(Span::new(420, 420 + minutes));
    }
    item.data.push(data);
    item
}

/// Last week (2026-W42, Mon 12th to Sun 18th): 32 km planned over three
/// runs, 31 km run at 6:00 per km, effort 6.
fn last_week() -> Vec<Item> {
    vec![
        run("a", "2026-10-13", "tempo", 11.0, Some((10.0, 6.0, 60))),
        run("b", "2026-10-15", "easy", 11.0, Some((11.0, 5.0, 66))),
        run("c", "2026-10-18", "long", 10.0, Some((10.0, 7.0, 60))),
    ]
}

/// A context for `today` at `now` minutes from midnight, with a horizon of
/// two weeks. The week of Monday 2026-10-19 is 2026-W43.
fn ctx_on(today: &str, now: i32, items: Vec<Item>, settings: Vec<Field>) -> Context {
    let today = d(today);
    Context::new(
        today,
        now,
        today.add_days(13).expect("date"),
        items,
        settings,
    )
}

/// A context on Monday 2026-10-19, 08:00, with default settings.
fn ctx(items: Vec<Item>) -> Context {
    ctx_on("2026-10-19", 480, items, vec![])
}

/// A number setting.
fn num(key: &str, n: f64) -> Field {
    Field::new(key, FieldValue::Number(n))
}

/// A choices setting.
fn choices(key: &str, options: &[&str]) -> Field {
    Field::new(
        key,
        FieldValue::Choices(options.iter().map(|o| (*o).to_owned()).collect()),
    )
}

/// What the plugin summarises for `ctx`, over the week of its `today` (the
/// view the plugin used before the host passed one).
fn summarize(ctx: &Context) -> Vec<Stat> {
    Running::summarize(ctx, &View::week_of(ctx.today))
}

/// What the plugin proposes for `ctx`.
fn plan(ctx: &Context) -> Vec<Proposal> {
    Running::plan(ctx).expect("plan")
}

/// The check context the host builds for the visible window `from..=to`
/// (D41) out of a whole `calendar`: the window's items (and yesterday's, if
/// they run past midnight into it) plus the plugin's own history request,
/// 28 days back and 14 ahead. Tests build their contexts through this, so a
/// rule cannot pass on a context the host never sends.
fn check_context(calendar: &Context, from: Date, to: Date) -> Context {
    let info = Running::manifest();
    let day_before = from.add_days(-1).expect("date");
    let back = calendar
        .today
        .add_days(-i64::from(info.history.ranges[0].days_back))
        .expect("date");
    let ahead = calendar
        .today
        .add_days(i64::from(info.history.ranges[0].days_ahead))
        .expect("date");
    let in_window = |i: &Item| {
        (i.date >= from && i.date <= to) || (i.date == day_before && i.occupied.end > 1440)
    };
    let in_history = |i: &Item| {
        info.history.ranges[0].type_ids.contains(&i.type_id)
            && ((i.date >= back && i.date <= ahead)
                || (i.date == back.add_days(-1).expect("date") && i.occupied.end > 1440))
    };
    let mut ctx = calendar.clone();
    ctx.horizon_end = to;
    ctx.items.retain(|i| in_window(i) || in_history(i));
    ctx
}

/// What `check` says for the Week view (Monday to Sunday) of today's week.
fn host_check(calendar: &Context) -> Vec<Warning> {
    let week = Week::containing(&calendar.today);
    host_check_window(calendar, week.start(), week.end())
}

/// What `check` says for the visible window `from..=to`.
fn host_check_window(calendar: &Context, from: Date, to: Date) -> Vec<Warning> {
    Running::check(&check_context(calendar, from, to))
}

/// The proposals whose key belongs to the ISO `week` (`2026-W43`).
fn in_week<'a>(proposals: &'a [Proposal], week: &str) -> Vec<&'a Proposal> {
    let prefix = format!("run:{week}:");
    proposals
        .iter()
        .filter(|p| p.key.starts_with(&prefix))
        .collect()
}

/// The planned km of a proposal; panics without one.
fn distance(p: &Proposal) -> f64 {
    match p
        .plan
        .iter()
        .find(|f| f.key == "distance")
        .map(|f| &f.value)
    {
        Some(FieldValue::Number(n)) => *n,
        other => panic!("no distance: {other:?}"),
    }
}

/// The plan-phase field `key` of a proposal.
fn plan_text<'a>(p: &'a Proposal, key: &str) -> Option<&'a FieldValue> {
    p.plan.iter().find(|f| f.key == key).map(|f| &f.value)
}

/// A planned night of sleep.
fn night(date: &str, start: i32, end: i32) -> Item {
    Item::new(
        "n",
        "core-sleep/night",
        "Sleep",
        d(date),
        Span::new(start, end),
    )
}

/// An event the runs must avoid.
fn event(id: &str, date: &str, start: i32, end: i32) -> Item {
    Item::new(id, "core/event", "Busy", d(date), Span::new(start, end))
}

/// The item a user gets by accepting `p`.
fn accepted(p: &Proposal) -> Item {
    let mut item = Item::new(
        format!("accepted-{}", p.key),
        &p.type_id,
        &p.title,
        p.date,
        p.planned,
    );
    item.source = Some(p.key.clone());
    item.data.push(PluginData {
        plugin: "running".into(),
        plan: p.plan.clone(),
        actual: vec![],
    });
    item
}

/// `item` as accepted from the proposal with `key`.
fn from_key(mut item: Item, key: &str) -> Item {
    item.source = Some(key.to_owned());
    item
}

/// Accepts every proposal of the planner on `c` except those whose key is in
/// `dismissed`, and returns the context with the accepted items added.
fn accept_all(c: &Context, dismissed: &[&str]) -> Context {
    let mut after = c.clone();
    after.items.extend(
        plan(c)
            .iter()
            .filter(|p| !dismissed.contains(&p.key.as_str()))
            .map(accepted),
    );
    after
}
