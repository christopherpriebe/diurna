//! Runs `quick_cases.json`, the cases the TypeScript demo reader shares,
//! against `diurna_core::quick::parse_argument` (the first reading).

use std::collections::{HashMap, HashSet};

use diurna_core::quick::{parse_argument, QuickContext, QuickType};
use diurna_core::{Date, Minutes, Rule};
use serde::Deserialize;

const CASES: &str = include_str!("quick_cases.json");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    /// Free text for the reader of the file; not checked.
    #[serde(rename = "description")]
    _description: String,
    context: Context,
    types: HashMap<String, Type>,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Context {
    today: Date,
    now_min: Minutes,
    selected: Date,
    presets: Vec<String>,
    commands: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Type {
    type_id: String,
    label: String,
    default_minutes: Minutes,
    night: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    name: String,
    /// Free text for the reader of the file; not checked.
    #[serde(rename = "note")]
    _note: Option<String>,
    #[serde(rename = "type")]
    ty: String,
    line: String,
    now_min: Option<Minutes>,
    commands: Option<Vec<String>>,
    expected: Expected,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Expected {
    type_id: String,
    title: String,
    date: Date,
    start: Minutes,
    dur: Minutes,
    recur: Option<Rule>,
    /// Absent means no end date.
    #[serde(default)]
    until: Option<Date>,
    preset: Option<String>,
    open: bool,
    warnings: Vec<String>,
    /// Absent means not checked.
    #[serde(default)]
    timed: Option<bool>,
    /// The title words as typed. Absent means not checked.
    #[serde(default)]
    words: Option<Vec<String>>,
}

#[test]
fn quick_cases_json_matches() {
    let file: File = serde_json::from_str(CASES).expect("quick_cases.json parses");
    assert!(file.cases.len() > 50);

    let presets: Vec<&str> = file.context.presets.iter().map(String::as_str).collect();
    let mut names = HashSet::new();
    for case in &file.cases {
        let name = &case.name;
        assert!(names.insert(name.clone()), "duplicate case {name}");

        let t = file.types.get(&case.ty).expect("a known type");
        let ty = QuickType::new(&t.type_id, &t.label, t.default_minutes, t.night);
        let commands = case.commands.as_ref().unwrap_or(&file.context.commands);
        let commands: Vec<&str> = commands.iter().map(String::as_str).collect();
        let ctx = QuickContext {
            today: file.context.today,
            now_min: case.now_min.unwrap_or(file.context.now_min),
            selected_date: file.context.selected,
            presets: &presets,
            ty: &ty,
            commands: &commands,
        };

        let got = parse_argument(&case.line, &ctx)
            .into_iter()
            .next()
            .expect("a reading");
        let want = &case.expected;
        assert_eq!(got.type_id, want.type_id, "type of {name}");
        assert_eq!(got.title, want.title, "title of {name}");
        assert_eq!(got.date, want.date, "date of {name}");
        assert_eq!(got.start, want.start, "start of {name}");
        assert_eq!(got.dur, want.dur, "dur of {name}");
        assert_eq!(got.recur, want.recur, "recur of {name}");
        assert_eq!(got.until, want.until, "until of {name}");
        assert_eq!(got.preset, want.preset, "preset of {name}");
        assert_eq!(got.open, want.open, "open of {name}");
        assert_eq!(got.warnings, want.warnings, "warnings of {name}");
        if let Some(timed) = want.timed {
            assert_eq!(got.timed, timed, "timed of {name}");
        }
        if let Some(words) = &want.words {
            assert_eq!(&got.words, words, "words of {name}");
        }
    }
}
