//! Runs `sleep_parse_cases.json`, the cases the TypeScript demo shares, against
//! the `parse` hook of the sleep plugin. Each line goes through the core's
//! reader first (`diurna_core::quick::parse_argument` for the night type), as
//! the host does, and the plugin then reads what the core made of it.

use std::collections::HashSet;

use diurna_builtin::sleep::{Sleep, NIGHT_TYPE_ID};
use diurna_core::quick::{parse_argument, QuickContext, QuickType};
use diurna_sdk::prelude::*;
use serde::Deserialize;

const CASES: &str = include_str!("sleep_parse_cases.json");

#[derive(Deserialize)]
struct File {
    today: Date,
    now_min: Minutes,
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
    #[serde(default)]
    settings: Settings,
    expected: Option<Expected>,
}

/// The sleep settings a case sets, in minutes; unset ones are left out.
#[derive(Deserialize, Default)]
struct Settings {
    bedtime: Option<Minutes>,
    weekend_bedtime: Option<Minutes>,
    target: Option<Minutes>,
}

#[derive(Deserialize)]
struct Expected {
    title: String,
    date: Date,
    start: Minutes,
    dur: Minutes,
    summary: String,
}

/// The settings as the host passes them: only the ones set.
fn fields(settings: &Settings) -> Vec<Field> {
    let mut out = Vec::new();
    if let Some(minutes) = settings.bedtime {
        out.push(Field::new("bedtime", FieldValue::Time(minutes)));
    }
    if let Some(minutes) = settings.weekend_bedtime {
        out.push(Field::new("weekend-bedtime", FieldValue::Time(minutes)));
    }
    if let Some(minutes) = settings.target {
        let seconds = u32::try_from(minutes * 60).expect("a small target");
        out.push(Field::new("target", FieldValue::Duration(seconds)));
    }
    out
}

#[test]
fn sleep_parse_cases_json_matches() {
    let file: File = serde_json::from_str(CASES).expect("sleep_parse_cases.json parses");
    assert!(file.cases.len() > 15);

    let night = QuickType::new(NIGHT_TYPE_ID, "Sleep", 480, true);
    let ctx = QuickContext {
        today: file.today,
        now_min: file.now_min,
        selected_date: file.today,
        presets: &[],
        ty: &night,
        commands: &[],
    };
    let mut names = HashSet::new();
    for case in &file.cases {
        let name = &case.name;
        assert!(names.insert(name.clone()), "duplicate case {name}");

        let argument = case
            .line
            .split_once(char::is_whitespace)
            .map_or("", |(_, rest)| rest.trim_start());
        let reading = parse_argument(argument, &ctx)
            .into_iter()
            .next()
            .expect("a reading");
        let planned = reading
            .timed
            .then(|| Span::from_duration(reading.start, reading.dur));
        let input = ParseInput {
            text: case.line.clone(),
            today: file.today,
            now: file.now_min,
            selected: file.today,
            core: CoreReading {
                date: reading.date,
                planned,
                words: reading.words,
            },
            settings: fields(&case.settings),
        };

        let got = Sleep::parse(&input);
        let Some(want) = &case.expected else {
            assert!(got.is_empty(), "no reading for {name}, got {got:?}");
            continue;
        };
        assert_eq!(got.len(), 1, "readings of {name}");
        let got = &got[0];
        assert_eq!(got.type_id, NIGHT_TYPE_ID, "type of {name}");
        assert_eq!(got.title, want.title, "title of {name}");
        assert_eq!(got.date, want.date, "date of {name}");
        assert_eq!(
            got.planned,
            Some(Span::from_duration(want.start, want.dur)),
            "span of {name}"
        );
        assert_eq!(got.summary, want.summary, "summary of {name}");
        assert!(got.plan.is_empty(), "plan of {name}");
        assert!(got.score > 0.5, "score of {name} beats the core's");
    }
}
