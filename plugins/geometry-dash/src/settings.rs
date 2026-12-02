//! The plugin's settings: their manifest declarations ([`defs`]) and the typed
//! view of a context's values ([`Settings`]).
//!
//! The declared ranges are repeated in [`Settings::read`], which treats a
//! value outside them as unset so that it never reaches the planner.
//!
//! The practice days (`practice_days`, choices) and the practice window
//! (`window_start`, `window_end`, times) declare no default (D70): the plugin
//! uses its own when they are unset (Tue, Thu, Sat; 16:00 to 22:00), and
//! choosing no day counts as unset. The others declare theirs.

use diurna_sdk::prelude::*;

use crate::collection::LEVELS_ID;

/// Setting key of the practice days, a choices setting.
const DAYS_KEY: &str = "practice_days";
/// The options of [`DAYS_KEY`], Monday first.
const DAY_OPTIONS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
/// Short day names for labels and reasons, Monday first.
pub(crate) const DAY_LABELS: [&str; 7] = DAY_OPTIONS;

/// Practice days when the user has set none: Tuesday, Thursday and Saturday.
const DEFAULT_DAYS: [bool; 7] = [false, true, false, true, false, true, false];
/// Setting key of the sessions per week.
const SESSIONS_KEY: &str = "sessions_per_week";
/// Setting key of the session length.
const MINUTES_KEY: &str = "session_minutes";
/// Setting key of the level being practiced.
pub(crate) const LEVEL_KEY: &str = "current_level";
/// Setting key of the quiet time before bedtime.
const WIND_DOWN_KEY: &str = "wind_down_minutes";
/// Setting key of the limit of practice days in a row.
const IN_A_ROW_KEY: &str = "max_in_a_row";
/// Default sessions per week.
const DEFAULT_SESSIONS: u32 = 3;
/// Fewest and most sessions per week accepted.
const SESSIONS_RANGE: (f64, f64) = (1.0, 7.0);
/// Default session length, in minutes.
pub(crate) const DEFAULT_MINUTES: i32 = 45;
/// Shortest and longest session length accepted, in minutes.
const MINUTES_RANGE: (f64, f64) = (15.0, 180.0);
/// Default start of the practice window: 16:00.
const DEFAULT_START: Minutes = 16 * 60;
/// Default end of the practice window: 22:00.
const DEFAULT_END: Minutes = 22 * 60;
/// Setting key of the start of the practice window, a time.
const START_KEY: &str = "window_start";
/// Setting key of the end of the practice window, a time.
const END_KEY: &str = "window_end";
/// Default quiet time before bedtime, in minutes.
const DEFAULT_WIND_DOWN: i32 = 60;
/// Longest wind-down accepted, in minutes.
const MAX_WIND_DOWN: f64 = 240.0;
/// Default longest run of practice days in a row before the rule warns.
const DEFAULT_MAX_IN_A_ROW: u32 = 3;
/// Shortest and longest limit accepted for practice days in a row.
const MAX_IN_A_ROW_RANGE: (f64, f64) = (1.0, 7.0);

/// The settings as the planner and the rules read them, with defaults filled
/// in. A value that is missing, of the wrong kind or outside the declared
/// range counts as unset, so a bad write never breaks planning.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Settings {
    /// Whether to practice on each weekday, Monday first. Always has a day
    /// set.
    pub practice_days: [bool; 7],
    /// Target sessions per week.
    pub sessions: u32,
    /// Usual session length, in minutes.
    pub minutes: i32,
    /// The key of the level list entry being practiced, if named.
    pub level: Option<String>,
    /// Where sessions may start, in minutes from midnight.
    pub window_start: Minutes,
    /// Where sessions must have ended, in minutes from midnight.
    pub window_end: Minutes,
    /// Minutes between the end of a session and bedtime.
    pub wind_down: Minutes,
    /// The most practice days in a row before a warning.
    pub max_in_a_row: u32,
}

