//! Checks of a command's result against the fixture's type expressions.
//!
//! # The type-expression grammar
//!
//! ```text
//! expr     = alt ( "|" alt )* [ "[]" ] [ "?" ]
//! alt      = primitive | enum | "FieldValue" | "FieldKind" | type
//! primitive = "string" | "number" | "boolean" | "date" | "null" | "void"
//! ```
//!
//! - `string`, `number`, `boolean`: the JSON type of that name. `date` is a
//!   `YYYY-MM-DD` string; `null` and `void` are JSON `null`.
//! - An *enum* is a key of the fixture's `enums`: a string that is one of its
//!   values.
//! - `FieldValue` and `FieldKind` are a variant of the SDK enum of that name,
//!   in the shape the fixture's samples show.
//! - A *type* is a key of `types` or `unseen`: a non-null object must have
//!   exactly the fields of one of the named types, plus its tag value if it
//!   has a tag, and each field is checked against its own expression.
//! - `A|B` accepts any one alternative. `[]` makes an array, checked element
//!   by element; `?` additionally allows `null` (so `A[]?` is an array or
//!   `null`).
//!
//! [`Seen`] records which types were matched and which nullable or array
//! fields were non-null or non-empty, so that the tests can fail when the
//! fixture lists something the seed data never exercises
//! ([`coverage_problems`]).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::fixture::{Contract, TypeSpec};

/// What [`check_result`] has seen, to prove that the fixture is exercised.
#[derive(Default)]
pub struct Seen {
    /// Names of the types an object was matched against.
    pub types: BTreeSet<String>,
    /// `Type.field` of every nullable field that was non-null in some result.
    pub non_null: BTreeSet<String>,
    /// `Type.field` of every array field that was non-empty in some result.
    pub non_empty: BTreeSet<String>,
}

/// A type expression, split up.
pub struct TypeExpr<'a> {
    /// The alternatives of `A|B`.
    pub names: Vec<&'a str>,
    /// Whether it is an array (`[]`).
    pub array: bool,
    /// Whether `null` is allowed (`?`).
    pub nullable: bool,
}

impl<'a> TypeExpr<'a> {
    /// Splits `spec` into `?`, `[]` and the alternatives.
    pub fn parse(spec: &'a str) -> Self {
        let (rest, nullable) = spec
            .strip_suffix('?')
            .map_or((spec, false), |rest| (rest, true));
        let (rest, array) = rest
            .strip_suffix("[]")
            .map_or((rest, false), |rest| (rest, true));
        TypeExpr {
            names: rest.split('|').collect(),
            array,
            nullable,
        }
    }
}

/// What is wrong with the coverage of the nullable and array fields of
/// `specs`, given what `seen`: a field that was never non-null or non-empty
/// and is not in the fixture's `uncovered` list, and an `uncovered` entry that
/// names no such field or is covered after all (a stale entry).
pub fn coverage_problems<'a>(
    contract: &Contract,
    seen: &Seen,
    specs: impl Iterator<Item = (&'a String, &'a TypeSpec)>,
) -> Vec<String> {
    let mut problems = Vec::new();
    let mut listed = BTreeSet::new();
    let mut names = BTreeSet::new();
    for (name, spec) in specs {
        names.insert(name.as_str());
        for (field, expr) in &spec.fields {
            let expr = TypeExpr::parse(expr);
            let key = format!("{name}.{field}");
            let met = [
                (expr.nullable, "non-null", seen.non_null.contains(&key)),
                (expr.array, "non-empty", seen.non_empty.contains(&key)),
            ];
            if !met.iter().any(|(needed, _, _)| *needed) {
                continue;
            }
            listed.insert(key.clone());
            let unmet: Vec<_> = met
                .iter()
                .filter(|(needed, _, met)| *needed && !met)
                .map(|(_, what, _)| *what)
                .collect();
            match (contract.uncovered.contains_key(&key), unmet.is_empty()) {
                (false, false) => {
                    problems.push(format!("{key} is never {}: seed it", unmet.join(" or ")));
                }
                (true, true) => problems.push(format!("{key} is covered: drop it from uncovered")),
                _ => {}
            }
        }
    }
    // Only the entries of the types under check.
    for key in contract.uncovered.keys() {
        let of_these = key
            .split('.')
            .next()
            .is_some_and(|name| names.contains(name));
        if of_these && !listed.contains(key) {
            problems.push(format!("uncovered {key} is not a nullable or array field"));
        }
    }
    problems
}

