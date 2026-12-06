//! The shared fixture `contract.json`, parsed.
//!
//! `commands`: `method` (the UI's `Api` method), `command`, `args` (the exact
//! argument object; absent for no-argument commands, and carrying every field
//! of the input objects) and `result`, the type of the result. Every command
//! has one.
//!
//! `builtin_ids`: the ids of the built-in plugins and types, which the UI
//! keeps its own copies of (`CORE_PLUGIN_ID`, `EVENT_TYPE_ID`, `BLOCK_TYPE_ID`).
//! Rust checks them against `diurna_core::builtin`, the UI against its
//! constants.
//!
//! `types`: the DTOs of the results. Each has the exact `fields` (serialised
//! key name to type expression; every field is typed here, and nowhere else)
//! and optionally a `tag` (`[field, value]`) that tells apart variants with
//! equal fields; the tag field is not in `fields`. The grammar of the type
//! expressions is described in `result_check`.
//!
//! `unseen`: DTOs no command of the fixture can return (they need a failing
//! plugin), in the same shape as `types`.
//!
//! `enums`: the values of each string union of the UI's types, which the type
//! expressions may name. `enum_uses` says why an enum is not named by any
//! field.
//!
//! `uncovered`: `Type.field` of a nullable or array field that the harness
//! cannot make non-null or non-empty, with the reason.
//!
//! `field_values` and `field_kinds`: one sample per variant of the SDK's
//! `FieldValue` and `FieldKind` (externally tagged serde enums), keyed by the
//! variant's serde name.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Value};

/// The shared fixture, as the UI test reads it.
const CONTRACT: &str = include_str!("../../../../ui/src/lib/api/contract.json");

/// One command of the fixture.
pub struct Entry {
    pub command: String,
    pub args: Value,
    pub result: Option<String>,
}

/// One result type of the fixture.
pub struct TypeSpec {
    /// Serialised field name to type expression, in the fixture's order. The
    /// tag field is not among them.
    pub fields: BTreeMap<String, String>,
    pub tag: Option<(String, String)>,
}

impl TypeSpec {
    /// The names of all keys of an object of this type, the tag's included.
    pub fn keys(&self) -> BTreeSet<String> {
        self.fields
            .keys()
            .cloned()
            .chain(self.tag.iter().map(|(field, _)| field.clone()))
            .collect()
    }
}

/// The parsed fixture.
pub struct Contract {
    /// The built-in ids by role (`core_plugin`, `event_type`, ...).
    pub builtin_ids: BTreeMap<String, String>,
    /// DTOs no command of the fixture can return (they need a failing
    /// plugin), by name.
    pub unseen: BTreeMap<String, TypeSpec>,
    pub types: BTreeMap<String, TypeSpec>,
    pub entries: Vec<Entry>,
    /// The values of each string union, in declaration order.
    pub enums: BTreeMap<String, Vec<String>>,
    /// Why an enum is named by no field of any type, by enum name.
    pub enum_uses: BTreeMap<String, String>,
    /// `Type.field` of the nullable or array fields the harness cannot fill,
    /// with the reason.
    pub uncovered: BTreeMap<String, String>,
    /// One sample per `FieldValue` variant.
    pub field_values: BTreeMap<String, Value>,
    /// One sample per `FieldKind` variant.
    pub field_kinds: BTreeMap<String, Value>,
}

impl Contract {
    /// The spec of the type `name`, seen or unseen.
    pub fn spec(&self, name: &str) -> Option<&TypeSpec> {
        self.types.get(name).or_else(|| self.unseen.get(name))
    }

    /// Every type, seen or unseen, with its name.
    pub fn all_types(&self) -> impl Iterator<Item = (&String, &TypeSpec)> {
        self.types.iter().chain(self.unseen.iter())
    }
}

fn string_list(v: &Value) -> Vec<String> {
    v.as_array()
        .expect("an array of strings")
        .iter()
        .map(|k| k.as_str().expect("a string").to_string())
        .collect()
}

/// The map from field name to type expression in `fields`.
fn type_map(fields: &Value) -> BTreeMap<String, String> {
    fields
        .as_object()
        .expect("fields is an object")
        .iter()
        .map(|(k, v)| {
            (
                k.clone(),
                v.as_str().expect("a type expression").to_string(),
            )
        })
        .collect()
}

/// A type of the fixture's `types` or `unseen` section.
fn type_spec(t: &Value) -> TypeSpec {
    let tag = t.get("tag").map(|tag| {
        let tag = tag.as_array().expect("tag is [field, value]");
        let part = |n: usize| tag[n].as_str().expect("tag part").to_string();
        (part(0), part(1))
    });
    TypeSpec {
        fields: type_map(&t["fields"]),
        tag,
    }
}

/// The string values of the object `key` of the fixture, by name.
fn reasons(fixture: &Value, key: &str) -> BTreeMap<String, String> {
    section(fixture, key)
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().expect("a string").to_string()))
        .collect()
}

/// The members of the object `key` of the fixture.
fn section(fixture: &Value, key: &str) -> serde_json::Map<String, Value> {
    fixture[key]
        .as_object()
        .unwrap_or_else(|| panic!("contract.json has {key}"))
        .clone()
}

/// Parses the fixture. Absent `args` become `{}`, which is what the JS side
/// sends for a call without arguments.
pub fn contract() -> Contract {
    let fixture: Value = serde_json::from_str(CONTRACT).expect("contract.json is valid JSON");
    let specs = |key: &str| {
        section(&fixture, key)
            .iter()
            .map(|(name, t)| (name.clone(), type_spec(t)))
            .collect::<BTreeMap<_, _>>()
    };
    let entries = fixture["commands"]
        .as_array()
        .expect("contract.json has a commands array")
        .iter()
        .map(|e| Entry {
            command: e["command"].as_str().expect("command name").to_string(),
            args: e.get("args").cloned().unwrap_or_else(|| json!({})),
            result: e
                .get("result")
                .map(|r| r.as_str().expect("result").to_string()),
        })
        .collect();
    let enums = section(&fixture, "enums")
        .iter()
        .map(|(k, v)| (k.clone(), string_list(v)))
        .collect();
    Contract {
        builtin_ids: reasons(&fixture, "builtin_ids"),
        unseen: specs("unseen"),
        types: specs("types"),
        entries,
        enums,
        enum_uses: reasons(&fixture, "enum_uses"),
        uncovered: reasons(&fixture, "uncovered"),
        field_values: section(&fixture, "field_values").into_iter().collect(),
        field_kinds: section(&fixture, "field_kinds").into_iter().collect(),
    }
}