/// The manifest declarations of the settings.
pub(crate) fn defs() -> Vec<FieldDef> {
    vec![
        FieldDef::setting(DAYS_KEY, Kind::choices(DAY_OPTIONS))
            .label("Practice days")
            .help("When unset the plugin practices on Tue, Thu, Sat. Choosing no day counts as unset."),
        FieldDef::setting(
            SESSIONS_KEY,
            Kind::number()
                .range(SESSIONS_RANGE.0, SESSIONS_RANGE.1)
                .step(1.0),
        )
        .label("Sessions per week")
        .default(FieldValue::Number(f64::from(DEFAULT_SESSIONS))),
        FieldDef::setting(
            MINUTES_KEY,
            Kind::number()
                .unit("min")
                .range(MINUTES_RANGE.0, MINUTES_RANGE.1)
                .step(1.0),
        )
        .label("Session length")
        .default(FieldValue::Number(f64::from(DEFAULT_MINUTES))),
        FieldDef::setting(LEVEL_KEY, Kind::reference(LEVELS_ID))
            .label("Current level")
            .help("The level you are practicing. Default: the level of your latest session."),
        FieldDef::setting(START_KEY, Kind::time())
            .label("Practice from")
            .help("Sessions are placed from this time. When unset: 16:00."),
        FieldDef::setting(END_KEY, Kind::time())
            .label("Practice until")
            .help("Sessions end by this time. When unset: 22:00."),
        FieldDef::setting(
            WIND_DOWN_KEY,
            Kind::number()
                .unit("min")
                .range(0.0, MAX_WIND_DOWN)
                .step(1.0),
        )
        .label("Quiet time before bedtime")
        .default(FieldValue::Number(f64::from(DEFAULT_WIND_DOWN))),
        FieldDef::setting(
            IN_A_ROW_KEY,
            Kind::number()
                .range(MAX_IN_A_ROW_RANGE.0, MAX_IN_A_ROW_RANGE.1)
                .step(1.0),
        )
        .label("Warn after this many practice days in a row")
        .default(FieldValue::Number(f64::from(DEFAULT_MAX_IN_A_ROW))),
    ]
}

/// A time-of-day setting within a day, in minutes from midnight.
fn time(ctx: &Context, key: &str) -> Option<Minutes> {
    match ctx.setting(key) {
        Some(FieldValue::Time(t)) if (0..=MINUTES_PER_DAY).contains(t) => Some(*t),
        _ => None,
    }
}

impl Settings {
    /// Reads the settings of `ctx`.
    pub(crate) fn read(ctx: &Context) -> Settings {
        let practice_days = ctx
            .weekdays_setting(DAYS_KEY, &DAY_OPTIONS)
            .unwrap_or(DEFAULT_DAYS);
        let start = time(ctx, START_KEY).unwrap_or(DEFAULT_START);
        let end = time(ctx, END_KEY).unwrap_or(DEFAULT_END);
        let (start, end) = if start < end {
            (start, end)
        } else {
            (DEFAULT_START, DEFAULT_END)
        };
        let level = match ctx.setting(LEVEL_KEY) {
            Some(FieldValue::Ref(key)) if !key.is_empty() => Some(key.clone()),
            _ => None,
        };
        let whole = |key, (min, max): (f64, f64)| ctx.setting_whole(key, min, max);
        Settings {
            practice_days,
            sessions: whole(SESSIONS_KEY, SESSIONS_RANGE).map_or(DEFAULT_SESSIONS, |n| n as u32),
            minutes: whole(MINUTES_KEY, MINUTES_RANGE).unwrap_or(DEFAULT_MINUTES),
            level,
            window_start: start,
            window_end: end,
            wind_down: whole(WIND_DOWN_KEY, (0.0, MAX_WIND_DOWN)).unwrap_or(DEFAULT_WIND_DOWN),
            max_in_a_row: whole(IN_A_ROW_KEY, MAX_IN_A_ROW_RANGE)
                .map_or(DEFAULT_MAX_IN_A_ROW, |n| n as u32),
        }
    }

    /// The practice days as indices (Monday = 0), in order.
    pub(crate) fn practice_day_indices(&self) -> Vec<usize> {
        (0..7).filter(|i| self.practice_days[*i]).collect()
    }
}
