//! Runs `field_check_cases.json`, the cases the UI's `valueProblem` shares,
//! against `FieldDef::check`.

use std::collections::HashSet;

use diurna_sdk::prelude::*;
use serde::Deserialize;

const CASES: &str = include_str!("field_check_cases.json");

/// The most cases that may run on one side only.
const MOST_SCOPED: usize = 3;

#[derive(Deserialize)]
struct File {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    name: String,
    /// Free text for the reader of the file; not checked.
    #[serde(rename = "note")]
    _note: Option<String>,
    kind: FieldKind,
    /// Kept as JSON: a `ui_only` value may not fit the host's types.
    value: serde_json::Value,
    expected: Outcome,
    scope: Option<Scope>,
    reason: Option<String>,
}

#[derive(Deserialize, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Ok,
    Error,
}

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Scope {
    UiOnly,
    HostOnly,
}

#[test]
fn field_check_cases_json_matches() {
    let file: File = serde_json::from_str(CASES).expect("field_check_cases.json parses");
    assert!(file.cases.len() > 50);
    let scoped = file.cases.iter().filter(|c| c.scope.is_some()).count();
    assert!(scoped <= MOST_SCOPED, "{scoped} cases run on one side only");

    let mut names = HashSet::new();
    for case in file.cases {
        let name = &case.name;
        assert!(names.insert(name.clone()), "duplicate case {name}");
        if case.scope.is_some() {
            let reason = case.reason.as_deref().unwrap_or_default();
            assert!(!reason.is_empty(), "{name}: a scoped case needs a reason");
        }
        if case.scope == Some(Scope::UiOnly) {
            continue;
        }
        let value: FieldValue = serde_json::from_value(case.value).expect("a field value");
        let def = FieldDef::new("f", case.kind, Phase::Both);
        let got = match def.check(&value) {
            Ok(()) => Outcome::Ok,
            Err(_) => Outcome::Error,
        };
        assert_eq!(got, case.expected, "{name}");
    }
}
