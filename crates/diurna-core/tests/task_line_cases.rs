//! Runs `task_line_cases.json`, the cases the TypeScript demo parser shares,
//! against `diurna_core::tasks::parse_task_line`.

use std::collections::HashSet;

use diurna_core::tasks::{parse_task_line, Priority};
use diurna_core::Date;
use serde::Deserialize;

const CASES: &str = include_str!("task_line_cases.json");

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
    line: String,
    expected: Expected,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Expected {
    text: String,
    due: Option<Date>,
    priority: Option<String>,
    estimate_min: Option<u32>,
    warnings: Vec<String>,
}

#[test]
fn task_line_cases_json() {
    let file: File = serde_json::from_str(CASES).expect("task_line_cases.json parses");
    assert!(file.cases.len() > 30);

    let mut names = HashSet::new();
    for case in file.cases {
        assert!(
            names.insert(case.name.clone()),
            "duplicate case {}",
            case.name
        );
        let got = parse_task_line(&case.line, file.today);
        let want = case.expected;
        let name = &case.name;
        assert_eq!(got.fields.text, want.text, "text of {name}");
        assert_eq!(got.fields.due, want.due, "due of {name}");
        assert_eq!(
            got.fields.priority,
            want.priority
                .map(|p| p.parse::<Priority>().expect("a priority")),
            "priority of {name}"
        );
        assert_eq!(
            got.fields.estimate_min, want.estimate_min,
            "estimate of {name}"
        );
        assert_eq!(got.warnings, want.warnings, "warnings of {name}");
    }
}
