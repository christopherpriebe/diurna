//! Grades: the scales, the conversion tables and the ranks grades compare by.
//!
//! A [`Grade`] is a discipline and a rank. Two grades of the same discipline
//! compare by rank whatever scale they were written in; grades of different
//! disciplines are never compared (the rules and stats keep them apart).
//!
//! # Boulders: V-scale and Font
//!
//! The rank of a boulder grade is its V grade, with `VB` as 0 and `V0` as 1.
//! Font grades convert with the standard table below; a Font grade between two
//! V grades (`6A+`) takes the lower one, and a V grade that spans two Font
//! grades is shown as both (`6A/6A+`) when the preferred scale is Font.
//!
//! | V | VB | V0 | V1 | V2 | V3 | V4 | V5 | V6 | V7 | V8 | V9 | V10 | V11 | V12 | V13 | V14 | V15 | V16 | V17 |
//! | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
//! | Font | 3 | 4, 4+ | 5 | 5+ | 6A, 6A+ | 6B, 6B+ | 6C, 6C+ | 7A | 7A+ | 7B, 7B+ | 7C | 7C+ | 8A | 8A+ | 8B | 8B+ | 8C | 8C+ | 9A |
//!
//! # Routes: French and YDS
//!
//! The rank of a route grade is its French grade (4a is 0, 9c is 28). YDS
//! converts with the standard table below; French 6b+ spans two YDS grades,
//! so both 5.10d and 5.11a are rank 6b+ and a rank is shown as `5.10d/5.11a`
//! when YDS is preferred. Everywhere else the two scales line up one to one.
//!
//! | French | 4a | 4b | 4c | 5a | 5b | 5c | 6a | 6a+ | 6b | 6b+ | 6c | 6c+ | 7a | 7a+ | 7b |
//! | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
//! | YDS | 5.4 | 5.5 | 5.6 | 5.7 | 5.8 | 5.9 | 5.10a | 5.10b | 5.10c | 5.10d, 5.11a | 5.11b | 5.11c | 5.11d | 5.12a | 5.12b |
//!
//! | French | 7b+ | 7c | 7c+ | 8a | 8a+ | 8b | 8b+ | 8c | 8c+ | 9a | 9a+ | 9b | 9b+ | 9c |
//! | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
//! | YDS | 5.12c | 5.12d | 5.13a | 5.13b | 5.13c | 5.13d | 5.14a | 5.14b | 5.14c | 5.14d | 5.15a | 5.15b | 5.15c | 5.15d |
//!
//! # Telling the scales apart
//!
//! Case decides between Font and French, the common convention: `6A+`,
//! `7B` are Font boulders, `6a+`, `7b` are French routes. `V` grades and
//! `5.` grades are never ambiguous, and `V` or `5.` may be written in either
//! case (`v4`, `5.10A`). A grade without a letter is a Font boulder only for
//! `3`, `4`, `4+`, `5` and `5+`; `6` and up need a letter.

use diurna_sdk::quoted;

/// Boulders or routes: grades only compare within one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Discipline {
    /// Bouldering.
    Boulder,
    /// Roped routes.
    Route,
}

impl Discipline {
    /// Both disciplines, boulders first.
    pub(crate) const ALL: [Discipline; 2] = [Discipline::Boulder, Discipline::Route];

    /// How many ranks the discipline has.
    pub(crate) fn count(self) -> usize {
        match self {
            Discipline::Boulder => BOULDERS.len(),
            Discipline::Route => ROUTES.len(),
        }
    }

    /// How many ranks below the hardest send still count as hard: one V
    /// grade for boulders, two steps of the route table (about one letter
    /// grade, e.g. 6b to 6c) for routes.
    pub(crate) fn hard_band(self) -> usize {
        match self {
            Discipline::Boulder => 1,
            Discipline::Route => 2,
        }
    }

    /// Lower-case name for messages and labels.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Discipline::Boulder => "boulder",
            Discipline::Route => "route",
        }
    }
}

/// The scale boulder grades are shown in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum BoulderScale {
    /// V0, V1, ...
    #[default]
    V,
    /// 6A, 7B+, ...
    Font,
}

/// The scale route grades are shown in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum RouteScale {
    /// 6a, 7b+, ...
    #[default]
    French,
    /// 5.10a, 5.12c, ...
    Yds,
}

/// The preferred scales grades are shown in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Scales {
    /// For boulders.
    pub boulder: BoulderScale,
    /// For routes.
    pub route: RouteScale,
}

/// V-scale labels by rank.
const V_LABELS: [&str; 19] = [
    "VB", "V0", "V1", "V2", "V3", "V4", "V5", "V6", "V7", "V8", "V9", "V10", "V11", "V12", "V13",
    "V14", "V15", "V16", "V17",
];

/// Font labels by rank; a rank that spans two Font grades lists both.
const BOULDERS: [&str; 19] = [
    "3", "4/4+", "5", "5+", "6A/6A+", "6B/6B+", "6C/6C+", "7A", "7A+", "7B/7B+", "7C", "7C+", "8A",
    "8A+", "8B", "8B+", "8C", "8C+", "9A",
];

