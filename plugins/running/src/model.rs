//! Run types, reading run items (distances, the average pace) and number
//! formatting.

use diurna_sdk::prelude::*;

/// Full id of the run item type.
pub(crate) const RUN_TYPE_ID: &str = "running/run";
/// Id of the plugin, the namespace its field values are stored under.
pub(crate) const PLUGIN_ID: &str = "running";

/// The `type` choice of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RunType {
    /// Conversational pace.
    Easy,
    /// Sustained hard effort.
    Tempo,
    /// Repeats of fast running.
    Intervals,
    /// The week's longest run.
    Long,
}

impl RunType {
    /// The options of the `type` field, in manifest order.
    pub(crate) const OPTIONS: [&'static str; 4] = ["easy", "tempo", "intervals", "long"];

    /// The stored choice value, which is also the key suffix.
    pub(crate) fn name(self) -> &'static str {
        match self {
            RunType::Easy => "easy",
            RunType::Tempo => "tempo",
            RunType::Intervals => "intervals",
            RunType::Long => "long",
        }
    }

    /// The type stored as `name`, if it is one.
    pub(crate) fn parse(name: &str) -> Option<RunType> {
        [
            RunType::Easy,
            RunType::Tempo,
            RunType::Intervals,
            RunType::Long,
        ]
        .into_iter()
        .find(|t| t.name() == name)
    }

    /// The title of a proposal of this type.
    pub(crate) fn title(self) -> &'static str {
        match self {
            RunType::Easy => "Easy run",
            RunType::Tempo => "Tempo run",
            RunType::Intervals => "Intervals",
            RunType::Long => "Long run",
        }
    }

    /// Tempo, intervals and long runs count as hard.
    pub(crate) fn is_hard(self) -> bool {
        !matches!(self, RunType::Easy)
    }

    /// How this type's pace relates to the runner's average logged pace.
    pub(crate) fn pace_factor(self) -> f64 {
        match self {
            RunType::Easy => 1.0,
            RunType::Long => 1.05,
            RunType::Tempo => 0.9,
            RunType::Intervals => 0.88,
        }
    }
}

/// The run items of the context, in the order given.
pub(crate) fn runs(ctx: &Context) -> impl Iterator<Item = &Item> {
    ctx.items.iter().filter(|i| i.type_id == RUN_TYPE_ID)
}

/// The planned run type of `item`, if it has one.
pub(crate) fn run_type(item: &Item) -> Option<RunType> {
    match item.field(PLUGIN_ID, "type", Phase::Plan) {
        Some(FieldValue::Choice(name)) => RunType::parse(name),
        _ => None,
    }
}

/// A number with at most one decimal and no trailing `.0`: `31`, `35.2`.
pub(crate) fn fmt_num(n: f64) -> String {
    let text = format!("{n:.1}");
    text.strip_suffix(".0").map_or(text.clone(), str::to_owned)
}

/// `n` rounded to one decimal.
pub(crate) fn round1(n: f64) -> f64 {
    (n * 10.0).round() / 10.0
}

/// The distance stored on `run` in `phase`, 0 if absent.
pub(crate) fn distance(run: &Item, phase: Phase) -> f64 {
    match run.field(PLUGIN_ID, "distance", phase) {
        Some(FieldValue::Number(n)) if n.is_finite() => *n,
        _ => 0.0,
    }
}

/// Whether `run` has logged km.
pub(crate) fn is_logged(run: &Item) -> bool {
    run.field(PLUGIN_ID, "distance", Phase::Actual).is_some()
}

/// `n` rounded down to a tenth (a small epsilon keeps 34.1 from becoming
/// 34.0 through float noise).
pub(crate) fn floor1(n: f64) -> f64 {
    (n * 10.0 + 1e-6).floor() / 10.0
}

/// Pace assumed without any logged run: 6:00 per km.
const DEFAULT_PACE: u32 = 360;
/// Fastest average pace trusted, in seconds per km.
const MIN_PACE: f64 = 180.0;
/// Slowest average pace trusted, in seconds per km.
const MAX_PACE: f64 = 900.0;

/// The pace, in seconds per km, of the logged runs in the context: total
/// logged minutes over total logged km, clamped to a plausible range, or
/// [`DEFAULT_PACE`] without any.
pub(crate) fn average_pace(ctx: &Context) -> u32 {
    let (secs, km) = runs(ctx)
        .filter_map(|r| {
            let span = r.actual?;
            match r.field(PLUGIN_ID, "distance", Phase::Actual) {
                Some(FieldValue::Number(km)) if *km > 0.0 && km.is_finite() => {
                    Some((f64::from(span.duration()) * 60.0, *km))
                }
                _ => None,
            }
        })
        .fold((0.0, 0.0), |(s, k), (ds, dk)| (s + ds, k + dk));
    if km > 0.0 {
        (secs / km).round().clamp(MIN_PACE, MAX_PACE) as u32
    } else {
        DEFAULT_PACE
    }
}
