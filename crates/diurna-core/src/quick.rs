//! The quick-add parser: turns a line like `gym tue 6pm 1h +gym` into a
//! structured [`QuickParse`].
//!
//! This is a port of the prototype's `parseQuick` family (`parseTime`,
//! `parseRange`, `parseDur`, `isDataTok`), kept token-for-token faithful so
//! the same input yields the same reading. The module is pure: it never
//! reads the clock, the caller passes the current day and time in a
//! [`QuickContext`].
//!
//! # Grammar
//!
//! Input is split on whitespace and each token is lower-cased with one
//! trailing comma removed before it is classified. The first match wins:
//!
//! | Token | Meaning |
//! | --- | --- |
//! | `at from to for on until` before a data token | dropped filler |
//! | `until` before a date (`fri`, `3/5`, `2026-12-31`, `tomorrow`) | the last day of the repeat |
//! | `today`, `tomorrow`/`tmr`/`tmrw` | the date |
//! | `mon`, `tue`, `tues`, `tuesday`, ... | the next such weekday, today if it is that weekday |
//! | `M/D` | that day of `today`'s year (ignored if not a real date) |
//! | `YYYY-MM-DD` | that date (ignored if not a real date) |
//! | `9-11am`, `11pm-1am` | start and end time |
//! | `6pm`, `18:30`, `9:15a` | start time (a bare `9` is not a time) |
//! | `1h`, `1.5h`, `90m`, `1h30m`, `2hrs`, `45min` | duration (at most 24h; a longer one stays in the title) |
//! | `daily`, `everyday` / `weekdays`, `weekday` / `weekly` | recurrence |
//! | `+todos` | open for todos: a block is created open (see below) |
//! | `+name` | the preset called `name` (case-insensitive) |
//! | anything else | a word of the title |
//!
//! The parser reads a line as one item type, given in
//! [`QuickContext::ty`]. It knows no kind words: choosing a type is the job of
//! the slash command in front of the line (see [`crate::slash`]), which the
//! caller takes off before parsing, and plain text is an event. A `/name`
//! later in the line is an ordinary title word; when it names a command
//! exactly (see [`QuickContext::commands`]) the reading also warns "Put /name
//! first to use it".
//!
//! `+todos` is reserved: it is never a preset name (the `core-overhead`
//! validator refuses a preset called `todos`), and it wins over a preset of
//! that name stored before the rule. For a [`BLOCK_TYPE_ID`] it sets
//! [`QuickParse::open`]. For any other type it is ignored, left out of the
//! title, and reported in [`QuickParse::warnings`], because only blocks can be
//! open for todos; the line is not refused, so a stray flag costs nothing.
//!
//! `until` followed by a date word is the end of a series, not a filler: the
//! date sets [`QuickParse::until`] instead of the start date, and neither
//! word is part of the title. A weekday after `until` is the next such day
//! from the start (`mon daily until fri` ends on that week's Friday); the
//! other words are as for the start. Without a repeat the end is ignored and
//! [`UNTIL_NEEDS_REPEAT_WARNING`] is given; an end before the start is ignored
//! with [`UNTIL_BEFORE_START_WARNING`]. `until` before anything else (a time,
//! a word) stays an ordinary filler.
//!
//! A *data token* (for filler detection) is a time, range, duration,
//! weekday name, `today`, `tomorrow`, `tmr` or `tmrw`. Dates written `M/D`,
//! ISO dates and recurrence words do not count, as in the prototype, so
//! `on 3/5` keeps its `on` in the title.
//!
//! In a range the start inherits am/pm from the end (`9-11am` is 9am to
//! 11am), except that `11-1pm` becomes 11am to 1pm because 11pm would end
//! before it starts. Times that cross midnight wrap by a day
//! (`11pm-1am` lasts two hours).
//!
//! # Defaults
//!
//! - Date: the selected date.
//! - Start: [`NIGHT_DEFAULT_START`] (23:00) for a night type
//!   ([`QuickType::night`]); otherwise, when the date is today, the next full
//!   hour (capped at 23:00); otherwise 9:00.
//! - Duration: the type's [`default_minutes`](QuickType::default_minutes). A
//!   second time or a range overrides an explicit duration.
//! - Title: the words capitalised; if there are none, the type's
//!   [`label`](QuickType::label). When there is no `+preset` token and the
//!   title equals a preset name (ignoring case) that preset is used.
//!
//! # Readings
//!
//! [`parse_readings`] returns the prototype reading first, followed by a few
//! alternatives for Tab cycling.
//!
//! **Bare hour**: when the input has no explicit time, the first bare one-
//! or two-digit number (0 to 23) left in the title that is either the last
//! title word or directly follows a filler word, read as a start time on
//! the hour (the filler word is then dropped). `standup 9`, `call mom at 4`
//! and `dinner 7 fri` qualify; the `2` in `call 2 people` and the `10` in
//! `read 10 pages` do not, since they are quantities. Hours 13 to 23 and 0
//! give one reading (24-hour clock). Hours 1 to 12 give two, am and pm,
//! ordered by plausibility: 7 to 11 are am first, 1 to 6 are pm first, and
//! 12 is noon first then midnight. For a night type, 1 to 12 are pm first (a
//! night starts in the evening).
//!
//! Alternatives equal to an earlier reading are dropped, so there are at
//! most three readings.
//!
//! # Structure
//!
//! Parsing is two passes. [`parse_readings`] tokenises the line, then for
//! each reading `scan` classifies every token (via `classify`, which yields a
//! `Token`) into a `Scan`, and `build` fills in the defaults and produces the
//! [`QuickParse`]. A reading differs from the first only in the `Variant`
//! given to `scan` (the bare hour it forces). The small token parsers
//! (`parse_time`, `parse_range`, `parse_dur`, dates) sit at the end of the
//! file.

