use std::sync::LazyLock;

use super::*;

fn d(s: &str) -> Date {
    Date::parse(s).unwrap()
}

static EVENT: LazyLock<QuickType> = LazyLock::new(QuickType::event);
static BLOCK: LazyLock<QuickType> = LazyLock::new(QuickType::block);
/// A night type, as the app builds it from a background-layer manifest entry.
static NIGHT: LazyLock<QuickType> =
    LazyLock::new(|| QuickType::new("core-sleep/night", "Sleep", 480, true));

/// Wednesday 2025-03-05, 10:20, viewing Friday 2025-03-07, reading an event.
fn ctx<'a>(presets: &'a [&'a str]) -> QuickContext<'a> {
    ctx_for(&EVENT, presets)
}

/// Like [`ctx`], reading `ty`.
fn ctx_for<'a>(ty: &'a QuickType, presets: &'a [&'a str]) -> QuickContext<'a> {
    QuickContext {
        today: d("2025-03-05"),
        now_min: 10 * 60 + 20,
        selected_date: d("2025-03-07"),
        presets,
        ty,
        commands: &[],
    }
}

fn q(input: &str) -> QuickParse {
    parse(input, &ctx(&[])).unwrap()
}

/// The first reading of `input` read as `ty`.
fn qt(ty: &QuickType, input: &str) -> QuickParse {
    parse(input, &ctx_for(ty, &[])).unwrap()
}

/// All readings of `input` read as `ty`.
fn readings_for(ty: &QuickType, input: &str) -> Vec<QuickParse> {
    parse_readings(input, &ctx_for(ty, &[]))
}

/// All readings of `input` with no presets.
fn readings(input: &str) -> Vec<QuickParse> {
    parse_readings(input, &ctx(&[]))
}

/// The start of every reading of `input`, in order.
fn starts(input: &str) -> Vec<Minutes> {
    readings(input).iter().map(|r| r.start).collect()
}

fn titles(input: &str, c: &QuickContext<'_>) -> Vec<String> {
    parse_readings(input, c)
        .into_iter()
        .map(|r| r.title)
        .collect()
}

const H: Minutes = 60;

#[test]
fn quick_time_formats() {
    assert_eq!(parse_time("6pm", None), Some(18 * H));
    assert_eq!(parse_time("6p", None), Some(18 * H));
    assert_eq!(parse_time("6a", None), Some(6 * H));
    assert_eq!(parse_time("12am", None), Some(0));
    assert_eq!(parse_time("12pm", None), Some(12 * H));
    assert_eq!(parse_time("12:30pm", None), Some(12 * H + 30));
    assert_eq!(parse_time("11:30pm", None), Some(23 * H + 30));
    assert_eq!(parse_time("18:30", None), Some(18 * H + 30));
    assert_eq!(parse_time("0:05", None), Some(5));
    assert_eq!(parse_time("23:59", None), Some(23 * H + 59));
}

#[test]
fn quick_time_rejects_invalid() {
    assert_eq!(parse_time("9", None), None, "bare number is not a time");
    assert_eq!(parse_time("13pm", None), None);
    assert_eq!(parse_time("0am", None), None);
    assert_eq!(parse_time("9:75", None), None);
    assert_eq!(parse_time("24:00", None), None);
    assert_eq!(parse_time("9:5", None), None);
    assert_eq!(parse_time("9:005", None), None);
    assert_eq!(parse_time("123pm", None), None);
    assert_eq!(parse_time("pm", None), None);
    assert_eq!(parse_time("", None), None);
    assert_eq!(parse_time("9 pm", None), None);
    assert_eq!(parse_time("٣pm", None), None, "non-ASCII digits");
}

#[test]
fn quick_time_inherits_meridiem() {
    assert_eq!(parse_time("9", Some(Meridiem::Pm)), Some(21 * H));
    assert_eq!(parse_time("12", Some(Meridiem::Am)), Some(0));
    assert_eq!(parse_time("13", Some(Meridiem::Pm)), None);
}

#[test]
fn quick_range_inherits_from_end() {
    assert_eq!(parse_range("9-11am"), Some((9 * H, 11 * H)));
    assert_eq!(parse_range("5-9pm"), Some((17 * H, 21 * H)));
    assert_eq!(parse_range("9am-5pm"), Some((9 * H, 17 * H)));
    assert_eq!(parse_range("9:00-17:00"), Some((9 * H, 17 * H)));
    assert_eq!(parse_range("9:00-5pm"), Some((9 * H, 17 * H)));
}

#[test]
fn quick_range_flips_inherited_pm_when_start_would_follow_end() {
    // 11pm would come after 1pm, so the start is read as am.
    assert_eq!(parse_range("11-1pm"), Some((11 * H, 13 * H)));
    // An explicit start is never flipped.
    assert_eq!(parse_range("11pm-1am"), Some((23 * H, H)));
    assert_eq!(parse_range("10:00-9am"), Some((10 * H, 9 * H)));
}

