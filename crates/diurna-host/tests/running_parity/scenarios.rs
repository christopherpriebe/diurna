//! The named calendars the hooks are called on, and the windows `check` is
//! called for.

use diurna_sdk::prelude::*;

use crate::fixtures::{d, flag, nights, num, other, runner_history, spec, surroundings, week};
use crate::host::{context, host_check_context, host_plan_context, World};

/// A named calendar the hooks are called on.
pub struct Scenario {
    pub name: &'static str,
    world: World,
    /// The plan and summarize context the host builds for it.
    pub ctx: Context,
}

impl Scenario {
    /// The check context for the window `from..=to`.
    pub fn check_context(&self, from: Date, to: Date) -> Context {
        host_check_context(&self.world, from, to)
    }
}

/// A [`Scenario`] with the plan context the host builds for `world`.
fn scenario(name: &'static str, world: World) -> Scenario {
    let ctx = host_plan_context(&world);
    Scenario { name, world, ctx }
}

/// Every setting set, of every kind: flags (Mon, Wed, Sat on; the rest off),
/// a choice, numbers, a day.
fn every_setting() -> Vec<Field> {
    let mut s: Vec<Field> = [
        "run_mon", "run_tue", "run_wed", "run_thu", "run_fri", "run_sat",
    ]
    .into_iter()
    .zip([true, false, true, false, false, true])
    .map(|(k, on)| flag(k, on))
    .collect();
    s.push(flag("run_sun", false));
    s.push(Field::new("long_run_day", FieldValue::Choice("sat".into())));
    s.push(num("weekly_increase", 12.5));
    s.push(num("cutback_every", 3.0));
    s.push(Field::new("goal_race", FieldValue::Day(d("2027-04-18"))));
    s.push(num("warmup_minutes", 15.0));
    s.push(num("cooldown_minutes", 0.0));
    s
}