use crate::builtin::{BLOCK_TYPE_ID, EVENT_TYPE_ID};
use crate::slash::misplaced_command_warning;
use crate::{Date, Minutes, Rule, MINUTES_PER_DAY};

#[cfg(test)]
mod tests;

/// The default start of a night type with no typed time: 23:00.
pub const NIGHT_DEFAULT_START: Minutes = 23 * 60;

/// The item type a quick-add line is read as.
///
/// The app builds one from a type's manifest entry; the core knows no plugin
/// types. [`QuickType::event`] and [`QuickType::block`] are the built-in ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickType {
    /// Full item type id, such as `core/event`. Copied to
    /// [`QuickParse::type_id`].
    pub type_id: String,
    /// The type's label; the title when the line has no title words.
    pub label: String,
    /// The length when the line gives none and no end time.
    pub default_minutes: Minutes,
    /// Whether the type is a night: the type's layer is background (D52). A
    /// night starts at [`NIGHT_DEFAULT_START`] by default and reads bare hours
    /// 1 to 12 pm first.
    pub night: bool,
}

impl QuickType {
    /// A type with the given id, label, default length and night flag.
    pub fn new(
        type_id: impl Into<String>,
        label: impl Into<String>,
        default_minutes: Minutes,
        night: bool,
    ) -> Self {
        Self {
            type_id: type_id.into(),
            label: label.into(),
            default_minutes,
            night,
        }
    }

    /// The built-in event: [`EVENT_TYPE_ID`], "Event", 60 minutes.
    pub fn event() -> Self {
        Self::new(EVENT_TYPE_ID, "Event", 60, false)
    }

    /// The built-in task block: [`BLOCK_TYPE_ID`], "Task block", 90 minutes.
    pub fn block() -> Self {
        Self::new(BLOCK_TYPE_ID, "Task block", 90, false)
    }
}

/// The caller-supplied state the parser needs, so it never reads the clock.
#[derive(Debug, Clone, Copy)]
pub struct QuickContext<'a> {
    /// The current local day. Weekday names, `today`/`tomorrow` and the year
    /// of `M/D` dates are relative to it.
    pub today: Date,
    /// The current local time as minutes from midnight; used for the default
    /// start when the item lands on today. Callers pass the current minute
    /// rounded up when seconds have elapsed (the prototype's `nowMin` includes
    /// seconds), so that 10:20:30 is 621, not 620.
    pub now_min: Minutes,
    /// The day shown in the UI; the date when the input names none.
    pub selected_date: Date,
    /// Names of the known overhead presets (contents belong to the store).
    pub presets: &'a [&'a str],
    /// The type the line is read as. Plain text is an event: the caller
    /// passes [`QuickType::event`] unless a slash command chose another type.
    pub ty: &'a QuickType,
    /// The names (lower case, without the slash) that are commands. A token
    /// `/name` in the line that is one of them stays a title word but adds a
    /// warning. Empty for no warning. The caller passes
    /// [`Table::command_names_after`](crate::slash::Table::command_names_after),
    /// which is empty after `/event`, the escape for a title that starts with
    /// a command name.
    pub commands: &'a [&'a str],
}

/// One reading of a quick-add line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickParse {
    /// Item type id: [`QuickType::type_id`] of the context's type.
    pub type_id: String,
    /// The title, first letter capitalised, or the type's label.
    pub title: String,
    /// The day of the item.
    pub date: Date,
    /// Start in minutes from midnight of `date`.
    pub start: Minutes,
    /// Duration in minutes (may be zero if given as `0m`).
    pub dur: Minutes,
    /// Recurrence rule, if the input named one.
    pub recur: Option<Rule>,
    /// The last day of the series (`until fri`), inclusive; only set with
    /// `recur`, and never before `date`.
    pub until: Option<Date>,
    /// Name of the matched preset, exactly as it appears in the context.
    pub preset: Option<String>,
    /// The title words as typed (before capitalising), in order; empty when
    /// the title is the label. What the line says once the date,
    /// time, length, repeat and preset are taken out.
    pub words: Vec<String>,
    /// Whether the input named a start time (`6pm`, `9-11am`); if not,
    /// `start` is the default.
    pub timed: bool,
    /// Whether the block is to be created open for todos (`+todos` on a
    /// [`BLOCK_TYPE_ID`]). Never set for another type.
    pub open: bool,
    /// Things in the line that were understood but could not be used, in
    /// plain words (`+todos` on something that is not a block, a `/name` that
    /// names a command but is not first); empty otherwise.
    pub warnings: Vec<String>,
}

