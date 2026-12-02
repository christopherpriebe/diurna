//! Runs `recur_cases.json`, the cases the TypeScript demo's occurrence
//! expansion shares, against `Recurrence::{expand, expand_overlapping}`.

use std::collections::HashSet;

use diurna_core::{Date, ExceptionSet, Recurrence, Rule};
use serde::Deserialize;

const CASES: &str = include_str!("recur_cases.json");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    /// Free text for the reader of the file; not checked.
    #[serde(rename = "description")]
    _description: String,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    name: String,
    /// Free text for the reader of the file; not checked.
    #[serde(rename = "note")]
    _note: Option<String>,
    rule: Rule,
    start: Date,
    until: Option<Date>,
    skips: Vec<Date>,
    from: Date,
    to: Date,
    expected: Expected,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Expected {
    expand: Vec<Date>,
    expand_overlapping: Vec<Date>,
}

#[test]
fn recur_cases_json_matches() {
    let file: File = serde_json::from_str(CASES).expect("recur_cases.json parses");
    assert!(file.cases.len() > 20);

    let mut names = HashSet::new();
    for case in &file.cases {
        let name = &case.name;
        assert!(names.insert(name.clone()), "duplicate case {name}");

        let series = Recurrence::new(case.rule, case.start, case.until);
        let mut skips = ExceptionSet::new();
        for date in &case.skips {
            skips.skip(*date);
        }
        let dates = |found: Vec<diurna_core::Occurrence>| -> Vec<Date> {
            found.into_iter().map(|o| o.date).collect()
        };
        assert_eq!(
            dates(series.expand("s", case.from, case.to, &skips)),
            case.expected.expand,
            "expand of {name}"
        );
        assert_eq!(
            dates(series.expand_overlapping("s", case.from, case.to, &skips)),
            case.expected.expand_overlapping,
            "expand_overlapping of {name}"
        );
    }
}
