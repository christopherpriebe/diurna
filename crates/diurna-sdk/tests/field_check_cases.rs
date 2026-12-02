//! Runs `field_check_cases.json`, the cases the UI's `valueProblem` shares,
//! against `FieldDef::check`.
//!
//! The file's `kind` and `value` are read as plain JSON first and compared with
//! what the SDK types make of them: serde ignores a misspelled key inside a
//! spec (`mni` for `min`), so a case would silently test a looser field than it
//! says. An error case may also name the `rule` it breaks, which is checked
//! against the [`FieldError`] variant.

use std::collections::HashSet;

use diurna_sdk::prelude::*;
use diurna_sdk::FieldError;
use serde::Deserialize;

const CASES: &str = include_str!("field_check_cases.json");

/// The most cases that may run on one side only.
const MOST_SCOPED: usize = 3;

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
    /// Kept as JSON to compare its keys with the SDK type's.
    kind: serde_json::Value,
    /// Kept as JSON: a `ui_only` value may not fit the host's types.
    value: serde_json::Value,
    expected: Outcome,
    /// The [`FieldError`] variant of an error case, in snake case (see
    /// [`rule_name`]); absent when the case does not say.
    rule: Option<String>,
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

/// The snake-case name of the rule a [`FieldError`] reports. No catch-all arm:
/// a new variant must be named here.
fn rule_name(error: &FieldError) -> &'static str {
    match error {
        FieldError::WrongKind { .. } => "wrong_kind",
        FieldError::NotFinite => "not_finite",
        FieldError::BelowMin { .. } => "below_min",
        FieldError::AboveMax { .. } => "above_max",
        FieldError::OffStep { .. } => "off_step",
        FieldError::NotAnOption(_) => "not_an_option",
        FieldError::DuplicateChoice(_) => "duplicate_choice",
        FieldError::TimeOutOfRange(_) => "time_out_of_range",
        FieldError::EmptyRef => "empty_ref",
        FieldError::TooLong { .. } => "too_long",
        FieldError::TooManySegments { .. } => "too_many_segments",
        FieldError::SegmentTooLong { .. } => "segment_too_long",
        FieldError::TooManyRows { .. } => "too_many_rows",
        FieldError::DuplicateCell { .. } => "duplicate_cell",
        FieldError::MissingCell { .. } => "missing_cell",
        FieldError::BadCell { .. } => "bad_cell",
        FieldError::NotUnique { .. } => "not_unique",
        FieldError::ValueTooLarge { .. } => "value_too_large",
    }
}

/// The key paths of `raw` (object keys and array positions, joined by `/`)
/// that `kept` does not have.
fn lost_paths(
    raw: &serde_json::Value,
    kept: &serde_json::Value,
    path: &str,
    lost: &mut Vec<String>,
) {
    use serde_json::Value;
    match raw {
        Value::Object(map) => {
            for (key, value) in map {
                let here = format!("{path}/{key}");
                match kept.get(key.as_str()) {
                    Some(kept) => lost_paths(value, kept, &here, lost),
                    None => lost.push(here),
                }
            }
        }
        Value::Array(items) => {
            for (i, value) in items.iter().enumerate() {
                let here = format!("{path}/{i}");
                match kept.get(i) {
                    Some(kept) => lost_paths(value, kept, &here, lost),
                    None => lost.push(here),
                }
            }
        }
        _ => {}
    }
}

/// Reads `raw` as a `T` and fails if writing it back out loses a key of `raw`
/// (a key serde did not know and dropped).
fn read_whole<T>(raw: &serde_json::Value, what: &str, name: &str) -> T
where
    T: serde::de::DeserializeOwned + serde::Serialize,
{
    let parsed: T = serde_json::from_value(raw.clone())
        .unwrap_or_else(|e| panic!("{name}: the {what} does not parse: {e}"));
    let written = serde_json::to_value(&parsed).expect("the SDK type serialises");
    let mut lost = Vec::new();
    lost_paths(raw, &written, "", &mut lost);
    assert!(
        lost.is_empty(),
        "{name}: the {what} has keys the SDK type drops (misspelled?): {lost:?}"
    );
    parsed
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
        let kind: FieldKind = read_whole(&case.kind, "kind", name);
        if case.scope == Some(Scope::UiOnly) {
            assert!(
                case.rule.is_none(),
                "{name}: a ui_only case never runs here, so it names no rule"
            );
            continue;
        }
        let value: FieldValue = read_whole(&case.value, "value", name);
        let def = FieldDef::new("f", kind, Phase::Both);
        let result = def.check(&value);
        let got = match &result {
            Ok(()) => Outcome::Ok,
            Err(_) => Outcome::Error,
        };
        assert_eq!(got, case.expected, "{name}");
        match (&result, &case.rule) {
            (Err(error), Some(rule)) => assert_eq!(rule_name(error), rule, "{name}: {error}"),
            (Ok(()), Some(rule)) => panic!("{name}: an ok case names the rule {rule}"),
            (_, None) => {}
        }
    }
}