/// Parses `input` and returns the first reading, or `None` if it is blank.
///
/// # Example
///
/// ```
/// use diurna_core::quick::{parse, QuickContext, QuickType};
/// use diurna_core::{Date, Rule};
///
/// let today = Date::parse("2025-03-05")?; // a Wednesday
/// let event = QuickType::event();
/// let ctx = QuickContext {
///     today,
///     now_min: 600,
///     selected_date: today,
///     presets: &["gym"],
///     ty: &event,
///     commands: &[],
/// };
///
/// let q = parse("gym tue 6pm 1h daily", &ctx).expect("not blank");
/// assert_eq!(q.type_id, "core/event");
/// assert_eq!(q.title, "Gym");
/// assert_eq!(q.date.to_string(), "2025-03-11");
/// assert_eq!((q.start, q.dur), (18 * 60, 60));
/// assert_eq!(q.recur, Some(Rule::Daily));
/// assert_eq!(q.preset.as_deref(), Some("gym")); // title equals a preset
///
/// // Plain text is an event, whatever the words.
/// let n = parse("sleep 11:30pm 7am", &ctx).expect("not blank");
/// assert_eq!((n.type_id.as_str(), n.title.as_str()), ("core/event", "Sleep"));
/// assert_eq!((n.start, n.dur), (23 * 60 + 30, 450)); // wraps past midnight
///
/// assert!(parse("   ", &ctx).is_none());
/// # Ok::<(), diurna_core::CoreError>(())
/// ```
pub fn parse(input: &str, ctx: &QuickContext<'_>) -> Option<QuickParse> {
    parse_readings(input, ctx).into_iter().next()
}

/// Parses `input` into the prototype reading followed by ranked alternatives
/// (see the [module docs](self) for the rules). Empty for blank input.
///
/// # Example
///
/// ```
/// use diurna_core::quick::{parse_readings, QuickContext, QuickType};
/// use diurna_core::Date;
///
/// let today = Date::parse("2025-03-05")?;
/// let event = QuickType::event();
/// let ctx = QuickContext {
///     today,
///     now_min: 600,
///     selected_date: today,
///     presets: &[],
///     ty: &event,
///     commands: &[],
/// };
///
/// // A bare hour at the end reads as a time too; Tab cycles the readings.
/// let titles: Vec<String> = parse_readings("standup 9", &ctx)
///     .into_iter()
///     .map(|q| q.title)
///     .collect();
/// assert_eq!(titles, ["Standup 9", "Standup", "Standup"]);
/// # Ok::<(), diurna_core::CoreError>(())
/// ```
pub fn parse_readings(input: &str, ctx: &QuickContext<'_>) -> Vec<QuickParse> {
    if input.trim().is_empty() {
        return Vec::new();
    }
    parse_argument(input, ctx)
}

/// Like [`parse_readings`], for the argument of a slash command: what is left
/// of the line once the command is taken off. A blank argument still gives a
/// reading (`/sleep` alone is a night with the type's defaults), so the result
/// is never empty. [`parse_readings`] is this for plain text, where a blank
/// line has no reading.
///
/// # Example
///
/// ```
/// use diurna_core::quick::{parse_argument, QuickContext, QuickType};
/// use diurna_core::Date;
///
/// let today = Date::parse("2025-03-05")?;
/// let night = QuickType::new("core-sleep/night", "Sleep", 480, true);
/// let ctx = QuickContext {
///     today,
///     now_min: 600,
///     selected_date: today,
///     presets: &[],
///     ty: &night,
///     commands: &[],
/// };
///
/// let readings = parse_argument("", &ctx); // the line was `/sleep`
/// assert_eq!((readings[0].title.as_str(), readings[0].start), ("Sleep", 23 * 60));
/// # Ok::<(), diurna_core::CoreError>(())
/// ```
pub fn parse_argument(argument: &str, ctx: &QuickContext<'_>) -> Vec<QuickParse> {
    let toks: Vec<&str> = argument.split_whitespace().collect();
    let base_scan = scan(&toks, ctx, Variant::default());
    let mut readings = vec![build(&base_scan, ctx)];

    for variant in bare_hour_variants(&base_scan, &toks, ctx) {
        push_unique(&mut readings, build(&scan(&toks, ctx, variant), ctx));
    }
    readings
}

