//! Runs `fill_cases.json`, the cases the TypeScript demo fill shares, against
//! `diurna_core::tasks::fill`. The case file deserialises straight into the
//! real input and output types.

use std::collections::HashSet;

use diurna_core::tasks::{fill, Assignment, NotPlaced, Skip, Target, Unit};
use diurna_core::Date;
use serde::Deserialize;

const CASES: &str = include_str!("fill_cases.json");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    /// Free text for the reader of the file; not checked.
    #[serde(rename = "description")]
    _description: String,
    today: Date,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    name: String,
    /// Free text for the reader of the file; not checked.
    #[serde(rename = "note")]
    _note: Option<String>,
    units: Vec<Unit>,
    targets: Vec<Target>,
    skips: Vec<Skip>,
    expected: Expected,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Expected {
    assignments: Vec<Assignment>,
    unplaced: Vec<NotPlaced>,
}

#[test]
fn tasks_fill_cases_json() {
    let file: File = serde_json::from_str(CASES).expect("fill_cases.json parses");
    assert!(!file.cases.is_empty());

    let mut names = HashSet::new();
    for case in file.cases {
        assert!(
            names.insert(case.name.clone()),
            "duplicate case {}",
            case.name
        );
        let result = fill(&case.units, &case.targets, &case.skips, file.today);
        assert_eq!(
            result.assignments, case.expected.assignments,
            "assignments of case {}",
            case.name
        );
        assert_eq!(
            result.unplaced, case.expected.unplaced,
            "unplaced of case {}",
            case.name
        );
    }
}
