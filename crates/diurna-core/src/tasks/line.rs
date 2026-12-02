//! The task line: free text with a few inline words, like
//! `Write report due fri !high 1h30`, read into [`TaskFields`].
//!
//! The parser is pure (the caller passes today) so the app, the demo's twin
//! and a later CLI read a line the same way. It reuses quick-add's readers for
//! dates and durations ([`crate::quick`]), but not its rules for where a word
//! may stand: a field word is read wherever it is in the line.
//!
//! The TypeScript demo has a twin of this reader (`app/ui/src/demo/taskLine.ts`);
//! both run the cases in `tests/task_line_cases.json`, so any change to the
//! grammar belongs in both and in that file.

use crate::quick::{parse_date_word, parse_dur};
use crate::Date;

use super::{Priority, TaskFields, MAX_ESTIMATE_MIN, MIN_ESTIMATE_MIN};

#[cfg(test)]
mod tests;

/// A task line read by [`parse_task_line`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskLine {
    /// The text and the fields found in the line.
    pub fields: TaskFields,
    /// What could not be used and was left in the text, in plain words (see
    /// [`parse_task_line`]); empty for a clean line.
    pub warnings: Vec<String>,
}

/// The date a due word names, read against `today`: `today`, `tomorrow`
/// (`tmr`, `tmrw`), a weekday name (the next such day, today included),
/// `M/D` (in today's year) or `YYYY-MM-DD`. `None` for anything else,
/// including a day that does not exist. The word is matched without regard to
/// case and with one trailing `,` `.` `;` or `:` removed.
///
/// # Examples
///
/// ```
/// use diurna_core::tasks::parse_due;
/// use diurna_core::Date;
///
/// let wed = Date::parse("2026-10-21")?;
/// assert_eq!(parse_due("fri", wed), Some(Date::parse("2026-10-23")?));
/// assert_eq!(parse_due("Fri.", wed), Some(Date::parse("2026-10-23")?));
/// assert_eq!(parse_due("wed", wed), Some(wed));
/// assert_eq!(parse_due("10/22", wed), Some(Date::parse("2026-10-22")?));
/// assert_eq!(parse_due("soon", wed), None);
/// # Ok::<(), diurna_core::CoreError>(())
/// ```
pub fn parse_due(word: &str, today: Date) -> Option<Date> {
    parse_date_word(&trim_punct(word).to_lowercase(), today)
}