/// Appends `candidate` unless an identical reading is already present.
fn push_unique(readings: &mut Vec<QuickParse>, candidate: QuickParse) {
    // Readings that differ only in the words they were read from are one.
    let same = |r: &QuickParse| {
        (
            &r.type_id, &r.title, r.date, r.start, r.dur, r.recur, r.until, &r.preset,
        ) == (
            &candidate.type_id,
            &candidate.title,
            candidate.date,
            candidate.start,
            candidate.dur,
            candidate.recur,
            candidate.until,
            &candidate.preset,
        )
    };
    if !readings.iter().any(same) {
        readings.push(candidate);
    }
}

// ---------------------------------------------------------------- scanning

/// How a scan deviates from the prototype reading.
#[derive(Debug, Clone, Copy, Default)]
struct Variant {
    /// Read the token at this index as this start time.
    forced_time: Option<(usize, Minutes)>,
}

/// What a single (cleaned) token means on its own, before position-dependent
/// rules (a filler word only counts before data).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    /// A filler word such as `at` or `until`.
    Filler,
    /// A date: `today`, `tomorrow`, a weekday name, `M/D` or `YYYY-MM-DD`.
    Date(Date),
    /// A start and end time (`9-11am`).
    Range(Minutes, Minutes),
    /// A single time (`6pm`).
    Time(Minutes),
    /// A duration (`1h30m`).
    Duration(Minutes),
    /// A recurrence word (`daily`).
    Recur(Rule),
    /// The reserved `+todos` token.
    Open,
    /// A `+name` token naming a known preset, exactly as the context spells it.
    Preset(String),
    /// Anything else; a word of the title.
    Word,
}

/// Classifies a cleaned token. The order mirrors the prototype's: the first
/// match wins.
fn classify(t: &str, ctx: &QuickContext<'_>) -> Token {
    if is_filler(t) {
        Token::Filler
    } else if let Some(date) = parse_date_word(t, ctx.today) {
        Token::Date(date)
    } else if let Some((start, end)) = parse_range(t) {
        Token::Range(start, end)
    } else if let Some(minutes) = parse_time(t, None) {
        Token::Time(minutes)
    } else if let Some(minutes) = parse_item_dur(t) {
        Token::Duration(minutes)
    } else if let Some(rule) = parse_recur(t) {
        Token::Recur(rule)
    } else if t.strip_prefix('+') == Some(OPEN_WORD) {
        Token::Open
    } else if let Some(name) = t.strip_prefix('+').and_then(|n| find_preset(ctx, n)) {
        Token::Preset(name)
    } else {
        Token::Word
    }
}

/// The reserved word after `+` that opens a block for todos: `+todos`. It is
/// lower case; no overhead preset may have this name.
pub const OPEN_WORD: &str = "todos";

/// The warning for `+todos` on a reading that is not a block, as in
/// [`QuickParse::warnings`].
pub const OPEN_IGNORED_WARNING: &str = "Only a block can be open for todos, so +todos was ignored";

/// The warning for `until <date>` on a line with no repeat, as in
/// [`QuickParse::warnings`].
pub const UNTIL_NEEDS_REPEAT_WARNING: &str =
    "Only a repeating item can have an end date, so until was ignored";

/// The warning for `until <date>` before the start, as in
/// [`QuickParse::warnings`].
pub const UNTIL_BEFORE_START_WARNING: &str =
    "The end date is before the start, so until was ignored";

/// The classified tokens of one scan.
struct Scan<'a> {
    date: Option<Date>,
    /// Start (and end) times in input order.
    times: Vec<Minutes>,
    dur: Option<Minutes>,
    recur: Option<Rule>,
    /// The cleaned date word after `until`, resolved in [`build`] (a weekday
    /// is relative to the start).
    until: Option<String>,
    preset: Option<String>,
    /// Whether `+todos` was given.
    open: bool,
    /// Title words with their token index.
    words: Vec<(usize, &'a str)>,
    /// Warnings found while scanning, as in [`QuickParse::warnings`].
    warnings: Vec<String>,
}

/// Classifies every token of the input under `variant`. Later tokens of the
/// same class overwrite earlier ones (except times, which accumulate).
fn scan<'a>(toks: &[&'a str], ctx: &QuickContext<'_>, variant: Variant) -> Scan<'a> {
    let mut s = Scan {
        date: None,
        times: Vec::new(),
        dur: None,
        recur: None,
        until: None,
        preset: None,
        open: false,
        words: Vec::new(),
        warnings: Vec::new(),
    };
    // The date word right after an `until` is its value, not the start.
    let mut after_until = false;
    for (i, &raw) in toks.iter().enumerate() {
        let t = clean(raw);
        if std::mem::take(&mut after_until) {
            s.until = Some(t);
            continue;
        }
        if t == "until" && variant.forced_time.is_none_or(|(idx, _)| idx != i) {
            let names_date = toks
                .get(i + 1)
                .is_some_and(|next| parse_date_word(&clean(next), ctx.today).is_some());
            if names_date {
                after_until = true;
                continue;
            }
        }
        let forced = variant.forced_time.filter(|&(idx, _)| idx == i);
        let token = match forced {
            Some((_, minutes)) => Token::Time(minutes),
            None => classify(&t, ctx),
        };
        match token {
            Token::Filler if next_is_data(i + 1, toks, variant) => {}
            Token::Date(date) => s.date = Some(date),
            Token::Range(start, end) => s.times.extend([start, end]),
            Token::Time(minutes) => s.times.push(minutes),
            Token::Duration(minutes) => s.dur = Some(minutes),
            Token::Recur(rule) => s.recur = Some(rule),
            Token::Open => s.open = true,
            Token::Preset(name) => s.preset = Some(name),
            Token::Word => {
                note_misplaced_command(&mut s.warnings, &t, ctx);
                s.words.push((i, raw));
            }
            Token::Filler => s.words.push((i, raw)),
        }
    }
    s
}