/// The contexts every hook except `timing` is called on.
pub fn scenarios() -> Vec<Scenario> {
    let calendar = || {
        let mut items = runner_history();
        items.extend(surroundings());
        items
    };
    // Mid-week: Wednesday 10:30, default settings (none set).
    let mut out = vec![scenario(
        "mid-week, no settings",
        context("2026-10-21", 630, calendar(), vec![]),
    )];
    // The same with every setting set.
    out.push(scenario(
        "mid-week, every setting",
        context("2026-10-21", 630, calendar(), every_setting()),
    ));
    // Partly set: some flags off, another choice, a race in the near future,
    // a never-cutback runner.
    out.push(scenario(
        "mid-week, some settings, race in 9 days",
        context(
            "2026-10-21",
            630,
            calendar(),
            vec![
                flag("run_tue", true),
                flag("run_thu", true),
                Field::new("long_run_day", FieldValue::Choice("thu".into())),
                num("cutback_every", 0.0),
                Field::new("goal_race", FieldValue::Day(d("2026-10-30"))),
                num("cooldown_minutes", 12.0),
            ],
        ),
    ));
    // Settings that count as unset: out of range, wrong kind, all flags off.
    out.push(scenario(
        "invalid settings count as unset",
        context(
            "2026-10-21",
            630,
            calendar(),
            vec![
                flag("run_mon", false),
                flag("run_tue", false),
                num("weekly_increase", 80.0),
                num("cutback_every", -1.0),
                num("warmup_minutes", 500.0),
                Field::new("cooldown_minutes", FieldValue::Text("lots".into())),
                Field::new("long_run_day", FieldValue::Choice("someday".into())),
                Field::new("goal_race", FieldValue::Number(3.0)),
            ],
        ),
    ));
    // Late in the evening: today has no free slots left.
    out.push(scenario(
        "today late in the evening",
        context("2026-10-21", 22 * 60 + 40, calendar(), vec![]),
    ));
    // Monday morning at 00:00, the first day of a new week, W43 not started.
    let mut monday = runner_history();
    monday.retain(|i| i.date < d("2026-10-19"));
    monday.extend(surroundings());
    out.push(scenario(
        "Monday midnight, nothing of the week yet",
        context("2026-10-19", 0, monday, vec![]),
    ));
    // The week after a cutback: today is Wednesday 2026-10-07, W40 was the
    // cutback.
    let mut after_cutback: Vec<Item> = runner_history()
        .into_iter()
        .filter(|i| i.date <= d("2026-10-11"))
        .collect();
    after_cutback.extend(week(
        "2026-09-21",
        vec![
            spec(1, "easy", 10.0, Some((10.0, 5.0, 360))),
            spec(3, "tempo", 10.0, Some((10.0, 7.0, 330))),
            spec(5, "long", 12.0, Some((12.0, 6.0, 380))).at(8 * 60),
        ],
    ));
    after_cutback.extend(surroundings());
    out.push(scenario(
        "week after a cutback",
        context("2026-10-07", 12 * 60, after_cutback.clone(), vec![]),
    ));
    out.push(scenario(
        "week after a cutback, every setting",
        context("2026-10-07", 12 * 60, after_cutback, every_setting()),
    ));
    // A cutback week ahead: the plan for W44 (44 % 4 == 0) is in `plan`
    // above; this is the same runner on Sunday evening.
    out.push(scenario(
        "Sunday evening before the cutback",
        context("2026-10-25", 20 * 60, calendar(), vec![]),
    ));
    // The jump rule: W43 plans 14 + 8 + 15 = 37 km after 31.5 logged.
    let mut jump = runner_history();
    jump.retain(|i| i.date < d("2026-10-22"));
    jump.extend(week(
        "2026-10-19",
        vec![
            spec(3, "easy", 14.0, None).at(18 * 60),
            spec(6, "long", 15.0, None).at(9 * 60),
        ],
    ));
    jump.extend(surroundings());
    out.push(scenario(
        "weekly jump warning",
        context("2026-10-21", 630, jump, vec![]),
    ));
    // The consecutive-hard-runs rule: tempo Tue, long Wed, intervals Thu.
    let mut hard = runner_history();
    hard.retain(|i| i.date < d("2026-10-19"));
    hard.extend(week(
        "2026-10-19",
        vec![
            spec(1, "tempo", 8.0, None).at(7 * 60),
            spec(2, "long", 10.0, None).at(7 * 60),
            spec(3, "intervals", 8.0, None).at(7 * 60 + 15),
            spec(5, "easy", 6.0, None).at(10 * 60),
        ],
    ));
    hard.extend(surroundings());
    out.push(scenario(
        "consecutive hard runs",
        context("2026-10-19", 480, hard, vec![]),
    ));
    // Odd data: a run without data, an unknown type, a log without distance,
    // a zero-km log, a run logged without a span.
    let mut odd = runner_history();
    odd.push(other("bare", "running/run", "2026-10-20", 960, 1000));
    let mut unknown = week(
        "2026-10-19",
        vec![
            spec(4, "hill-repeats", 7.0, None),
            spec(5, "easy", 0.0, Some((0.0, 1.0, 300))),
        ],
    );
    unknown[0].data[1]
        .actual
        .push(Field::new("effort", FieldValue::Number(9.0)));
    odd.extend(unknown);
    odd.extend(surroundings());
    out.push(scenario(
        "odd run data",
        context("2026-10-21", 630, odd, vec![num("weekly_increase", 15.0)]),
    ));
    // Nothing at all, and nights only.
    out.push(scenario(
        "empty calendar",
        context("2026-10-21", 630, vec![], vec![]),
    ));
    out.push(scenario(
        "nights only",
        context(
            "2026-10-21",
            630,
            nights("2026-09-26", "2026-10-30"),
            vec![],
        ),
    ));
    out
}

/// The windows `check` is called for on `ctx`: the Week view of today, the Day
/// view of today, the next Week view, and a month-wide window.
pub fn windows(ctx: &Context) -> Vec<(String, Date, Date)> {
    let week = Week::containing(&ctx.today);
    let next = Week::containing(&week.end().add_days(1).expect("date"));
    vec![
        ("this week".into(), week.start(), week.end()),
        ("today".into(), ctx.today, ctx.today),
        ("next week".into(), next.start(), next.end()),
        (
            "month".into(),
            ctx.today.add_days(-14).expect("date"),
            ctx.today.add_days(14).expect("date"),
        ),
    ]
}