#[test]
fn quick_range_rejects_invalid() {
    assert_eq!(parse_range("9-11"), None, "end needs am/pm or a colon");
    assert_eq!(parse_range("9-13pm"), None);
    assert_eq!(parse_range("-11am"), None);
    assert_eq!(parse_range("9-"), None);
    assert_eq!(parse_range("9-10-11am"), None);
    assert_eq!(parse_range("14-11am"), None);
    assert_eq!(parse_range("9am"), None);
}

#[test]
fn quick_duration_formats() {
    assert_eq!(parse_dur("1h"), Some(60));
    assert_eq!(parse_dur("1.5h"), Some(90));
    assert_eq!(parse_dur("0.5hr"), Some(30));
    assert_eq!(parse_dur("2hrs"), Some(120));
    assert_eq!(parse_dur("2hour"), Some(120));
    assert_eq!(parse_dur("2hours"), Some(120));
    assert_eq!(parse_dur("90m"), Some(90));
    assert_eq!(parse_dur("45min"), Some(45));
    assert_eq!(parse_dur("45mins"), Some(45));
    assert_eq!(parse_dur("1h30m"), Some(90));
    assert_eq!(parse_dur("1hr30min"), Some(90));
    assert_eq!(parse_dur("0m"), Some(0));
    assert_eq!(parse_dur("0.01h"), Some(1), "rounded to whole minutes");
}

#[test]
fn quick_duration_rejects_invalid() {
    for bad in [
        "",
        "h",
        "m",
        "1",
        "1.h",
        ".5h",
        "1h30",
        "30m1h",
        "1x",
        "1hx",
        "1minute",
        "1.5m",
        "1 h",
        "99999999999999h",
    ] {
        assert_eq!(parse_dur(bad), None, "{bad:?}");
    }
}

#[test]
fn quick_duration_over_a_day_is_not_a_length() {
    // `parse_dur` is shared with the task line, which has its own bounds.
    assert_eq!(parse_dur("25h"), Some(1500));
    assert_eq!(parse_item_dur("24h"), Some(1440));
    assert_eq!(parse_item_dur("1440m"), Some(1440));
    assert_eq!(parse_item_dur("1441m"), None);
    assert_eq!(parse_item_dur("25h"), None);
    // On a line the token stays in the title and the default length applies.
    let r = q("run 25h");
    assert_eq!((r.title.as_str(), r.dur), ("Run 25h", 60));
    assert_eq!(q("run 24h").dur, 1440);
    assert_eq!(typed_duration("/sleep 30h"), None);
}

#[test]
fn quick_typed_duration_is_the_last_length_not_the_first_or_the_longest() {
    assert_eq!(typed_duration("/sleep 6h 7h"), Some(420));
    assert_eq!(typed_duration("/sleep 1h 30m"), Some(30));
}

#[test]
fn quick_examples_from_prototype_placeholder() {
    let r = q("gym tue 6pm 1h");
    assert_eq!(r.type_id, "core/event");
    assert_eq!(r.title, "Gym");
    assert_eq!(r.date, d("2025-03-11"));
    assert_eq!((r.start, r.dur), (18 * H, 60));
    assert_eq!((r.recur, r.preset), (None, None));

    let r = qt(&BLOCK, "essay 9-11am");
    assert_eq!(r.type_id, "core/block");
    assert_eq!(r.title, "Essay");
    assert_eq!(r.date, d("2025-03-07"), "selected date");
    assert_eq!((r.start, r.dur), (9 * H, 120));

    let r = qt(&NIGHT, "11:30pm 7am daily");
    assert_eq!(r.type_id, "core-sleep/night");
    assert_eq!(r.title, "Sleep");
    assert_eq!((r.start, r.dur), (23 * H + 30, 450));
    assert_eq!(r.recur, Some(Rule::Daily));
}

#[test]
fn quick_blank_input_has_no_reading() {
    assert_eq!(parse("", &ctx(&[])), None);
    assert_eq!(parse(" \t\n ", &ctx(&[])), None);
    assert!(readings("  ").is_empty());
}

#[test]
fn quick_plain_text_is_always_an_event() {
    // Words that used to be kind words are title words now.
    for (line, title) in [
        ("sleep 11pm 7am", "Sleep"),
        ("task write", "Task write"),
        ("BLOCK write", "BLOCK write"),
        ("event write", "Event write"),
        ("write block", "Write block"),
    ] {
        let r = q(line);
        assert_eq!(r.type_id, "core/event", "{line}");
        assert_eq!(r.title, title, "{line}");
        assert!(!r.open, "{line}");
    }
    let r = q("sleep 11pm 7am");
    assert_eq!(
        (r.start, r.dur),
        (23 * H, 480),
        "an event of the typed span"
    );

    // No alternative reads a leading word as a type or as a title.
    assert_eq!(readings("event planning").len(), 1);
    assert_eq!(readings("sleep 3pm").len(), 1);
    assert_eq!(titles("event", &ctx(&[])), ["Event"]);
    for r in readings("task essay 2") {
        assert_eq!(r.type_id, "core/event");
    }
}

