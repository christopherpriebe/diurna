//! How a week's km divide into runs: one long run, at most one quality
//! session and easy runs for the rest.

use diurna_sdk::prelude::*;

use crate::model::{round1, RunType};
use crate::settings::Settings;

/// Share of the week's km in the long run.
const LONG_SHARE: f64 = 0.30;

/// One run of the week: its type, km and the weekday index (Monday = 0) it
/// is meant for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PlannedRun {
    /// Run type.
    pub kind: RunType,
    /// Distance in km, to a tenth.
    pub km: f64,
    /// Preferred weekday, Monday = 0.
    pub day: usize,
}

/// Whether weekdays `a` and `b` follow each other, treating Sunday and Monday
/// as neighbours (consecutive weeks).
fn adjacent(a: usize, b: usize) -> bool {
    (a + 1) % 7 == b || (b + 1) % 7 == a
}

/// Splits `km` over the run days: the long run (about 30%) on the long-run
/// day, one tempo or intervals session on the first other run day that is not
/// next to the long run (tempo in odd weeks, intervals in even), and the rest
/// easy. A week with one run day is one long run. The last run takes the
/// rounding remainder so the distances add up to `km`. Returned long run
/// first, then the quality session, then the easy runs in day order.
pub(crate) fn split_week(week: Week, km: f64, settings: &Settings) -> Vec<PlannedRun> {
    let others: Vec<usize> = settings
        .run_day_indices()
        .into_iter()
        .filter(|d| *d != settings.long_day)
        .collect();
    if others.is_empty() {
        return vec![PlannedRun {
            kind: RunType::Long,
            km,
            day: settings.long_day,
        }];
    }
    // A quality session needs a day that is not next to the long run; with
    // none, the whole week besides the long run is easy.
    let quality_day = others
        .iter()
        .copied()
        .find(|d| !adjacent(*d, settings.long_day));
    let quality = if week.number().is_multiple_of(2) {
        RunType::Intervals
    } else {
        RunType::Tempo
    };
    let long_km = round1(km * LONG_SHARE);
    let share = (km - long_km) / others.len() as f64;

    let mut planned = vec![PlannedRun {
        kind: RunType::Long,
        km: long_km,
        day: settings.long_day,
    }];
    if let Some(day) = quality_day {
        planned.push(PlannedRun {
            kind: quality,
            km: round1(share),
            day,
        });
    }
    planned.extend(
        others
            .iter()
            .filter(|d| Some(**d) != quality_day)
            .map(|d| PlannedRun {
                kind: RunType::Easy,
                km: round1(share),
                day: *d,
            }),
    );
    let before_last: f64 = planned[..planned.len() - 1].iter().map(|r| r.km).sum();
    if let Some(last) = planned.last_mut() {
        last.km = round1((km - before_last).max(0.0));
    }
    planned
}