/// Adds the "Put /name first to use it" warning when the cleaned token `t` is
/// `/name` for a command name in the context (once per name).
fn note_misplaced_command(warnings: &mut Vec<String>, t: &str, ctx: &QuickContext<'_>) {
    let Some(name) = t.strip_prefix('/') else {
        return;
    };
    if ctx.commands.contains(&name) {
        let warning = misplaced_command_warning(name);
        if !warnings.contains(&warning) {
            warnings.push(warning);
        }
    }
}

/// The date a token names, if any, relative to `today`: `today`; `tomorrow`,
/// `tmr` or `tmrw`; a weekday (`fri`, `friday`, ...), which is the next such
/// day with `today` itself if it matches; `M/D` in `today`'s year; or
/// `YYYY-MM-DD`. The token is matched as given, so it must already be lower
/// case and free of punctuation; anything else, and a day that does not
/// exist, is `None`.
///
/// This is the word-level reader the quick-add parser uses, for a caller that
/// has only a date word (the command line's `day` and `week`).
///
/// # Examples
///
/// ```
/// use diurna_core::quick::parse_date_word;
/// use diurna_core::Date;
///
/// let thursday = Date::parse("2026-12-03")?;
/// assert_eq!(parse_date_word("today", thursday), Some(thursday));
/// assert_eq!(parse_date_word("tmr", thursday), Some(Date::parse("2026-12-04")?));
/// // A weekday is the next one, today included.
/// assert_eq!(parse_date_word("thu", thursday), Some(thursday));
/// assert_eq!(parse_date_word("mon", thursday), Some(Date::parse("2026-12-07")?));
/// assert_eq!(parse_date_word("12/10", thursday), Some(Date::parse("2026-12-10")?));
/// assert_eq!(parse_date_word("2027-01-02", thursday), Some(Date::parse("2027-01-02")?));
/// assert_eq!(parse_date_word("13/40", thursday), None);
/// assert_eq!(parse_date_word("gym", thursday), None);
/// # Ok::<(), diurna_core::CoreError>(())
/// ```
pub fn parse_date_word(t: &str, today: Date) -> Option<Date> {
    if t == "today" {
        Some(today)
    } else if matches!(t, "tomorrow" | "tmr" | "tmrw") {
        Some(today.add_days(1).unwrap_or(today))
    } else if let Some(idx) = weekday_index(t) {
        let todays = i64::from(today.weekday().number_from_monday() - 1);
        let ahead = (idx - todays + 7) % 7;
        Some(today.add_days(ahead).unwrap_or(today))
    } else {
        parse_month_day(t, today).or_else(|| parse_iso_date(t))
    }
}

/// The recurrence rule a cleaned token names, if any.
fn parse_recur(t: &str) -> Option<Rule> {
    match t {
        "daily" | "everyday" => Some(Rule::Daily),
        "weekdays" | "weekday" => Some(Rule::Weekdays),
        "weekly" => Some(Rule::Weekly),
        _ => None,
    }
}

/// The length a line types, if it does: the last duration token (`6h`,
/// `1h30m`, `45min`) of `line`, read as the parser reads it. A plugin parser
/// uses it to keep a typed length when it supplies the start itself.
///
/// # Example
///
/// ```
/// use diurna_core::quick::typed_duration;
///
/// assert_eq!(typed_duration("/sleep 6h, bad night"), Some(360));
/// assert_eq!(typed_duration("/sleep 11pm"), None);
/// ```
pub fn typed_duration(line: &str) -> Option<Minutes> {
    line.split_whitespace()
        .map(clean)
        .filter(|t| parse_range(t).is_none() && parse_time(t, None).is_none())
        .filter_map(|t| parse_item_dur(&t))
        .next_back()
}

/// Lower-cases a token and removes one trailing comma.
pub(crate) fn clean(raw: &str) -> String {
    let lower = raw.to_lowercase();
    lower.strip_suffix(',').unwrap_or(&lower).to_string()
}