#[test]
fn quick_type_defaults_come_from_quick_type() {
    let long = QuickType::new("sample/run", "Run", 45, false);
    let r = qt(&long, "6pm");
    assert_eq!(r.type_id, "sample/run");
    assert_eq!(r.title, "Run", "no words: the label");
    assert_eq!((r.start, r.dur), (18 * H, 45));
    assert_eq!(qt(&long, "easy 6pm 20m").dur, 20, "a typed length wins");
    assert_eq!(qt(&long, "easy 6pm 7pm").dur, 60, "so does a typed end");
    assert_eq!(qt(&long, "easy").title, "Easy");
    assert_eq!(qt(&long, "easy").start, 9 * H, "not a night: 09:00");

    assert_eq!(q("6pm").title, "Event");
    assert_eq!(qt(&BLOCK, "6pm").title, "Task block");
    assert_eq!(qt(&BLOCK, "6pm").type_id, "core/block");
    assert_eq!(qt(&NIGHT, "10pm").title, "Sleep");

    // The built-in constructors match the module's constants.
    let (event, block) = (QuickType::event(), QuickType::block());
    assert_eq!(
        (event.type_id.as_str(), event.default_minutes),
        (EVENT_TYPE_ID, 60)
    );
    assert_eq!(
        (block.type_id.as_str(), block.default_minutes),
        (BLOCK_TYPE_ID, 90)
    );
}

#[test]
fn quick_title_is_capitalised_and_keeps_word_case() {
    assert_eq!(q("review PR queue").title, "Review PR queue");
    assert_eq!(q("élan vital").title, "Élan vital");
    assert_eq!(q("gym, 6pm").title, "Gym,");
}

#[test]
fn quick_defaults_for_durations() {
    assert_eq!(q("a 3pm").dur, 60);
    assert_eq!(qt(&BLOCK, "a 3pm").dur, 90);
    assert_eq!(qt(&NIGHT, "10pm").dur, 480);
    assert_eq!(q("a 3pm 25m").dur, 25);
}

#[test]
fn quick_default_start_on_selected_date_is_nine() {
    assert_eq!(q("standup").start, 9 * H);
    assert_eq!(qt(&NIGHT, "x").start, NIGHT_DEFAULT_START);
    assert_eq!(qt(&NIGHT, "x").date, d("2025-03-07"));
}

#[test]
fn quick_default_start_today_is_next_full_hour() {
    let r = q("lunch today");
    assert_eq!(r.date, d("2025-03-05"));
    assert_eq!(r.start, 11 * H, "10:20 rounds up to 11:00");

    let mut c = ctx(&[]);
    c.now_min = 10 * H;
    assert_eq!(parse("x today", &c).unwrap().start, 10 * H, "on the hour");
    c.now_min = 23 * H + 40;
    assert_eq!(parse("x today", &c).unwrap().start, 23 * H, "capped");
    c.now_min = 0;
    assert_eq!(parse("x today", &c).unwrap().start, 0);
    c.selected_date = c.today;
    assert_eq!(parse("x", &c).unwrap().start, 0, "selected date is today");
    let night = ctx_for(&NIGHT, &[]);
    assert_eq!(parse("x today", &night).unwrap().start, 23 * H);
}

#[test]
fn quick_end_before_start_wraps_a_day() {
    let r = q("watch 11pm-1am");
    assert_eq!((r.start, r.dur), (23 * H, 120));
    assert_eq!(r.date, d("2025-03-07"), "stays on the start date");
    let r = q("x 9am 8am");
    assert_eq!(r.dur, 23 * H);
    let r = q("x 9am 9am");
    assert_eq!(r.dur, 1440, "zero length wraps to a full day");
}

#[test]
fn quick_second_time_overrides_duration() {
    assert_eq!(q("x 9am 1h 11am").dur, 120);
    assert_eq!(q("x 9am-10am 5h").dur, 60);
    assert_eq!(q("x 1h 9am").dur, 60, "single time keeps the duration");
}

#[test]
fn quick_separate_time_tokens() {
    let r = qt(&NIGHT, "11:30pm 7am");
    assert_eq!((r.start, r.dur), (23 * H + 30, 450));
    let r = q("x 9am to 11am");
    assert_eq!((r.start, r.dur), (9 * H, 120));
}

#[test]
fn quick_invalid_times_stay_in_the_title() {
    let r = q("meet 13pm");
    assert_eq!(r.title, "Meet 13pm");
    assert_eq!(r.start, 9 * H);
    let r = q("meet 9:75");
    assert_eq!(r.title, "Meet 9:75");
    assert_eq!(r.start, 9 * H);
}

#[test]
fn quick_duration_tokens_in_input() {
    assert_eq!(q("x 1.5h").dur, 90);
    assert_eq!(q("x 90m").dur, 90);
    assert_eq!(q("x 1h30m").dur, 90);
    assert_eq!(q("x 0m").dur, 0);
    assert_eq!(q("x 1h 30m").dur, 30, "the last duration wins");
}

