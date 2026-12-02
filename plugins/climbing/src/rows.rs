//! The `climbs` field as rows (contract 0.2): its declaration, reading and the
//! write check.
//!
//! A session's climbs are a list of rows:
//!
//! | Column | Kind | Meaning |
//! | --- | --- | --- |
//! | `grade` | text, required | the grade in any scale of the crate docs: `V4`, `6B+`, `6b+`, `5.11a` |
//! | `status` | choice sent or project, required (new rows start as sent) | how it went |
//! | `count` | whole number 1 to 99, optional | how many times; no count is once |
//!
//! Case matters in a grade (`6A` is Font, a boulder; `6a` is French, a
//! route), so the cell is free text checked by [`problems`] rather than a
//! choice from a fixed list.

use diurna_sdk::prelude::*;

use crate::climbs::{Climb, Status, MAX_COUNT};
use crate::grade::parse_grade;

/// The key of the field.
pub(crate) const CLIMBS: &str = "climbs";
/// Column: the grade.
pub(crate) const GRADE: &str = "grade";
/// Column: sent or project.
pub(crate) const STATUS: &str = "status";
/// Column: how many times.
pub(crate) const COUNT: &str = "count";

/// The `status` option for a send.
const SENT: &str = "sent";
/// The `status` option for a project.
const PROJECT: &str = "project";

/// The declaration of the `climbs` field.
pub(crate) fn def() -> FieldDef {
    FieldDef::new(
        CLIMBS,
        Kind::rows()
            .column(
                ColumnDef::new(GRADE, CellKind::text())
                    .label("Grade")
                    .required()
                    .placeholder("V4")
                    .help("V4 or 6B for a boulder, 6b+ or 5.11a for a route. Case matters: 6A is Font, 6a is French."),
            )
            .column(
                ColumnDef::new(STATUS, CellKind::choice([SENT, PROJECT]))
                    .label("Status")
                    .required()
                    .default(CellValue::Choice(SENT.into())),
            )
            .column(
                ColumnDef::new(
                    COUNT,
                    Kind::number().range(1.0, f64::from(MAX_COUNT)).step(1.0),
                )
                .label("Count")
                .help("How many times. Empty is once."),
            ),
        Phase::Actual,
    )
    .label("Climbs")
    .help("One row per grade and status. Several sends of a grade go in one row with a count.")
}

/// The climbs of the rows of a `climbs` value, and a message for each row that
/// cannot be read (keyed by its 1-based position). A row that cannot be read is
/// skipped.
pub(crate) fn read(rows: &[Row]) -> (Vec<Climb>, Vec<EntryError>) {
    let mut climbs = Vec::new();
    let mut errors = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        match read_row(row) {
            Ok(climb) => climbs.push(climb),
            Err(message) => errors.push(EntryError {
                entry: i + 1,
                message,
            }),
        }
    }
    (climbs, errors)
}

/// One row as a climb.
fn read_row(row: &Row) -> Result<Climb, String> {
    let grade = match row.get(GRADE) {
        Some(CellValue::Text(text)) => parse_grade(text.trim())?,
        _ => return Err("it has no grade".to_owned()),
    };
    let status = match row.get(STATUS) {
        Some(CellValue::Choice(s)) if s == SENT => Status::Sent,
        Some(CellValue::Choice(s)) if s == PROJECT => Status::Project,
        _ => return Err("it needs sent or project".to_owned()),
    };
    let count = match row.get(COUNT) {
        None => 1,
        Some(CellValue::Number(n))
            if n.is_finite() && n.fract() == 0.0 && (1.0..=f64::from(MAX_COUNT)).contains(n) =>
        {
            *n as u32
        }
        Some(_) => {
            return Err(format!(
                "the count is not a whole number from 1 to {MAX_COUNT}"
            ))
        }
    };
    Ok(Climb {
        grade,
        status,
        count,
    })
}

/// What is wrong with the rows of a `climbs` value the user is writing: a
/// grade that is no grade, under its "Grade" cell, with the reason.
pub(crate) fn problems(rows: &[Row]) -> Vec<Problem> {
    rows.iter()
        .enumerate()
        .filter_map(|(i, row)| {
            let Some(CellValue::Text(text)) = row.get(GRADE) else {
                return None;
            };
            let message = parse_grade(text.trim()).err()?;
            Some(Problem::cell(
                u32::try_from(i).unwrap_or(u32::MAX),
                GRADE,
                message,
            ))
        })
        .collect()
}