/// Whether a cleaned token is a filler word (dropped before a data token).
fn is_filler(t: &str) -> bool {
    matches!(t, "at" | "from" | "to" | "for" | "on" | "until")
}

/// Whether token `idx` is a data token (or the variant's forced time).
fn next_is_data(idx: usize, toks: &[&str], variant: Variant) -> bool {
    let Some(raw) = toks.get(idx) else {
        return false;
    };
    variant.forced_time.is_some_and(|(i, _)| i == idx) || is_data_tok(&clean(raw))
}

/// The prototype's `isDataTok`; `t` must be lower-case.
fn is_data_tok(t: &str) -> bool {
    parse_time(t, None).is_some()
        || parse_range(t).is_some()
        || parse_item_dur(t).is_some()
        || weekday_index(t).is_some()
        || matches!(t, "today" | "tomorrow" | "tmr" | "tmrw")
}

/// The preset called `lower_name`, spelled as in the context: one whose name
/// is exactly `lower_name` if there is one, otherwise the last one that equals
/// it ignoring case (duplicates keep the last value, like the stored list).
fn find_preset(ctx: &QuickContext<'_>, lower_name: &str) -> Option<String> {
    ctx.presets
        .iter()
        .find(|p| **p == lower_name)
        .or_else(|| {
            ctx.presets
                .iter()
                .rev()
                .find(|p| p.to_lowercase() == lower_name)
        })
        .map(|p| (*p).to_string())
}

// ------------------------------------------------------------- bare hours

/// Variants that read a bare hour left in the title as a start time.
fn bare_hour_variants(base: &Scan<'_>, toks: &[&str], ctx: &QuickContext<'_>) -> Vec<Variant> {
    if !base.times.is_empty() {
        return Vec::new();
    }
    let Some((idx, hour)) = bare_hour_candidate(base, toks) else {
        return Vec::new();
    };
    hour_candidates(hour, ctx.ty.night)
        .into_iter()
        .map(|h| Variant {
            forced_time: Some((idx, h * 60)),
        })
        .collect()
}

/// The first title word that is a bare hour (0 to 23) and plausibly a time:
/// the last title word, or one directly after a filler word. Other numbers
/// are taken to be quantities ("call 2 people", "read 10 pages"). Returns the
/// token index and the hour.
fn bare_hour_candidate(base: &Scan<'_>, toks: &[&str]) -> Option<(usize, Minutes)> {
    let last = base.words.len().checked_sub(1)?;
    base.words
        .iter()
        .enumerate()
        .find_map(|(pos, &(idx, raw))| {
            let hour = parse_bare_hour(&clean(raw))?;
            let after_filler = idx
                .checked_sub(1)
                .and_then(|prev| toks.get(prev))
                .is_some_and(|prev| is_filler(&clean(prev)));
            (pos == last || after_filler).then_some((idx, hour))
        })
}

/// A one- or two-digit ASCII number from 0 to 23.
fn parse_bare_hour(t: &str) -> Option<Minutes> {
    let plain = (1..=2).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_digit());
    if !plain {
        return None;
    }
    t.parse().ok().filter(|&h| h <= 23)
}

/// 24-hour candidates for a bare hour, most plausible first. Hours 1 to 11
/// are am first from 7 on and pm first below, except that a night is pm first
/// throughout; 12 is noon then midnight.
fn hour_candidates(hour: Minutes, night: bool) -> Vec<Minutes> {
    match hour {
        0 | 13..=23 => vec![hour],
        12 => vec![12, 0],
        7..=11 if !night => vec![hour, hour + 12],
        _ => vec![hour + 12, hour],
    }
}

// ----------------------------------------------------------------- building

/// Start used for non-night items on a day other than today: 09:00.
const DEFAULT_START: Minutes = 9 * 60;
/// Latest default start on today (the next full hour is capped to it): 23:00.
const LAST_DEFAULT_START: Minutes = 23 * 60;

/// Turns a scan into a [`QuickParse`], filling in defaults.
fn build(s: &Scan<'_>, ctx: &QuickContext<'_>) -> QuickParse {
    let joined = s
        .words
        .iter()
        .map(|&(_, w)| w)
        .collect::<Vec<_>>()
        .join(" ");
    let preset = s
        .preset
        .clone()
        .or_else(|| find_preset(ctx, &joined.to_lowercase()));
    let date = s.date.unwrap_or(ctx.selected_date);
    let (until, until_warning) = resolve_until(s.until.as_deref(), s.recur, date, ctx);
    let start = s
        .times
        .first()
        .copied()
        .unwrap_or_else(|| default_start(ctx.ty.night, date, ctx));
    let dur = match s.times.get(1) {
        Some(&end) => wrapped_duration(start, end),
        None => s.dur.unwrap_or(ctx.ty.default_minutes),
    };
    let title = if joined.is_empty() {
        ctx.ty.label.clone()
    } else {
        capitalise(&joined)
    };
    let is_block = ctx.ty.type_id == BLOCK_TYPE_ID;
    let mut warnings = Vec::new();
    if s.open && !is_block {
        warnings.push(OPEN_IGNORED_WARNING.to_string());
    }
    warnings.extend(until_warning.map(str::to_owned));
    warnings.extend(s.warnings.iter().cloned());
    QuickParse {
        type_id: ctx.ty.type_id.clone(),
        title,
        date,
        start,
        dur,
        recur: s.recur,
        until,
        preset,
        words: s.words.iter().map(|&(_, w)| w.to_owned()).collect(),
        timed: !s.times.is_empty(),
        open: s.open && is_block,
        warnings,
    }
}