#[test]
fn quick_filler_words_dropped_before_data_tokens() {
    for input in [
        "x at 6pm",
        "x from 6pm",
        "x to 6pm",
        "x for 6pm",
        "x on 6pm",
        "x until 6pm",
    ] {
        let r = q(input);
        assert_eq!(r.title, "X", "{input}");
        assert_eq!(r.start, 18 * H, "{input}");
    }
    let r = q("x on tue for 2h");
    assert_eq!(r.title, "X");
    assert_eq!(r.dur, 120);
    assert_eq!(r.date, d("2025-03-11"));
    let r = q("x AT 6pm,");
    assert_eq!((r.title.as_str(), r.start), ("X", 18 * H), "case and comma");
}

#[test]
fn quick_filler_words_kept_otherwise() {
    assert_eq!(q("talk to bob").title, "Talk to bob");
    assert_eq!(q("x at").title, "X at", "nothing follows");
    assert_eq!(q("x on 3/5").title, "X on", "M/D is not a data token");
    assert_eq!(q("x at 9").title, "X at 9", "bare number is not data");
    assert_eq!(q("x at daily").title, "X at");
}

#[test]
fn quick_today_and_tomorrow() {
    assert_eq!(q("x today").date, d("2025-03-05"));
    assert_eq!(q("x tomorrow").date, d("2025-03-06"));
    assert_eq!(q("x tmr").date, d("2025-03-06"));
    assert_eq!(q("x TMRW").date, d("2025-03-06"));
}

#[test]
fn quick_weekday_names_resolve_to_next_occurrence() {
    // today is Wednesday 2025-03-05
    let cases = [
        ("mon", "2025-03-10"),
        ("monday", "2025-03-10"),
        ("tue", "2025-03-11"),
        ("tues", "2025-03-11"),
        ("tuesday", "2025-03-11"),
        ("wed", "2025-03-05"),
        ("weds", "2025-03-05"),
        ("wednesday", "2025-03-05"),
        ("thu", "2025-03-06"),
        ("thur", "2025-03-06"),
        ("thurs", "2025-03-06"),
        ("thursday", "2025-03-06"),
        ("fri", "2025-03-07"),
        ("friday", "2025-03-07"),
        ("sat", "2025-03-08"),
        ("saturday", "2025-03-08"),
        ("sun", "2025-03-09"),
        ("sunday", "2025-03-09"),
    ];
    for (word, expected) in cases {
        let r = q(&format!("x {word}"));
        assert_eq!(r.date, d(expected), "{word}");
        assert_eq!(r.title, "X", "{word}");
    }
}

#[test]
fn quick_weekday_same_as_today_means_today() {
    let r = q("x wed");
    assert_eq!(r.date, d("2025-03-05"));
    assert_eq!(r.start, 11 * H, "today uses the next-hour default");
}

#[test]
fn quick_weekday_crosses_month_and_year() {
    let mut c = ctx(&[]);
    c.today = d("2025-12-31"); // Wednesday
    assert_eq!(parse("x tue", &c).unwrap().date, d("2026-01-06"));
    assert_eq!(parse("x tomorrow", &c).unwrap().date, d("2026-01-01"));
}

#[test]
fn quick_month_day_uses_todays_year() {
    assert_eq!(q("x 3/9").date, d("2025-03-09"));
    assert_eq!(q("x 12/25").date, d("2025-12-25"));
    assert_eq!(q("x 03/09").date, d("2025-03-09"));
    let mut c = ctx(&[]);
    c.today = d("2025-12-30");
    // No rollover to next year: the prototype uses the current year.
    assert_eq!(parse("x 1/2", &c).unwrap().date, d("2025-01-02"));
    c.today = d("2026-01-01");
    assert_eq!(parse("x 12/31", &c).unwrap().date, d("2026-12-31"));
}

#[test]
fn quick_month_day_invalid_stays_in_title() {
    assert_eq!(q("x 13/1").title, "X 13/1");
    assert_eq!(q("x 2/30").title, "X 2/30");
    assert_eq!(q("x 2/29").title, "X 2/29", "2025 is not a leap year");
    assert_eq!(q("x 1/2/3").title, "X 1/2/3");
    let mut c = ctx(&[]);
    c.today = d("2024-01-01");
    assert_eq!(parse("x 2/29", &c).unwrap().date, d("2024-02-29"));
}

#[test]
fn quick_iso_dates() {
    assert_eq!(q("x 2026-01-02").date, d("2026-01-02"));
    assert_eq!(q("x 2026-02-30").title, "X 2026-02-30", "not a real day");
    assert_eq!(q("x 2026-1-2").title, "X 2026-1-2");
}