/// Route labels by rank: French, then YDS (two grades when French spans
/// both).
pub(crate) const ROUTES: [(&str, &str); 29] = [
    ("4a", "5.4"),
    ("4b", "5.5"),
    ("4c", "5.6"),
    ("5a", "5.7"),
    ("5b", "5.8"),
    ("5c", "5.9"),
    ("6a", "5.10a"),
    ("6a+", "5.10b"),
    ("6b", "5.10c"),
    ("6b+", "5.10d/5.11a"),
    ("6c", "5.11b"),
    ("6c+", "5.11c"),
    ("7a", "5.11d"),
    ("7a+", "5.12a"),
    ("7b", "5.12b"),
    ("7b+", "5.12c"),
    ("7c", "5.12d"),
    ("7c+", "5.13a"),
    ("8a", "5.13b"),
    ("8a+", "5.13c"),
    ("8b", "5.13d"),
    ("8b+", "5.14a"),
    ("8c", "5.14b"),
    ("8c+", "5.14c"),
    ("9a", "5.14d"),
    ("9a+", "5.15a"),
    ("9b", "5.15b"),
    ("9b+", "5.15c"),
    ("9c", "5.15d"),
];

/// A grade, normalised to a discipline and a rank within it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Grade {
    /// Boulder or route.
    pub discipline: Discipline,
    /// Position in the discipline's table, easiest first.
    pub rank: usize,
}

impl Grade {
    /// The grade of `rank` in `discipline`.
    pub(crate) fn new(discipline: Discipline, rank: usize) -> Grade {
        Grade { discipline, rank }
    }

    /// The grade written in the preferred scale of its discipline.
    pub(crate) fn label(&self, scales: &Scales) -> String {
        match (self.discipline, scales.boulder, scales.route) {
            (Discipline::Boulder, BoulderScale::V, _) => V_LABELS[self.rank].to_owned(),
            (Discipline::Boulder, BoulderScale::Font, _) => BOULDERS[self.rank].to_owned(),
            (Discipline::Route, _, RouteScale::French) => ROUTES[self.rank].0.to_owned(),
            (Discipline::Route, _, RouteScale::Yds) => ROUTES[self.rank].1.to_owned(),
        }
    }
}

/// Why a token is not a grade.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GradeError {
    /// Not recognisable as a grade at all.
    Unknown,
    /// Looks like a grade but is not one, with the reason (already quoted
    /// and worded for the user).
    Invalid(String),
}

/// Reads a grade in the syntax of the crate docs. The error is a sentence
/// that starts with the quoted token.
pub(crate) fn parse_grade(token: &str) -> Result<Grade, String> {
    read_grade(token).map_err(|e| match e {
        GradeError::Unknown => format!(
            "{} is not a grade (V0, 6A or 7B+ for boulders; 6b+ or 5.11a for routes)",
            quoted(token)
        ),
        GradeError::Invalid(message) => message,
    })
}

/// Reads a grade, telling a token that is no grade from one that is a bad
/// grade.
pub(crate) fn read_grade(token: &str) -> Result<Grade, GradeError> {
    if let Some(rest) = token.strip_prefix(['V', 'v']) {
        read_v(token, rest)
    } else if let Some(rest) = token.strip_prefix("5.") {
        read_yds(token, rest)
    } else {
        read_font_or_french(token)
    }
}

/// `V4`, `VB`.
fn read_v(token: &str, rest: &str) -> Result<Grade, GradeError> {
    if rest.eq_ignore_ascii_case("b") {
        return Ok(Grade::new(Discipline::Boulder, 0));
    }
    if rest.is_empty() || !rest.chars().all(|c| c.is_ascii_digit()) {
        return Err(GradeError::Unknown);
    }
    // A number too big for usize fails to parse and is above V17 as well.
    match rest.parse::<usize>() {
        Ok(n) if n < V_LABELS.len() - 1 => Ok(Grade::new(Discipline::Boulder, n + 1)),
        _ => Err(GradeError::Invalid(format!(
            "{} is above V17, the top of the V-scale",
            quoted(token)
        ))),
    }
}

/// `5.9`, `5.10a`.
fn read_yds(token: &str, rest: &str) -> Result<Grade, GradeError> {
    let lower = token.to_lowercase();
    if let Some(rank) = ROUTES
        .iter()
        .position(|(_, yds)| yds.split('/').any(|label| label == lower))
    {
        return Ok(Grade::new(Discipline::Route, rank));
    }
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return Err(GradeError::Unknown);
    }
    match digits.parse::<u32>() {
        Ok(0..=3) => Err(GradeError::Invalid(format!(
            "{} is below 5.4, the easiest grade supported",
            quoted(token)
        ))),
        Ok(n @ 10..=15) if digits == rest => Err(GradeError::Invalid(format!(
            "{} needs a letter from a to d, like 5.{n}a",
            quoted(token)
        ))),
        Ok(16..) | Err(_) => Err(GradeError::Invalid(format!(
            "{} is above 5.15d, the top of YDS",
            quoted(token)
        ))),
        _ => Err(GradeError::Unknown),
    }
}

/// `6A+` (Font boulder) or `6a+` (French route).
fn read_font_or_french(token: &str) -> Result<Grade, GradeError> {
    if let Some(rank) = BOULDERS
        .iter()
        .position(|labels| labels.split('/').any(|label| label == token))
    {
        return Ok(Grade::new(Discipline::Boulder, rank));
    }
    if let Some(rank) = ROUTES.iter().position(|(french, _)| *french == token) {
        return Ok(Grade::new(Discipline::Route, rank));
    }
    let digits = token.strip_suffix('+').unwrap_or(token);
    if matches!(digits.parse::<u32>(), Ok(6..=9)) {
        return Err(GradeError::Invalid(format!(
            "{} needs a letter: {digits}A for a boulder (Font), {digits}a for a route (French)",
            quoted(token)
        )));
    }
    Err(GradeError::Unknown)
}