/// The end of the series `word` (the cleaned date word after `until`) names,
/// or the warning for why it is not used: no repeat, or before `start`. A
/// weekday is the next such day on or after `start`; any other word is read
/// as for the start date, except that an `M/D` that falls before `start` is
/// the one in the next year (`until 1/15` on a series from December).
fn resolve_until(
    word: Option<&str>,
    recur: Option<Rule>,
    start: Date,
    ctx: &QuickContext<'_>,
) -> (Option<Date>, Option<&'static str>) {
    let Some(word) = word else {
        return (None, None);
    };
    if recur.is_none() {
        return (None, Some(UNTIL_NEEDS_REPEAT_WARNING));
    }
    let day = if weekday_index(word).is_some() {
        parse_date_word(word, start)
    } else {
        parse_date_word(word, ctx.today)
    };
    let day = match day {
        Some(day) if day < start => next_year_month_day(word, ctx.today).or(Some(day)),
        other => other,
    };
    match day {
        Some(day) if day >= start => (Some(day), None),
        Some(_) => (None, Some(UNTIL_BEFORE_START_WARNING)),
        None => (None, None),
    }
}

/// The `M/D` word `t` in the year after `today`'s, if it is an `M/D` and a real
/// day there (29 Feb may not be).
fn next_year_month_day(t: &str, today: Date) -> Option<Date> {
    let next = Date::new(today.year().checked_add(1)?, 1, 1).ok()?;
    parse_month_day(t, next)
}

/// Minutes from `start` to the next `end` on the clock: an end at or before
/// the start is on the following day, so the result is in `1..=1440`.
fn wrapped_duration(start: Minutes, end: Minutes) -> Minutes {
    let d = end - start;
    if d <= 0 {
        d + MINUTES_PER_DAY
    } else {
        d
    }
}

/// The start used when the input has no time: a night at
/// [`NIGHT_DEFAULT_START`]; on today the next full hour (capped at 23:00);
/// otherwise 09:00.
fn default_start(night: bool, date: Date, ctx: &QuickContext<'_>) -> Minutes {
    if night {
        NIGHT_DEFAULT_START
    } else if date == ctx.today {
        let next_hour = (ctx.now_min.max(0) + 59) / 60 * 60;
        next_hour.min(LAST_DEFAULT_START)
    } else {
        DEFAULT_START
    }
}

/// Upper-cases the first character.
fn capitalise(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

// ------------------------------------------------------------------ tokens

/// Index of a weekday name (Monday is 0), as the prototype's `DAYMAP`.
fn weekday_index(t: &str) -> Option<i64> {
    Some(match t {
        "mon" | "monday" => 0,
        "tue" | "tues" | "tuesday" => 1,
        "wed" | "weds" | "wednesday" => 2,
        "thu" | "thur" | "thurs" | "thursday" => 3,
        "fri" | "friday" => 4,
        "sat" | "saturday" => 5,
        "sun" | "sunday" => 6,
        _ => return None,
    })
}

/// `M/D` with one or two digits each, in `today`'s year; `None` if it is not
/// a real calendar day.
fn parse_month_day(t: &str, today: Date) -> Option<Date> {
    let (m, d) = t.split_once('/')?;
    let ok = |s: &str| (1..=2).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
    if !ok(m) || !ok(d) {
        return None;
    }
    Date::new(today.year(), m.parse().ok()?, d.parse().ok()?).ok()
}

/// `YYYY-MM-DD` with exactly that digit layout; `None` if not a real day.
fn parse_iso_date(t: &str) -> Option<Date> {
    let b = t.as_bytes();
    let shaped = b.len() == 10
        && b.iter().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        });
    if shaped {
        Date::parse(t).ok()
    } else {
        None
    }
}

/// Whether a clock time is before or after noon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Meridiem {
    Am,
    Pm,
}

/// Splits a trailing `am|pm|a|p` off `s`.
fn split_meridiem(s: &str) -> (&str, Option<Meridiem>) {
    for (suffix, m) in [
        ("am", Meridiem::Am),
        ("pm", Meridiem::Pm),
        ("a", Meridiem::Am),
        ("p", Meridiem::Pm),
    ] {
        if let Some(head) = s.strip_suffix(suffix) {
            return (head, Some(m));
        }
    }
    (s, None)
}