#[test]
fn quick_recurrence_words() {
    assert_eq!(q("x daily").recur, Some(Rule::Daily));
    assert_eq!(q("x everyday").recur, Some(Rule::Daily));
    assert_eq!(q("x weekdays").recur, Some(Rule::Weekdays));
    assert_eq!(q("x weekday").recur, Some(Rule::Weekdays));
    assert_eq!(q("x weekly").recur, Some(Rule::Weekly));
    assert_eq!(q("x WEEKLY").recur, Some(Rule::Weekly));
    assert_eq!(q("x").recur, None);
    assert_eq!(q("x daily weekly").recur, Some(Rule::Weekly), "last wins");
    assert_eq!(q("x daily").title, "X");
}

#[test]
fn quick_plus_preset_matches_case_insensitively() {
    let c = ctx(&["Gym", "Commute"]);
    let r = parse("run +gym", &c).unwrap();
    assert_eq!(r.title, "Run");
    assert_eq!(r.preset.as_deref(), Some("Gym"), "name as in the context");
    let r = parse("run +COMMUTE, 7am", &c).unwrap();
    assert_eq!(r.preset.as_deref(), Some("Commute"));
    assert_eq!(r.title, "Run");
}

#[test]
fn quick_preset_lookup_prefers_the_exact_name_then_the_last_match() {
    // Legacy "Gym" next to a normalised "gym": the exact (lower-case) one wins.
    let c = ctx(&["Gym", "gym"]);
    assert_eq!(
        parse("run +gym", &c).unwrap().preset.as_deref(),
        Some("gym")
    );
    assert_eq!(parse("gym", &c).unwrap().preset.as_deref(), Some("gym"));
    // Without an exact match the last case-insensitive one wins.
    let c = ctx(&["GYM", "Gym"]);
    assert_eq!(
        parse("run +gym", &c).unwrap().preset.as_deref(),
        Some("Gym")
    );
}

#[test]
fn quick_unknown_plus_preset_is_a_title_word() {
    let r = parse("run +nope", &ctx(&["gym"])).unwrap();
    assert_eq!(r.title, "Run +nope");
    assert_eq!(r.preset, None);
    let r = parse("run +gym", &ctx(&[])).unwrap();
    assert_eq!(r.title, "Run +gym");
}

#[test]
fn quick_title_equal_to_preset_selects_it() {
    let c = ctx(&["Gym", "Deep work"]);
    let r = parse("gym tue 6pm", &c).unwrap();
    assert_eq!(r.title, "Gym");
    assert_eq!(r.preset.as_deref(), Some("Gym"));
    let r = parse("deep WORK", &c).unwrap();
    assert_eq!(r.title, "Deep WORK");
    assert_eq!(r.preset.as_deref(), Some("Deep work"));
    let r = parse("gym session", &c).unwrap();
    assert_eq!(r.preset, None);
    // A preset named like a former kind word now applies to plain text.
    let r = parse("event", &ctx(&["event"])).unwrap();
    assert_eq!(r.preset.as_deref(), Some("event"));
    let r = parse("6pm", &ctx(&["event"])).unwrap();
    assert_eq!(r.title, "Event");
    assert_eq!(r.preset, None, "default title does not match presets");
}

#[test]
fn quick_explicit_preset_beats_title_match() {
    let c = ctx(&["Gym", "Commute"]);
    let r = parse("gym +commute", &c).unwrap();
    assert_eq!(r.preset.as_deref(), Some("Commute"));
}

#[test]
fn quick_whole_line_combines_every_token_class() {
    let c = ctx_for(&BLOCK, &["Gym"]);
    let r = parse("Write report on fri 9-11am weekly +gym", &c).unwrap();
    assert_eq!(r.type_id, "core/block");
    assert_eq!(r.title, "Write report");
    assert_eq!(r.date, d("2025-03-07"));
    assert_eq!((r.start, r.dur), (9 * H, 120));
    assert_eq!(r.recur, Some(Rule::Weekly));
    assert_eq!(r.preset.as_deref(), Some("Gym"));
}

#[test]
fn quick_first_reading_is_the_prototype_reading() {
    let c = ctx(&[]);
    for input in ["event planning", "sleep 3", "task 9", "gym 7"] {
        assert_eq!(
            parse(input, &c),
            parse_readings(input, &c).into_iter().next()
        );
    }
    assert_eq!(q("event planning").title, "Event planning");
}

#[test]
fn quick_readings_no_alternatives_for_plain_input() {
    assert_eq!(readings("gym tue 6pm 1h").len(), 1);
    assert_eq!(readings("sleep 11:30pm 7am daily").len(), 1);
    assert_eq!(readings("write block").len(), 1);
}

#[test]
fn quick_readings_bare_hour_morning_first() {
    let all = readings("standup 9");
    assert_eq!(all.len(), 3);
    assert_eq!((all[0].title.as_str(), all[0].start), ("Standup 9", 9 * H));
    assert_eq!((all[1].title.as_str(), all[1].start), ("Standup", 9 * H));
    assert_eq!((all[2].title.as_str(), all[2].start), ("Standup", 21 * H));
    assert_eq!(all[1].dur, 60);
}

#[test]
fn quick_readings_bare_hour_morning_hours_are_am_first() {
    let all = readings("dinner 7 fri");
    assert_eq!(all[1].start, 7 * H);
    assert_eq!(all[2].start, 19 * H);
}

