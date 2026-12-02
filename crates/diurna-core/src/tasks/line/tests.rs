use super::*;
use crate::tasks::Priority;

/// Wednesday 2026-10-21.
fn today() -> Date {
    Date::new(2026, 10, 21).expect("a real day")
}

fn day(m: u8, d: u8) -> Date {
    Date::new(2026, m, d).expect("a real day")
}

fn line(text: &str) -> TaskLine {
    parse_task_line(text, today())
}

#[test]
fn task_line_due_words() {
    let due = |text: &str| line(text).fields.due;
    // The next such weekday; today itself when it is that weekday.
    assert_eq!(due("Report due fri"), Some(day(10, 23)));
    assert_eq!(due("Report due wed"), Some(day(10, 21)));
    assert_eq!(due("Report due tuesday"), Some(day(10, 27)));
    assert_eq!(due("Report due today"), Some(day(10, 21)));
    assert_eq!(due("Report due tomorrow"), Some(day(10, 22)));
    assert_eq!(due("Report due tmr"), Some(day(10, 22)));
    // M/D is in today's year, with no rollover; ISO dates are taken as they are.
    assert_eq!(due("Report due 10/22"), Some(day(10, 22)));
    assert_eq!(due("Report due 3/5"), Some(day(3, 5)));
    assert_eq!(
        due("Report due 2027-01-15"),
        Some(Date::new(2027, 1, 15).unwrap())
    );
    // Case and a trailing comma do not matter; the position does not either.
    assert_eq!(due("Due FRI, then more"), Some(day(10, 23)));
    assert_eq!(due("due fri"), Some(day(10, 23)));
    // The words are taken out of the text.
    assert_eq!(line("Report due fri").fields.text, "Report");
    assert!(line("Report due fri").warnings.is_empty());
    // A date word on its own is not a due date.
    assert_eq!(line("Call mom fri").fields.due, None);
    assert_eq!(line("Call mom fri").fields.text, "Call mom fri");

    assert_eq!(parse_due("fri", today()), Some(day(10, 23)));
    assert_eq!(parse_due("10/22", today()), Some(day(10, 22)));
    assert_eq!(parse_due("soon", today()), None);
    assert_eq!(parse_due("13/45", today()), None);
    assert_eq!(parse_due("45m", today()), None);
}

#[test]
fn task_line_priority_and_estimate() {
    let t = line("Write draft !high 45m");
    assert_eq!(t.fields.text, "Write draft");
    assert_eq!(t.fields.priority, Some(Priority::High));
    assert_eq!(t.fields.estimate_min, Some(45));
    assert!(t.warnings.is_empty());

    assert_eq!(line("x !low").fields.priority, Some(Priority::Low));
    assert_eq!(line("x !").fields.priority, Some(Priority::High));
    assert_eq!(line("x !HIGH").fields.priority, Some(Priority::High));
    assert_eq!(line("x !normal").fields.priority, Some(Priority::Normal));
    assert_eq!(line("x").fields.priority, None);

    let est = |text: &str| line(text).fields.estimate_min;
    assert_eq!(est("x 45m"), Some(45));
    assert_eq!(est("x 90m"), Some(90));
    assert_eq!(est("x 1h"), Some(60));
    assert_eq!(est("x 1h30"), Some(90));
    assert_eq!(est("x 1h30m"), Some(90));
    assert_eq!(est("x 1h 30m"), Some(90));
    assert_eq!(est("x 1.5h"), Some(90));
    assert_eq!(est("x 1m"), Some(1));
    assert_eq!(est("x 24h"), Some(1440));
    assert_eq!(line("x 1h 30m").fields.text, "x");
    assert_eq!(line("x 1h30 !").fields.text, "x");
    assert_eq!(est("x"), None);

    // Everything together, in any order.
    let t = line("45m due fri Draft the report !high");
    assert_eq!(t.fields.text, "Draft the report");
    assert_eq!(
        (t.fields.due, t.fields.priority, t.fields.estimate_min),
        (Some(day(10, 23)), Some(Priority::High), Some(45))
    );
}

#[test]
fn task_line_out_of_bounds_estimates_stay_in_the_text_with_a_warning() {
    for bad in ["0m", "25h", "1441m"] {
        let t = line(&format!("Plan {bad}"));
        assert_eq!(t.fields.estimate_min, None, "{bad}");
        assert_eq!(t.fields.text, format!("Plan {bad}"));
        assert_eq!(t.warnings.len(), 1, "{bad}");
    }
}

#[test]
fn task_line_keeps_unknown_words_in_text() {
    let t = line("Pay the due invoices, Call mom! 3 people at 5 #home");
    assert_eq!(
        t.fields.text,
        "Pay the due invoices, Call mom! 3 people at 5 #home"
    );
    assert_eq!(t.fields.due, None);
    assert_eq!(t.fields.priority, None);
    assert_eq!(t.fields.estimate_min, None);
    assert!(t.warnings.is_empty());

    // `due` without a date after it is an ordinary word.
    assert_eq!(line("Due diligence").fields.text, "Due diligence");
    assert_eq!(line("Call due soon").fields.text, "Call due soon");
    // An unreadable date stays, with a warning.
    let t = line("Report due 13/45");
    assert_eq!(t.fields.text, "Report due 13/45");
    assert_eq!(t.fields.due, None);
    assert_eq!(t.warnings.len(), 1);
    // Whitespace is normalised, the case of the words is not touched.
    assert_eq!(line("  Fix   the Bug  ").fields.text, "Fix the Bug");
    // A second value of a kind stays in the text: the first one wins.
    let t = line("x 30m 45m");
    assert_eq!(
        (t.fields.estimate_min, t.fields.text.as_str()),
        (Some(30), "x 45m")
    );
    assert_eq!(t.warnings.len(), 1);
    let t = line("x !low !high");
    assert_eq!(
        (t.fields.priority, t.fields.text.as_str()),
        (Some(Priority::Low), "x !high")
    );
    assert_eq!(t.warnings.len(), 1);
    let t = line("x due fri due mon");
    assert_eq!(
        (t.fields.due, t.fields.text.as_str()),
        (Some(day(10, 23)), "x due mon")
    );
    assert_eq!(t.warnings.len(), 1);
    // Only fields: the text is empty (the store refuses it).
    assert_eq!(line("due fri !high 30m").fields.text, "");
    assert_eq!(line("   ").fields.text, "");
}
