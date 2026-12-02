//! Plugin parsers in quick-add (D55).
//!
//! The core parses dates, times, lengths, repeats and presets itself
//! ([`diurna_core::quick`]). A plugin with the `parse` hook is asked as well,
//! but only when the line starts with a slash name of the plugin: one of its
//! parse keywords or the name of one of its item types (D65, see
//! [`slash`](super::slash)). It gets the core's first reading
//! ([`CoreReading`]: the date, the planned span if a time was typed, the
//! title words without the command), the line as typed, the selected date,
//! the time and its own settings, and answers with [`Reading`]s of its item
//! types.
//!
//! # Merging by score
//!
//! Every reading the core made has the score [`CORE_SCORE`] (0.5). The core's
//! readings and the plugins' are put in one list, best score first. Ties keep
//! their order: the core's readings before a plugin's, a plugin's readings in
//! the order it gave them, plugins in registration order. So a plugin reading
//! scoring above 0.5 is offered before the core's reading (and so is what
//! Enter adds), one at exactly 0.5 comes after the core's readings, and one
//! below 0.5 after all of them. The score does not cross the IPC boundary; the
//! order of the list is the ranking.
//!
//! A plugin reading becomes a [`QuickReadingDto`] with its `plugin`, `plan`
//! and `summary`. A reading with no planned span takes the core's time and
//! length, and every reading takes the core's repeat rule, its `+preset` and
//! its warnings. A plugin reading is never open for todos: if the line has
//! `+todos`, the core's "ignored" warning is among those it carries.

use diurna_core::quick::QuickParse;
use diurna_core::Span;
use diurna_host::{effective_settings, Moment, Reply};
use diurna_sdk::{CoreReading, Date, Field, ParseInput, Reading};

use super::dto::QuickReadingDto;
use super::error::ApiError;
use crate::plugin_host::PluginHost;

/// The score of every reading the core makes, see the module docs.
pub const CORE_SCORE: f32 = 0.5;

/// The quick-add line the plugins are asked about.
pub(super) struct Line<'a> {
    /// The text as typed.
    pub text: &'a str,
    /// The date selected in the calendar.
    pub selected: Date,
    /// The core's first reading of the text.
    pub core: &'a QuickParse,
}

impl Line<'_> {
    /// The span the core read: the typed time and length, or its default.
    fn core_span(&self) -> Span {
        Span::new(self.core.start, self.core.start + self.core.dur)
    }
}

/// Asks `plugin` to read `line`, and returns its readings with the scores, as
/// DTOs. `settings` gives the plugin's stored settings. A plugin that fails,
/// is paused or is off adds nothing (its failure is in its health and log).
///
/// # Errors
///
/// `internal` if a stored setting cannot be read.
pub(super) fn plugin_readings(
    host: &PluginHost,
    now: Moment,
    plugin: &str,
    line: &Line<'_>,
    settings: &dyn Fn(&str) -> Result<Vec<Field>, ApiError>,
) -> Result<Vec<(f32, QuickReadingDto)>, ApiError> {
    let core_reading = CoreReading {
        date: line.core.date,
        planned: line.core.timed.then(|| line.core_span()),
        words: line.core.words.clone(),
    };
    let Ok(info) = host.registry().info(plugin) else {
        return Ok(Vec::new());
    };
    let input = ParseInput {
        text: line.text.to_owned(),
        today: now.today,
        now: now.now,
        selected: line.selected,
        core: core_reading,
        settings: effective_settings(&info, settings(plugin)?),
    };
    Ok(match host.registry().parse(plugin, now.now_ms, &input) {
        Ok(Reply::Done(readings)) => readings
            .into_iter()
            .map(|r| (r.score, dto_of(plugin, r, line)))
            .collect(),
        _ => Vec::new(),
    })
}

/// The quick-add reading for `reading` of plugin `plugin`: a reading without
/// a planned span takes the core's time and length, and every reading takes
/// the core's repeat rule and its end, preset and warnings. A plugin reading is
/// never open for todos (the core's warning for an ignored `+todos` comes with
/// the warnings).
fn dto_of(plugin: &str, reading: Reading, line: &Line<'_>) -> QuickReadingDto {
    let span = reading.planned.unwrap_or_else(|| line.core_span());
    QuickReadingDto {
        type_id: reading.type_id,
        title: reading.title,
        date: reading.date.to_string(),
        start_min: span.start,
        dur_min: span.end - span.start,
        recur: line.core.recur.map(|r| r.to_string()),
        until: line.core.until.map(|u| u.to_string()),
        preset: line.core.preset.clone(),
        plugin: Some(plugin.to_owned()),
        plan: reading.plan,
        summary: Some(reading.summary),
        warnings: line.core.warnings.clone(),
        ..QuickReadingDto::default()
    }
}

/// Puts the core's readings (each [`CORE_SCORE`]) and the plugins' (with their
/// scores) in one list, best first; see the module docs for ties.
pub(super) fn merge_readings(
    core: Vec<QuickReadingDto>,
    plugin: Vec<(f32, QuickReadingDto)>,
) -> Vec<QuickReadingDto> {
    let mut all: Vec<(f32, QuickReadingDto)> = core.into_iter().map(|r| (CORE_SCORE, r)).collect();
    all.extend(plugin);
    // A stable sort: equal scores keep the order above.
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    all.into_iter().map(|(_, r)| r).collect()
}
