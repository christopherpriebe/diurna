//! The plugin's settings: their manifest declarations ([`defs`]) and the typed
//! view of a context's values ([`Settings`]).
//!
//! The declared ranges are repeated in [`Settings::read`], which treats a
//! value outside them (or of the wrong kind) as unset so that it never
//! reaches the rules. The defaults are declared (the host merges them into the
//! context) and also spelled out in the labels.

use diurna_sdk::prelude::*;

use crate::grade::{BoulderScale, RouteScale, Scales};

/// Choice text of the V-scale.
const V_SCALE: &str = "V-scale";
/// Choice text of the Font scale.
const FONT_SCALE: &str = "Font";
/// Choice text of the French scale.
const FRENCH_SCALE: &str = "French";
/// Choice text of the YDS scale.
const YDS_SCALE: &str = "YDS";

/// Default hours between hard sessions.
const DEFAULT_REST_HOURS: i32 = 48;
/// Fewest and most hours accepted; 0 turns the rule off.
const REST_HOURS_RANGE: (f64, f64) = (0.0, 168.0);
/// Default most climbing days in a row.
const DEFAULT_MAX_CONSECUTIVE: u32 = 2;
/// Fewest and most days in a row accepted.
const MAX_CONSECUTIVE_RANGE: (f64, f64) = (1.0, 7.0);

/// The settings as the rules and stats read them, with defaults filled in.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Settings {
    /// The scales grades are shown in.
    pub scales: Scales,
    /// Hours to leave between hard sessions; 0 turns the rule off.
    pub rest_hours: i32,
    /// The most climbing days in a row before a warning.
    pub max_consecutive_days: u32,
}

/// The manifest declarations of the settings.
pub(crate) fn defs() -> Vec<FieldDef> {
    vec![
        FieldDef::setting("boulder_scale", Kind::choice([V_SCALE, FONT_SCALE]))
            .label(format!("Boulder grades shown in (default: {V_SCALE})"))
            .default(FieldValue::Choice(V_SCALE.into())),
        FieldDef::setting("route_scale", Kind::choice([FRENCH_SCALE, YDS_SCALE]))
            .label(format!("Route grades shown in (default: {FRENCH_SCALE})"))
            .default(FieldValue::Choice(FRENCH_SCALE.into())),
        FieldDef::setting(
            "rest_hours",
            Kind::number()
                .unit("h")
                .range(REST_HOURS_RANGE.0, REST_HOURS_RANGE.1)
                .step(1.0),
        )
        .label(format!(
            "Hours between hard sessions (default: {DEFAULT_REST_HOURS}, 0 turns the warning off)"
        ))
        .default(FieldValue::Number(f64::from(DEFAULT_REST_HOURS))),
        FieldDef::setting(
            "max_consecutive_days",
            Kind::number()
                .range(MAX_CONSECUTIVE_RANGE.0, MAX_CONSECUTIVE_RANGE.1)
                .step(1.0),
        )
        .label(format!(
            "Warn after this many climbing days in a row (default: {DEFAULT_MAX_CONSECUTIVE})"
        ))
        .default(FieldValue::Number(f64::from(DEFAULT_MAX_CONSECUTIVE))),
    ]
}

/// A choice setting that is one of the declared options.
fn option<'a>(ctx: &'a Context, key: &str, options: [&str; 2]) -> Option<&'a str> {
    match ctx.setting(key) {
        Some(FieldValue::Choice(c)) if options.contains(&c.as_str()) => Some(c),
        _ => None,
    }
}

impl Settings {
    /// Reads the settings of `ctx`.
    pub(crate) fn read(ctx: &Context) -> Settings {
        let boulder = match option(ctx, "boulder_scale", [V_SCALE, FONT_SCALE]) {
            Some(FONT_SCALE) => BoulderScale::Font,
            _ => BoulderScale::V,
        };
        let route = match option(ctx, "route_scale", [FRENCH_SCALE, YDS_SCALE]) {
            Some(YDS_SCALE) => RouteScale::Yds,
            _ => RouteScale::French,
        };
        Settings {
            scales: Scales { boulder, route },
            rest_hours: ctx
                .setting_whole("rest_hours", REST_HOURS_RANGE.0, REST_HOURS_RANGE.1)
                .unwrap_or(DEFAULT_REST_HOURS),
            max_consecutive_days: ctx
                .setting_whole(
                    "max_consecutive_days",
                    MAX_CONSECUTIVE_RANGE.0,
                    MAX_CONSECUTIVE_RANGE.1,
                )
                .map_or(DEFAULT_MAX_CONSECUTIVE, |n| n as u32),
        }
    }
}
