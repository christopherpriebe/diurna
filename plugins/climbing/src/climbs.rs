//! How a climb went, and the `target` text.
//!
//! `target` is a text of grades separated by `;`, `,` or a new line, without
//! a status: `V5`, `V5; 7a`. Grades are read as in [`crate::grade`]: V-scale
//! (`V4`) and Font (`6B+`) for boulders, French (`6b+`) and YDS (`5.11a`) for
//! routes. An entry that cannot be read is skipped and reported as an
//! [`EntryError`].

use diurna_sdk::{parse_entries, EntryError};

use crate::grade::{parse_grade, Grade};

/// How a climb went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Status {
    /// Climbed to the top without falls.
    Sent,
    /// Tried and not (yet) sent.
    Project,
}

impl Status {
    /// The word used for the status in messages.
    pub(crate) fn word(self) -> &'static str {
        match self {
            Status::Sent => "sent",
            Status::Project => "project",
        }
    }
}

/// One entry: a grade, how it went and how many times.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Climb {
    /// The grade, normalised.
    pub grade: Grade,
    /// Sent or project.
    pub status: Status,
    /// How many times, from 1.
    pub count: u32,
}

/// The largest count accepted.
pub(crate) const MAX_COUNT: u32 = 99;

/// The pieces of `text` between entry separators (`;`, `,` or a new line).
fn entries(text: &str) -> impl Iterator<Item = &str> {
    text.split(['\n', ';', ','])
}

/// Reads a `target` text: grades separated like climbs. The errors carry the
/// reasons [`parse_grade`] gives.
pub(crate) fn parse_targets(text: &str) -> (Vec<Grade>, Vec<EntryError>) {
    parse_entries(entries(text), parse_grade)
}