/// The prototype's `parseTime`: `H`, `HH`, `H:MM` with an optional
/// `am|pm|a|p`. A bare number without a colon or meridiem (and no
/// `inherit`) is not a time. With a meridiem the hour must be 1 to 12.
fn parse_time(t: &str, inherit: Option<Meridiem>) -> Option<Minutes> {
    let (head, suffix) = split_meridiem(t);
    let (hour_str, min_str) = match head.split_once(':') {
        Some((h, m)) => (h, Some(m)),
        None => (head, None),
    };
    let digits = |s: &str, lens: std::ops::RangeInclusive<usize>| {
        lens.contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
    };
    if !digits(hour_str, 1..=2) || min_str.is_some_and(|m| !digits(m, 2..=2)) {
        return None;
    }
    let mut h: Minutes = hour_str.parse().ok()?;
    let mi: Minutes = min_str.map_or(Some(0), |m| m.parse().ok())?;
    let ap = suffix.or(inherit);
    if ap.is_none() && min_str.is_none() || mi > 59 {
        return None;
    }
    match ap {
        Some(m) => {
            if !(1..=12).contains(&h) {
                return None;
            }
            if m == Meridiem::Pm && h < 12 {
                h += 12;
            } else if m == Meridiem::Am && h == 12 {
                h = 0;
            }
        }
        None if h > 23 => return None,
        None => {}
    }
    Some(h * 60 + mi)
}

/// The prototype's `parseRange`: `start-end` where the end must be a valid
/// time on its own and the start may inherit its meridiem.
fn parse_range(t: &str) -> Option<(Minutes, Minutes)> {
    let (first, second) = t.split_once('-')?;
    if first.is_empty() || second.is_empty() || second.contains('-') {
        return None;
    }
    let b = parse_time(second, None)?;
    let end_ap = split_meridiem(second).1;
    let mut a = parse_time(first, None).or_else(|| parse_time(first, end_ap))?;
    let first_marked = first.contains(['a', 'p', ':']);
    if !first_marked && end_ap.is_some() && a > b {
        a = parse_time(first, Some(Meridiem::Am)).unwrap_or(a);
    }
    Some((a, b))
}

/// Durations above this many minutes are rejected so later arithmetic on
/// start plus duration cannot overflow.
const MAX_DUR: f64 = (i32::MAX / 2) as f64;

/// The length of an item a token types: [`parse_dur`], but not over a day,
/// the most the store accepts for an item. A longer one is not a length: the
/// token stays in the title, as any other word that is not one. (The task
/// line reads estimates with [`parse_dur`] and applies its own bounds.)
fn parse_item_dur(t: &str) -> Option<Minutes> {
    parse_dur(t).filter(|m| *m <= MINUTES_PER_DAY)
}

/// The prototype's `parseDur`: `[N[.N]h|hr|hrs|hour|hours][Nm|min|mins]`,
/// at least one part, rounded to whole minutes.
pub(crate) fn parse_dur(t: &str) -> Option<Minutes> {
    let mut rest = t;
    let mut total = 0.0_f64;
    let mut any = false;
    if let Some((value, after)) = take_decimal(rest) {
        if let Some(after_h) = after.strip_prefix('h') {
            total += value * 60.0;
            any = true;
            rest = strip_first_prefix(after_h, &["ours", "our", "rs", "r"]);
        }
    }
    if let Some((value, after)) = take_digits(rest) {
        if let Some(after_m) = after.strip_prefix('m') {
            total += value;
            any = true;
            rest = strip_first_prefix(after_m, &["ins", "in"]);
        }
    }
    let total = total.round();
    // Written so that NaN would also be rejected.
    if !any || !rest.is_empty() || total.is_nan() || total > MAX_DUR {
        return None;
    }
    Some(total as Minutes)
}

/// Strips the first of `prefixes` that `s` starts with, else returns `s`.
fn strip_first_prefix<'a>(s: &'a str, prefixes: &[&str]) -> &'a str {
    prefixes.iter().find_map(|p| s.strip_prefix(p)).unwrap_or(s)
}

/// Splits a leading run of ASCII digits, returning its value and the rest.
fn take_digits(s: &str) -> Option<(f64, &str)> {
    let end = s.bytes().take_while(u8::is_ascii_digit).count();
    if end == 0 {
        return None;
    }
    Some((s[..end].parse().ok()?, &s[end..]))
}

/// Like [`take_digits`] but also takes `.digits` when present.
fn take_decimal(s: &str) -> Option<(f64, &str)> {
    let int_end = s.bytes().take_while(u8::is_ascii_digit).count();
    if int_end == 0 {
        return None;
    }
    let frac_len = match s[int_end..].strip_prefix('.') {
        Some(f) => f.bytes().take_while(u8::is_ascii_digit).count(),
        None => 0,
    };
    let end = if frac_len > 0 {
        int_end + 1 + frac_len
    } else {
        int_end
    };
    Some((s[..end].parse().ok()?, &s[end..]))
}