#[test]
fn quick_readings_bare_hour_early_hours_are_pm_first() {
    let all = readings("dinner 5");
    assert_eq!(all[1].start, 17 * H);
    assert_eq!(all[2].start, 5 * H);
}

#[test]
fn quick_night_type_defaults_and_pm_first_hours() {
    let r = qt(&NIGHT, "tonight");
    assert_eq!((r.start, r.dur), (NIGHT_DEFAULT_START, 480));
    assert_eq!(NIGHT_DEFAULT_START, 23 * H);

    // The first entry is the prototype reading at the 23:00 default; bare
    // hours 1 to 12 then read pm first.
    let starts_for = |input: &str| -> Vec<Minutes> {
        readings_for(&NIGHT, input)
            .iter()
            .map(|r| r.start)
            .collect()
    };
    assert_eq!(starts_for("x 9"), [23 * H, 21 * H, 9 * H]);
    assert_eq!(starts_for("x 3"), [23 * H, 15 * H, 3 * H]);
    assert_eq!(starts_for("x 12"), [23 * H, 12 * H, 0]);
    assert_eq!(starts_for("x 20"), [23 * H, 20 * H]);
    // The same line is am first for a type that is not a night.
    let starts: Vec<Minutes> = readings("x 9").iter().map(|r| r.start).collect();
    assert_eq!(starts, [9 * H, 9 * H, 21 * H]);

    // Typed times beat the night defaults.
    let r = qt(&NIGHT, "10pm 5am");
    assert_eq!((r.start, r.dur), (22 * H, 420));
    assert!(r.timed);
}

#[test]
fn quick_readings_bare_hour_needs_the_last_word_or_a_filler() {
    let count = |input: &str| readings(input).len();
    assert_eq!(count("standup 9"), 3);
    assert_eq!(count("call mom at 4"), 3);
    assert_eq!(count("dinner 7 fri"), 3);
    assert_eq!(count("meet at 4 pm"), 3, "after filler");
    assert_eq!(count("Call 2 people"), 1);
    assert_eq!(count("Read 10 pages"), 1);
    assert_eq!(count("Read 10 pages fri"), 1);
}

#[test]
fn quick_readings_bare_hour_skips_quantities_to_a_later_candidate() {
    let all = readings("call 2 people at 4");
    assert_eq!(all.len(), 3);
    assert_eq!(all[1].title, "Call 2 people");
    assert_eq!(all[1].start, 16 * H);
}

#[test]
fn quick_readings_bare_hour_special_hours() {
    // Skip the prototype reading at the 09:00 default.
    let alternatives = |input: &str| starts(input).split_off(1);
    assert_eq!(alternatives("x 12"), [12 * H, 0]);
    assert_eq!(alternatives("x 18"), [18 * H]);
    assert_eq!(alternatives("x 23"), [23 * H]);
    assert_eq!(alternatives("x 0"), [0]);
    assert_eq!(alternatives("x 00"), [0]);
    assert!(alternatives("x 24").is_empty());
    assert!(alternatives("x 100").is_empty());
}

#[test]
fn quick_readings_bare_hour_drops_filler() {
    let all = readings("call mom at 4");
    assert_eq!(all[0].title, "Call mom at 4");
    assert_eq!(all[1].title, "Call mom");
    assert_eq!(all[1].start, 16 * H);
}

#[test]
fn quick_readings_bare_hour_only_without_explicit_time() {
    assert_eq!(readings("room 3 at 6pm").len(), 1);
    assert_eq!(readings("room 3 9-11am").len(), 1);
}

#[test]
fn quick_readings_bare_hour_reads_one_number_only() {
    let all = readings("x 9 10");
    assert_eq!(all.len(), 3);
    assert_eq!(all[1].title, "X 9");
    assert_eq!(all[1].start, 10 * H);
    let all = readings("x at 9 at 10");
    assert_eq!(all.len(), 3);
    assert_eq!(all[1].title, "X at 10");
    assert_eq!(all[1].start, 9 * H);
}

#[test]
fn quick_readings_bare_hour_keeps_the_type() {
    let all = readings_for(&BLOCK, "essay 2");
    // The base, then the two hour readings.
    assert_eq!(all.len(), 3);
    assert_eq!(all[0].title, "Essay 2");
    assert_eq!(
        (all[1].type_id.as_str(), all[1].start),
        ("core/block", 14 * H)
    );
    assert_eq!(
        (all[2].type_id.as_str(), all[2].start),
        ("core/block", 2 * H)
    );
    assert_eq!(all[1].dur, 90);
}

#[test]
fn quick_readings_have_no_duplicates() {
    for ty in [&*EVENT, &*NIGHT] {
        for input in ["event 9", "event", "x 12", "x 0", "x 23"] {
            let all = readings_for(ty, input);
            for (i, a) in all.iter().enumerate() {
                assert!(!all[..i].contains(a), "{input}: duplicate reading");
            }
            assert!(all.len() <= 3, "{input}");
        }
    }
}