/// Reads a task line against `today`. Unknown words stay in the text.
///
/// # Grammar
///
/// Input is split on Unicode whitespace. Each token has one trailing `,` `.`
/// `;` or `:` removed before it is matched. `due`, the date and the priority
/// are matched without regard to case; the units of an estimate are not
/// (`3M` is text, `3m` is three minutes). The words that are not matched keep
/// their case and punctuation and are joined with single spaces to make the
/// text.
///
/// | Words | Meaning |
/// | --- | --- |
/// | `due <date>` | the due date; the `due` word and the date are removed |
/// | `!high`, `!low`, `!normal`, `!` | the priority (a bare `!` is high) |
/// | `45m`, `90m`, `1h`, `1.5h`, `1h30m`, `1h30`, `1h 30m` | the estimate |
/// | anything else | a word of the text |
///
/// `<date>` is what [`parse_due`] reads: `today`, `tomorrow` (`tmr`, `tmrw`),
/// a weekday name (`fri`, `friday`), `M/D` or `YYYY-MM-DD`. A date on its own,
/// without `due`, is part of the text, so "Call mom fri" stays as typed.
///
/// # Estimates
///
/// One word is what quick-add reads as a duration (`45m`, `1.5h`, `2hrs`,
/// `1h30m`), or `1h30`, where the minutes have no unit. Two words are an hours
/// word followed by a minutes word: `1h 30m`, `1h 30min`, `2hrs 30m` are 90,
/// 90 and 150 minutes. Quick-add does not join the two: it reads `1h 30m` as
/// the 30 minutes alone, because there the duration is a single word.
///
/// # Relative dates
///
/// A weekday is the **next such day, today included**: "due fri" on a Friday
/// is today, on a Saturday the following Friday. `M/D` is that day in today's
/// year, with no rollover into the next year (as in quick-add), so a date
/// that has already passed is simply overdue. These are the quick-add rules;
/// the reader is shared with it.
///
/// # What is left alone
///
/// - The first value of each kind wins. A second `due …`, priority or
///   estimate stays in the text, with a warning.
/// - An estimate outside [`MIN_ESTIMATE_MIN`] to [`MAX_ESTIMATE_MIN`] stays in
///   the text, with a warning. A duration too long for quick-add to read at
///   all (about a billion minutes) is plain text, without one.
/// - `due` followed by something shaped like a date (it has a `/` or a `-`)
///   that is no date stays in the text, with a warning. `due` followed by any
///   other word is ordinary text ("Due diligence"), and `due 45m` sets the
///   estimate.
/// - A line with nothing but fields has empty text; the store refuses that.
///
/// # Examples
///
/// ```
/// use diurna_core::tasks::{parse_task_line, Priority};
/// use diurna_core::Date;
///
/// let wed = Date::parse("2026-10-21")?;
/// let line = parse_task_line("Write report due fri !high 1h30", wed);
/// assert_eq!(line.fields.text, "Write report");
/// assert_eq!(line.fields.due, Some(Date::parse("2026-10-23")?));
/// assert_eq!(line.fields.priority, Some(Priority::High));
/// assert_eq!(line.fields.estimate_min, Some(90));
/// assert!(line.warnings.is_empty());
///
/// let line = parse_task_line("Plan trip 2hrs 30m.", wed);
/// assert_eq!(line.fields.text, "Plan trip");
/// assert_eq!(line.fields.estimate_min, Some(150));
/// # Ok::<(), diurna_core::CoreError>(())
/// ```
pub fn parse_task_line(text: &str, today: Date) -> TaskLine {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    let mut fields = TaskFields::new(String::new());
    let mut warnings = Vec::new();
    let mut words: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let raw = tokens[i];
        let next = tokens.get(i + 1).copied();
        let bare = trim_punct(raw);
        let lower = bare.to_lowercase();
        // Whether a field took the tokens it read, and how many it read; if
        // not, they are text.
        let (taken, read) = if lower == "due" {
            let taken = take_due(&mut fields, &mut warnings, next, today);
            (taken, if taken { 2 } else { 1 })
        } else if let Some(priority) = priority_word(&lower) {
            (take_priority(&mut fields, &mut warnings, raw, priority), 1)
        } else if let Some((minutes, read)) = estimate_at(bare, next.map(trim_punct)) {
            let shown = tokens[i..i + read].join(" ");
            (
                take_estimate(&mut fields, &mut warnings, &shown, minutes),
                read,
            )
        } else {
            (false, 1)
        };
        if !taken {
            words.extend(&tokens[i..i + read]);
        }
        i += read;
    }
    fields.text = words.join(" ");
    TaskLine { fields, warnings }
}

/// The token without one trailing `,` `.` `;` or `:`, so "fri." and "45m,"
/// read as "fri" and "45m". Quick-add's `clean` only knows the comma.
fn trim_punct(token: &str) -> &str {
    token.strip_suffix([',', '.', ';', ':']).unwrap_or(token)
}

/// Handles `due <date>` at `next`; returns whether the pair was taken.
fn take_due(
    fields: &mut TaskFields,
    warnings: &mut Vec<String>,
    next: Option<&str>,
    today: Date,
) -> bool {
    let Some(word) = next else { return false };
    let Some(date) = parse_due(word, today) else {
        // Only a word that looks like a date is worth a warning; "due 45m" is
        // a due word in the text and an estimate.
        if word.contains(['/', '-']) {
            warnings.push(format!("Couldn't read \"{word}\" as a due date"));
        }
        return false;
    };
    if let Some(first) = fields.due {
        warnings.push(format!(
            "Already due {first}: \"due {word}\" stays in the text"
        ));
        return false;
    }
    fields.due = Some(date);
    true
}

