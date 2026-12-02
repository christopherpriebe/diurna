//! The `runs` field as rows (contract 0.2): its declaration, reading and the
//! write check.
//!
//! A session's runs are a list of rows, one run each:
//!
//! | Column | Kind | Meaning |
//! | --- | --- | --- |
//! | `level` | `ref` to `geometry-dash/levels`, required | the level, an entry of the level list |
//! | `start` | number 0 to 100 %, optional (0 when empty; a new row has nothing prefilled) | where the run started |
//! | `end` | number 0 to 100 %, optional | where it ended; without it the row is time on the level with no run |
//! | `played` | duration, minutes | time spent on this row; a level's time is the sum over its rows |
//!
//! A row with a level and a `played` time but no `end` is play time with no
//! run (practice mode, a level not yet attempted). Rows the plugin cannot read
//! (a missing level, a run that ends before it starts) are skipped or lose their
//! run; the write check ([`problems`]) keeps the app from storing them in the
//! first place.

use diurna_sdk::prelude::*;

use crate::collection::LEVELS_ID;
use crate::runs::Run;

/// Column: the level (a ref to the level list).
pub(crate) const LEVEL: &str = "level";
/// Column: where the run started, in percent.
pub(crate) const START: &str = "start";
/// Column: where the run ended, in percent.
pub(crate) const END: &str = "end";
/// Column: time spent.
pub(crate) const PLAYED: &str = "played";

/// The key of the field.
pub(crate) const RUNS: &str = "runs";

/// The longest time on one row accepted: 24 hours, in seconds.
const MAX_PLAYED_SECONDS: u32 = 24 * 3600;

/// The declaration of the `runs` field.
pub(crate) fn def() -> FieldDef {
    let percent = || Kind::number().unit("%").range(0.0, 100.0);
    FieldDef::new(
        RUNS,
        Kind::rows()
            .column(
                ColumnDef::new(LEVEL, CellKind::reference(LEVELS_ID))
                    .label("Level")
                    .required()
                    .help("A level of your level list. Add one from the picker."),
            )
            .column(
                ColumnDef::new(START, percent())
                    .label("From")
                    .help("Where the run started. Empty is 0."),
            )
            .column(
                ColumnDef::new(END, percent())
                    .label("To")
                    .help("Leave empty for time on the level with no run."),
            )
            .column(
                ColumnDef::new(
                    PLAYED,
                    Kind::duration().minutes().max(MAX_PLAYED_SECONDS),
                )
                .label("Played")
                .help("Time spent on this row. A level's time is the sum over its rows."),
            ),
        Phase::Actual,
    )
    .label("Runs")
    .help("One row per run, from where it started to where it ended. 0 to 100 completes the level. A row with only a level and a time is play time with no run.")
}

/// A row of the field, read: the level it names and what it holds.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RunRow {
    /// The key of the level list entry the row names.
    pub level: String,
    /// The run, if the row has a readable one.
    pub run: Option<Run>,
    /// Minutes played on this row, if given.
    pub minutes: Option<i32>,
}

/// The number in cell `key`, if it is a finite number.
pub(crate) fn number(row: &Row, key: &str) -> Option<f64> {
    match row.get(key) {
        Some(CellValue::Number(n)) if n.is_finite() => Some(*n),
        _ => None,
    }
}

/// Reads the rows of the field: rows without a level are skipped. A row
/// without an `end` has no run (it is time on the level), and so has one whose
/// run cannot be read (a percent outside 0 to 100, a run that ends before it
/// starts, a start without an end); it still counts for its level and its time.
/// A row with an `end` and no `start` runs from 0.
pub(crate) fn read(rows: &[Row]) -> Vec<RunRow> {
    rows.iter().filter_map(read_row).collect()
}

/// One row, or `None` when it names no level.
fn read_row(row: &Row) -> Option<RunRow> {
    let level = match row.get(LEVEL) {
        Some(CellValue::Ref(key)) if !key.is_empty() => key.clone(),
        _ => return None,
    };
    let minutes = match row.get(PLAYED) {
        Some(CellValue::Duration(seconds)) => i32::try_from(seconds / 60).ok(),
        _ => None,
    };
    Some(RunRow {
        level,
        run: run(row),
        minutes,
    })
}

/// The row's run: from `start` (0 when empty) to `end`, if there is an `end`
/// and both lie in 0 to 100 with the run not ending before it starts.
fn run(row: &Row) -> Option<Run> {
    let end = number(row, END)?;
    let start = number(row, START).unwrap_or(0.0);
    ((0.0..=100.0).contains(&start) && (0.0..=100.0).contains(&end) && end >= start)
        .then_some(Run { start, end })
}

/// What is wrong with the rows of a `runs` value the user is writing, under
/// its "To" cell: a run that ends before it starts, and a start without an end.
pub(crate) fn problems(rows: &[Row]) -> Vec<Problem> {
    rows.iter()
        .enumerate()
        .filter_map(|(i, row)| {
            let at = u32::try_from(i).unwrap_or(u32::MAX);
            match (number(row, START), number(row, END)) {
                (Some(start), Some(end)) if end < start => {
                    Some(Problem::cell(at, END, "A run can't end before it starts."))
                }
                (Some(_), None) => Some(Problem::cell(
                    at,
                    END,
                    "Fill in where the run ended, or clear From for time with no run.",
                )),
                _ => None,
            }
        })
        .collect()
}