/// Whether `value` is a `YYYY-MM-DD` string.
fn is_date(value: &Value) -> bool {
    value.as_str().is_some_and(|s| {
        s.len() == 10
            && s.bytes().enumerate().all(|(n, b)| match n {
                4 | 7 => b == b'-',
                _ => b.is_ascii_digit(),
            })
    })
}

/// Whether `value` is the kind of JSON value `sample` is.
fn same_kind(sample: &Value, value: &Value) -> bool {
    std::mem::discriminant(sample) == std::mem::discriminant(value)
}

/// Whether `value` is a variant of the externally tagged enum the `samples`
/// (by variant name) show: a unit variant is its name, any other an object
/// with one key, its name, whose value is of the sample's JSON kind.
fn is_variant(samples: &BTreeMap<String, Value>, value: &Value) -> bool {
    match value {
        Value::String(name) => samples.get(name) == Some(value),
        Value::Object(map) if map.len() == 1 => map.iter().all(|(name, payload)| {
            samples
                .get(name)
                .and_then(|sample| sample.get(name))
                .is_some_and(|sample| same_kind(sample, payload))
        }),
        _ => false,
    }
}

/// The non-object type names of the grammar: the primitives, the `enums` and
/// the two SDK enums. `None` if `name` is none of them. `void` and `null` are
/// both JSON `null`; `void` is what a command without a result returns.
fn primitive_matches(contract: &Contract, name: &str, value: &Value) -> Option<bool> {
    match name {
        "string" => Some(value.is_string()),
        "number" => Some(value.is_number()),
        "boolean" => Some(value.is_boolean()),
        "date" => Some(is_date(value)),
        "void" | "null" => Some(value.is_null()),
        "FieldValue" => Some(is_variant(&contract.field_values, value)),
        "FieldKind" => Some(is_variant(&contract.field_kinds, value)),
        _ => contract.enums.get(name).map(|values| {
            value
                .as_str()
                .is_some_and(|v| values.iter().any(|e| e == v))
        }),
    }
}

/// Checks `value` against the type expression `spec`, appending a message to
/// `errors` for every mismatch. See the module docs for the grammar.
pub fn check_result(
    contract: &Contract,
    spec: &str,
    value: &Value,
    at: &str,
    seen: &mut Seen,
    errors: &mut Vec<String>,
) {
    let expr = TypeExpr::parse(spec);
    let names = expr.names.join("|");
    if value.is_null() && (expr.nullable || matches!(names.as_str(), "void" | "null")) {
        return;
    }
    if !expr.array {
        return check_one(contract, &names, value, at, seen, errors);
    }
    match value.as_array() {
        Some(items) => {
            for (n, item) in items.iter().enumerate() {
                check_one(contract, &names, item, &format!("{at}[{n}]"), seen, errors);
            }
        }
        None => errors.push(format!("{at}: expected an array of {names}, got {value}")),
    }
}

/// Checks that `value` is a primitive or an object of exactly one of the
/// types `alternatives` (`A|B`), and checks the object's fields.
fn check_one(
    contract: &Contract,
    alternatives: &str,
    value: &Value,
    at: &str,
    seen: &mut Seen,
    errors: &mut Vec<String>,
) {
    if alternatives
        .split('|')
        .any(|name| primitive_matches(contract, name, value) == Some(true))
    {
        return;
    }
    let Some(object) = value.as_object() else {
        errors.push(format!("{at}: expected {alternatives}, got {value}"));
        return;
    };
    let keys: BTreeSet<String> = object.keys().cloned().collect();
    let matching = alternatives.split('|').find_map(|name| {
        let spec = contract.spec(name)?;
        let tagged = spec
            .tag
            .as_ref()
            .is_none_or(|(field, tag)| object.get(field).and_then(Value::as_str) == Some(tag));
        (spec.keys() == keys && tagged).then_some((name, spec))
    });
    let Some((name, spec)) = matching else {
        errors.push(format!("{at}: keys {keys:?} match none of {alternatives}"));
        return;
    };
    seen.types.insert(name.to_string());
    for (field, field_spec) in &spec.fields {
        let child = &object[field];
        let expr = TypeExpr::parse(field_spec);
        let key = format!("{name}.{field}");
        if expr.nullable && !child.is_null() {
            seen.non_null.insert(key.clone());
        }
        if expr.array && child.as_array().is_some_and(|items| !items.is_empty()) {
            seen.non_empty.insert(key);
        }
        check_result(
            contract,
            field_spec,
            child,
            &format!("{at}.{field}"),
            seen,
            errors,
        );
    }
}