/// The priority a lower-cased token sets, if it is a priority word.
fn priority_word(t: &str) -> Option<Priority> {
    match t.strip_prefix('!')? {
        "" | "high" => Some(Priority::High),
        "low" => Some(Priority::Low),
        "normal" => Some(Priority::Normal),
        _ => None,
    }
}

/// Sets the priority unless one is set; returns whether it was taken.
fn take_priority(
    fields: &mut TaskFields,
    warnings: &mut Vec<String>,
    raw: &str,
    priority: Priority,
) -> bool {
    if fields.priority.is_some() {
        warnings.push(format!("Priority already set: \"{raw}\" stays in the text"));
        return false;
    }
    fields.priority = Some(priority);
    true
}

/// The estimate a token (and, for `1h 30m`, the one after it) reads as, with
/// the number of tokens it took. Both tokens have their trailing punctuation
/// removed and keep their case: the units are lower case.
fn estimate_at(token: &str, next: Option<&str>) -> Option<(u32, usize)> {
    // Tried first, because `1h` is an estimate on its own.
    if let (Some(hours), Some(minutes)) = (hours_word(token), next.and_then(minutes_word)) {
        // Each part is below 2^30, so the sum cannot overflow.
        return Some((hours + minutes, 2));
    }
    duration_word(token).map(|minutes| (minutes, 1))
}

/// Minutes in a duration word made of hours only (`1h`, `1.5h`, `2hrs`).
fn hours_word(t: &str) -> Option<u32> {
    // Every duration with a minutes part has an `m`; no hours part has one.
    if t.contains('m') {
        return None;
    }
    quick_minutes(t)
}

/// Minutes in a duration word made of minutes only (`30m`, `30min`).
fn minutes_word(t: &str) -> Option<u32> {
    // Every duration with an hours part has an `h`; no minutes part has one.
    if t.contains('h') {
        return None;
    }
    quick_minutes(t)
}

/// Minutes in one duration word: what quick-add reads (`45m`, `1.5h`,
/// `1h30m`), and `1h30`, where the minutes have no unit.
fn duration_word(t: &str) -> Option<u32> {
    quick_minutes(t).or_else(|| {
        let (hours, mins) = t.split_once('h')?;
        let shaped = !hours.is_empty()
            && hours.bytes().all(|b| b.is_ascii_digit())
            && (1..=2).contains(&mins.len())
            && mins.bytes().all(|b| b.is_ascii_digit());
        shaped.then(|| quick_minutes(&format!("{t}m"))).flatten()
    })
}

/// [`parse_dur`] as an unsigned count of minutes.
fn quick_minutes(t: &str) -> Option<u32> {
    u32::try_from(parse_dur(t)?).ok()
}

/// Sets the estimate unless one is set or it is out of bounds; returns
/// whether it was taken. `shown` is the words it was read from.
fn take_estimate(
    fields: &mut TaskFields,
    warnings: &mut Vec<String>,
    shown: &str,
    minutes: u32,
) -> bool {
    if !(MIN_ESTIMATE_MIN..=MAX_ESTIMATE_MIN).contains(&minutes) {
        warnings.push(format!(
            "An estimate is {MIN_ESTIMATE_MIN} to {MAX_ESTIMATE_MIN} minutes: \"{shown}\" stays in the text"
        ));
        return false;
    }
    if fields.estimate_min.is_some() {
        warnings.push(format!(
            "Estimate already set: \"{shown}\" stays in the text"
        ));
        return false;
    }
    fields.estimate_min = Some(minutes);
    true
}