#[test]
fn quick_argument_of_a_command_may_be_blank() {
    // Plain text: a blank line has no reading.
    assert!(parse_readings("  ", &ctx(&[])).is_empty());
    // A command's argument: the type's defaults.
    for arg in ["", "  "] {
        let all = parse_argument(arg, &ctx_for(&NIGHT, &[]));
        assert_eq!(all.len(), 1);
        let r = &all[0];
        assert_eq!(
            (r.type_id.as_str(), r.title.as_str(), r.start, r.dur),
            ("core-sleep/night", "Sleep", 23 * H, 480)
        );
        assert!(r.words.is_empty() && !r.timed);
    }
    let all = parse_argument("", &ctx(&[]));
    assert_eq!(all[0].title, "Event");
    // A non-blank argument reads like parse_readings.
    assert_eq!(
        parse_argument("gym 6pm", &ctx(&[])),
        parse_readings("gym 6pm", &ctx(&[]))
    );
}

#[test]
fn quick_whitespace_is_flexible() {
    let r = q("  gym \t tue\n6pm  ");
    assert_eq!((r.title.as_str(), r.start), ("Gym", 18 * H));
}

#[test]
fn quick_far_future_dates_do_not_panic() {
    let mut c = ctx(&[]);
    c.today = d("9999-12-31");
    c.selected_date = c.today;
    assert_eq!(parse("x tomorrow", &c).unwrap().date, c.today);
    assert_eq!(parse("x mon", &c).unwrap().date, c.today);
}

#[test]
fn readings_report_the_title_words_and_whether_a_time_was_typed() {
    let timed = q("gym tue 6pm 1h");
    assert_eq!(timed.words, ["gym"]);
    assert!(timed.timed);
    let untimed = q("review notes");
    assert_eq!(untimed.words, ["review", "notes"]);
    assert!(!untimed.timed, "the start is the default");
    let bare = q("6pm");
    assert!(bare.words.is_empty());
}

#[test]
fn quick_plus_todos_opens_a_block() {
    for line in ["deep work +todos", "deep work +TODOS", "+todos deep work"] {
        let r = qt(&BLOCK, line);
        assert_eq!(r.type_id, BLOCK_TYPE_ID, "{line}");
        assert!(r.open, "{line}");
        assert!(r.warnings.is_empty(), "{line}");
        assert_eq!(
            r.title.to_lowercase(),
            "deep work",
            "{line}: not in the title"
        );
        assert_eq!(r.words, ["deep", "work"], "{line}");
    }
    // Without the flag a block is not open.
    assert!(!qt(&BLOCK, "deep work").open);
    // With a preset, a day and a repeat; the default title when nothing else is left.
    let r = parse("Work fri +todos +gym weekly", &ctx_for(&BLOCK, &["gym"])).unwrap();
    assert_eq!(
        (r.open, r.preset.as_deref(), r.recur),
        (true, Some("gym"), Some(Rule::Weekly))
    );
    assert_eq!(qt(&BLOCK, "+todos").title, "Task block");
    // The prefill of "Add work time" (the command is taken off first).
    let r = qt(&BLOCK, "Work fri +todos ");
    assert_eq!(
        (r.open, r.title.as_str(), r.date),
        (true, "Work", d("2025-03-07"))
    );
}

#[test]
fn quick_plus_todos_is_reserved_even_if_a_preset_has_the_name() {
    let c = ctx_for(&BLOCK, &["todos", "gym"]);
    let r = parse("deep +todos", &c).unwrap();
    assert!(r.open);
    assert_eq!(r.preset, None, "the name belongs to the flag");
}

#[test]
fn quick_plus_todos_off_a_block_is_ignored_with_a_warning() {
    for (ty, line) in [
        (&*EVENT, "gym tue +todos"),
        (&*NIGHT, "+todos"),
        (&*EVENT, "standup +todos"),
    ] {
        let r = qt(ty, line);
        assert!(!r.open, "{line}");
        assert_eq!(r.warnings.len(), 1, "{line}");
        assert!(!r.words.iter().any(|w| w.contains("todos")), "{line}");
    }
    // Every reading ignores the flag.
    let all = readings("planning 9 +todos");
    assert_eq!(all.len(), 3);
    assert!(all.iter().all(|r| !r.open && r.warnings.len() == 1));
    // An unrelated line has no warnings.
    assert!(q("gym tue").warnings.is_empty());
}

