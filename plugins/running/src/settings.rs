//! The plugin's settings and their defaults: their manifest declarations
//! ([`defs`]) and the typed view of a context's values ([`Settings`]).
//!
//! The run days declare no default: nothing chosen counts as unset, and the
//! plugin runs on its own days then.

use diurna_sdk::prelude::*;

/// Setting key of the run days, a choices setting.
const RUN_DAYS_KEY: &str = "run_days";
/// The options of the `long_run_day` and `run_days` settings, Monday first.
const DAY_NAMES: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
/// Short day names for reasons, Monday first.
pub(crate) const DAY_LABELS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// Run days when the user has not set any: Tuesday, Thursday and Sunday.
const DEFAULT_RUN_DAYS: [bool; 7] = [false, true, false, true, false, false, true];
/// Index of the default long-run day: Sunday.
const DEFAULT_LONG_DAY: usize = 6;
/// Default weekly increase, in percent.
const DEFAULT_INCREASE: f64 = 10.0;
/// Largest weekly increase accepted, in percent.
const MAX_INCREASE: f64 = 50.0;
/// Default for a cutback every N weeks.
const DEFAULT_CUTBACK_EVERY: u32 = 4;
/// Largest N accepted for the cutback.
const MAX_CUTBACK_EVERY: f64 = 52.0;
/// Default warm-up, in minutes.
const DEFAULT_WARMUP: i32 = 10;
/// Default cool-down, in minutes.
const DEFAULT_COOLDOWN: i32 = 5;
/// Longest warm-up or cool-down accepted, in minutes.
pub(crate) const MAX_PREP_MINUTES: f64 = 120.0;

/// The settings as the planner reads them, with defaults filled in. A value
/// that is missing, of the wrong kind or outside the declared range counts as
/// unset, so a bad write never breaks planning.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Settings {
    /// Whether to run on each weekday, Monday first. Always has a day set.
    pub run_days: [bool; 7],
    /// Index (Monday = 0) of the long-run day; always a run day.
    pub long_day: usize,
    /// Weekly increase in percent.
    pub increase: f64,
    /// Every Nth week is a cutback; 0 turns cutbacks off.
    pub cutback_every: u32,
    /// The goal race, if set.
    pub goal_race: Option<Date>,
    /// Warm-up before each proposed run, in minutes.
    pub warmup: i32,
    /// Cool-down after each proposed run, in minutes.
    pub cooldown: i32,
}

/// The manifest declarations of the settings.
pub(crate) fn defs() -> Vec<FieldDef> {
    vec![
        FieldDef::setting(RUN_DAYS_KEY, Kind::choices(DAY_NAMES))
            .label("Run days")
            .help("When unset the plugin runs on tue, thu, sun. The long-run day is always a run day."),
        FieldDef::setting("long_run_day", Kind::choice(DAY_NAMES))
            .label("Long-run day")
            .default(FieldValue::Choice(DAY_NAMES[DEFAULT_LONG_DAY].into())),
        FieldDef::setting(
            "weekly_increase",
            Kind::number().unit("%").range(0.0, MAX_INCREASE),
        )
        .label("Weekly increase")
        .default(FieldValue::Number(DEFAULT_INCREASE)),
        FieldDef::setting(
            "cutback_every",
            Kind::number().range(0.0, MAX_CUTBACK_EVERY).step(1.0),
        )
        .label("Cutback every N weeks")
        .help("0 for never.")
        .default(FieldValue::Number(f64::from(DEFAULT_CUTBACK_EVERY))),
        FieldDef::setting("goal_race", Kind::day()).label("Goal race date"),
        FieldDef::setting(
            "warmup_minutes",
            Kind::number()
                .unit("min")
                .range(0.0, MAX_PREP_MINUTES)
                .step(1.0),
        )
        .label("Warm-up on proposed runs")
        .default(FieldValue::Number(f64::from(DEFAULT_WARMUP))),
        FieldDef::setting(
            "cooldown_minutes",
            Kind::number()
                .unit("min")
                .range(0.0, MAX_PREP_MINUTES)
                .step(1.0),
        )
        .label("Cool-down on proposed runs")
        .default(FieldValue::Number(f64::from(DEFAULT_COOLDOWN))),
    ]
}

impl Settings {
    /// Reads the settings of `ctx`.
    pub(crate) fn read(ctx: &Context) -> Settings {
        let mut run_days = ctx
            .weekdays_setting(RUN_DAYS_KEY, &DAY_NAMES)
            .unwrap_or(DEFAULT_RUN_DAYS);
        let long_day = match ctx.setting("long_run_day") {
            Some(FieldValue::Choice(name)) => DAY_NAMES.iter().position(|d| d == name),
            _ => None,
        }
        .unwrap_or(DEFAULT_LONG_DAY);
        // The long run is a run, whatever the flags say.
        run_days[long_day] = true;
        Settings {
            run_days,
            long_day,
            increase: ctx
                .setting_number("weekly_increase", 0.0, MAX_INCREASE)
                .unwrap_or(DEFAULT_INCREASE),
            cutback_every: ctx
                .setting_number("cutback_every", 0.0, MAX_CUTBACK_EVERY)
                .map_or(DEFAULT_CUTBACK_EVERY, |n| n.round() as u32),
            goal_race: match ctx.setting("goal_race") {
                Some(FieldValue::Day(day)) => Some(*day),
                _ => None,
            },
            warmup: ctx
                .setting_number("warmup_minutes", 0.0, MAX_PREP_MINUTES)
                .map_or(DEFAULT_WARMUP, |n| n.round() as i32),
            cooldown: ctx
                .setting_number("cooldown_minutes", 0.0, MAX_PREP_MINUTES)
                .map_or(DEFAULT_COOLDOWN, |n| n.round() as i32),
        }
    }

    /// The run days as indices (Monday = 0), in order.
    pub(crate) fn run_day_indices(&self) -> Vec<usize> {
        (0..7).filter(|i| self.run_days[*i]).collect()
    }
}
