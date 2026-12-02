//! Runs `slash_cases.json`, the cases the TypeScript demo twin shares,
//! against `diurna_core::slash::{table, resolve}`.

use std::collections::HashSet;

use diurna_core::slash::{resolve, table, DropReason, PluginKeywords, Resolved, Target, TypeInfo};
use serde::Deserialize;

const CASES: &str = include_str!("slash_cases.json");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    /// Free text for the reader of the file; not checked.
    #[serde(rename = "description")]
    _description: String,
    tables: Vec<Group>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Group {
    name: String,
    types: Vec<Type>,
    plugins: Vec<Plugin>,
    entries: Vec<ExpectedEntry>,
    dropped_keywords: Vec<ExpectedDrop>,
    lines: Vec<Line>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Type {
    id: String,
    label: String,
    plugin: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plugin {
    plugin: String,
    keywords: Vec<String>,
    parse: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpectedEntry {
    name: String,
    aliases: Vec<String>,
    keywords: Vec<String>,
    type_id: Option<String>,
    label: String,
    parse: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpectedDrop {
    plugin: String,
    word: String,
    reason: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Line {
    line: String,
    expected: Expected,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Expected {
    // A struct variant, not a unit one: serde does not reject unknown fields of a unit variant.
    Plain {},
    Command { name: String, rest: String },
    Unknown { name: String, warning: String },
}

#[test]
fn slash_cases_json_matches() {
    let file: File = serde_json::from_str(CASES).expect("slash_cases.json parses");
    assert!(!file.tables.is_empty());

    let mut names = HashSet::new();
    for group in file.tables {
        let gname = &group.name;
        assert!(names.insert(gname.clone()), "duplicate table {gname}");
        assert!(!group.lines.is_empty(), "{gname}: no lines");

        let types: Vec<TypeInfo<'_>> = group
            .types
            .iter()
            .map(|t| TypeInfo {
                id: &t.id,
                label: &t.label,
                plugin: &t.plugin,
            })
            .collect();
        let words: Vec<Vec<&str>> = group
            .plugins
            .iter()
            .map(|p| p.keywords.iter().map(String::as_str).collect())
            .collect();
        let keywords: Vec<PluginKeywords<'_>> = group
            .plugins
            .iter()
            .zip(&words)
            .map(|(p, words)| PluginKeywords {
                plugin: &p.plugin,
                keywords: words,
                parse: p.parse,
            })
            .collect();
        let got = table(&types, &keywords);

        assert_eq!(
            got.entries.len(),
            group.entries.len(),
            "{gname}: entries {:?}",
            got.entries.iter().map(|e| &e.name).collect::<Vec<_>>()
        );
        for (have, want) in got.entries.iter().zip(&group.entries) {
            let n = &want.name;
            assert_eq!(&have.name, n, "{gname}: name");
            assert_eq!(have.aliases, want.aliases, "{gname}: aliases of {n}");
            assert_eq!(have.keywords, want.keywords, "{gname}: keywords of {n}");
            assert_eq!(have.label, want.label, "{gname}: label of {n}");
            assert_eq!(have.parse, want.parse, "{gname}: parse of {n}");
            let type_id = match &have.target {
                Target::Type { type_id, .. } => Some(type_id.clone()),
                Target::Todo => None,
            };
            assert_eq!(type_id, want.type_id, "{gname}: type of {n}");
        }

        let drops: Vec<(String, String, String)> = got
            .dropped_keywords
            .iter()
            .map(|d| {
                let reason = match d.reason {
                    DropReason::Reserved => "reserved",
                    DropReason::Contested => "contested",
                    DropReason::NoType => "no_type",
                };
                (d.plugin.clone(), d.word.clone(), reason.to_owned())
            })
            .collect();
        let want_drops: Vec<(String, String, String)> = group
            .dropped_keywords
            .iter()
            .map(|d| (d.plugin.clone(), d.word.clone(), d.reason.clone()))
            .collect();
        assert_eq!(drops, want_drops, "{gname}: dropped keywords");

        for case in &group.lines {
            let line = &case.line;
            match (resolve(&got, line), &case.expected) {
                (Resolved::Plain, Expected::Plain {}) => {}
                (Resolved::Command { entry, rest }, Expected::Command { name, rest: want }) => {
                    assert_eq!(&entry.name, name, "{gname}: {line:?}");
                    assert_eq!(rest, want, "{gname}: rest of {line:?}");
                }
                (
                    Resolved::Unknown { name, warning },
                    Expected::Unknown {
                        name: want_name,
                        warning: want_warning,
                    },
                ) => {
                    assert_eq!(&name, want_name, "{gname}: name of {line:?}");
                    assert_eq!(&warning, want_warning, "{gname}: warning of {line:?}");
                }
                (have, want) => panic!(
                    "{gname}: {line:?} resolved to {have:?}, expected {}",
                    match want {
                        Expected::Plain {} => "plain",
                        Expected::Command { .. } => "a command",
                        Expected::Unknown { .. } => "unknown",
                    }
                ),
            }
        }
    }
}