#[test]
fn quick_later_slash_token_stays_in_title_with_warning() {
    let commands = ["sleep", "block", "todo"];
    let c = QuickContext {
        commands: &commands,
        ..ctx(&[])
    };
    // The line is what is left after the command: a `/name` in it is later.
    let r = parse("Plan /Sleep, 9-11am", &c).unwrap();
    assert_eq!(r.title, "Plan /Sleep,", "stays a title word as typed");
    assert_eq!(r.words, ["Plan", "/Sleep,"]);
    assert_eq!((r.start, r.dur), (9 * H, 120));
    assert_eq!(r.warnings, ["Put /sleep first to use it"]);

    // Every reading carries it; one warning per name.
    let all = parse_readings("note /block and /block again 4", &c);
    assert_eq!(all.len(), 3);
    for r in &all {
        assert_eq!(r.warnings, ["Put /block first to use it"]);
    }

    // `/event` is the escape for a title that starts with a command name, so
    // the names the table hands to the parser after it are none. After any
    // other command they all warn.
    let table = crate::slash::table(&[], &[]);
    for (line, warns) in [
        ("/event /block notes", false),
        ("/block /block notes", true),
        ("/todo /todo notes", true),
    ] {
        let crate::slash::Resolved::Command { entry, rest } = crate::slash::resolve(&table, line)
        else {
            panic!("{line}: not a command");
        };
        let names = table.command_names_after(entry);
        let c = QuickContext {
            commands: &names,
            ..ctx(&[])
        };
        let r = parse(rest, &c).unwrap();
        assert_eq!(r.title, capitalise(rest), "{line}");
        assert_eq!(!r.warnings.is_empty(), warns, "{line}");
    }
    let r = parse("/sleep notes", &c).unwrap();
    assert_eq!(r.title, "/sleep notes");
    assert_eq!(r.warnings, ["Put /sleep first to use it"]);

    // Not a command name, not a slash token, or no names given: no warning.
    assert!(parse("Plan /nope", &c).unwrap().warnings.is_empty());
    assert!(parse("Plan sleep", &c).unwrap().warnings.is_empty());
    assert!(parse("Plan 3/5", &c).unwrap().warnings.is_empty());
    assert!(q("Plan /sleep").warnings.is_empty());
    // It does not disturb +todos.
    let r = parse("Plan /sleep +todos", &c).unwrap();
    assert_eq!(r.warnings.len(), 2);
}

#[test]
fn quick_until_sets_the_end_of_a_series_not_the_start() {
    // A weekday after `until` is the next such day from the start, not from today.
    let r = q("standup weekdays mon 9am until fri");
    assert_eq!(r.title, "Standup");
    assert_eq!(r.date, d("2025-03-10"), "mon is the start");
    assert_eq!(r.until, Some(d("2025-03-14")));
    assert_eq!(r.recur, Some(Rule::Weekdays));
    assert!(r.warnings.is_empty());

    // The start itself is a valid last day.
    let r = q("standup weekdays until fri");
    assert_eq!((r.date, r.until), (d("2025-03-07"), Some(d("2025-03-07"))));

    // M/D, ISO and tomorrow.
    assert_eq!(q("gym daily until 12/5").until, Some(d("2025-12-05")));
    assert_eq!(
        q("gym weekly until 2025-12-31").until,
        Some(d("2025-12-31"))
    );
    let r = q("gym today daily until tomorrow");
    assert_eq!((r.date, r.until), (d("2025-03-05"), Some(d("2025-03-06"))));
    assert_eq!(r.title, "Gym", "until is never part of the title");

    // Every reading carries it.
    for r in readings("gym daily until 12/5 at 9") {
        assert_eq!(r.until, Some(d("2025-12-05")));
    }
}

#[test]
fn quick_until_without_a_repeat_is_ignored_with_a_warning() {
    // Monday is not the selected Friday, so a date taken from `until` shows.
    let r = q("dentist until mon");
    assert_eq!(r.title, "Dentist");
    assert_eq!(
        r.date,
        d("2025-03-07"),
        "the selected date, not the until day"
    );
    assert_eq!(r.until, None);
    assert_eq!(r.warnings, [UNTIL_NEEDS_REPEAT_WARNING]);
}

#[test]
fn quick_until_before_the_start_is_ignored_with_a_warning() {
    // An ISO date does not roll into another year (an `M/D` does, see below).
    let r = q("gym daily until 2025-03-05");
    assert_eq!(r.date, d("2025-03-07"));
    assert_eq!(r.until, None);
    assert_eq!(r.warnings, [UNTIL_BEFORE_START_WARNING]);
}

#[test]
fn quick_until_month_day_before_the_start_is_in_the_next_year() {
    // Today and the selected date are in 2025; 3/5 is before the 7th of March.
    let r = q("gym daily until 3/5");
    assert_eq!(r.date, d("2025-03-07"));
    assert_eq!(r.until, Some(d("2026-03-05")));
    assert!(r.warnings.is_empty());
    // On or after the start it stays in this year.
    assert_eq!(q("gym daily until 3/7").until, Some(d("2025-03-07")));
    assert_eq!(q("gym daily until 3/9").until, Some(d("2025-03-09")));
}

#[test]
fn quick_until_before_a_time_or_a_word_is_still_filler() {
    let r = q("gym daily until 6pm");
    assert_eq!((r.start, r.until, r.title.as_str()), (18 * H, None, "Gym"));
    assert!(r.warnings.is_empty());
    let r = q("work daily until further notice");
    assert_eq!(r.title, "Work until further notice");
    assert_eq!(r.until, None);
}
