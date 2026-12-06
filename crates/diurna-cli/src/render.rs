//! The human output: days, todo lists and one-line confirmations.

use diurna_api::dto::{OccurrenceDto, QuickReadingDto, SearchHitDto, TaskFieldsDto, TodoDto};
use diurna_core::{fmt_dur, fmt_range, Date, Weekday};

use crate::ids::short_id;

/// The text printed for a day with nothing in it.
const NOTHING_PLANNED: &str = "  Nothing planned.";

/// `Thu`.
fn weekday_abbr(day: Weekday) -> &'static str {
    match day {
        Weekday::Mon => "Mon",
        Weekday::Tue => "Tue",
        Weekday::Wed => "Wed",
        Weekday::Thu => "Thu",
        Weekday::Fri => "Fri",
        Weekday::Sat => "Sat",
        Weekday::Sun => "Sun",
    }
}

/// `Dec`.
fn month_abbr(month: u8) -> &'static str {
    const NAMES: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    NAMES
        .get(usize::from(month).wrapping_sub(1))
        .copied()
        .unwrap_or("???")
}

/// `Thu, Dec 3`.
pub fn date_short(date: Date) -> String {
    format!(
        "{}, {} {}",
        weekday_abbr(date.weekday()),
        month_abbr(date.month()),
        date.day()
    )
}

/// `Thu, Dec 3, 2026`.
pub fn date_long(date: Date) -> String {
    format!("{}, {}", date_short(date), date.year())
}

/// The label of an item type: empty for the plain event, else the part of the
/// id after the slash (`core/block` is `block`).
pub fn type_label(type_id: &str) -> &str {
    if type_id == "core/event" {
        return "";
    }
    type_id.split_once('/').map_or(type_id, |(_, local)| local)
}

/// Pads `text` with spaces to `width` characters.
fn pad(text: &str, width: usize) -> String {
    let len = text.chars().count();
    format!("{text}{}", " ".repeat(width.saturating_sub(len)))
}

/// One day: its heading and its occurrences sorted by start, with the time,
/// title, type, notes and short id (the last column, which commands take back)
/// in aligned columns. `occurrences` are the ones to
/// show under `date` (those of an earlier day are the tail of a night or a
/// long item and say where they began).
pub fn day_block(date: Date, occurrences: &[OccurrenceDto]) -> String {
    let mut text = format!("{}\n", date_long(date));
    if occurrences.is_empty() {
        text.push_str(NOTHING_PLANNED);
        text.push('\n');
        return text;
    }
    let mut sorted: Vec<&OccurrenceDto> = occurrences.iter().collect();
    sorted.sort_by_key(|o| (o.date, o.planned.start));
    struct Row {
        time: String,
        title: String,
        kind: String,
        notes: String,
        id: String,
    }
    let rows: Vec<Row> = sorted
        .iter()
        .map(|o| {
            let mut notes = Vec::new();
            if o.date != date {
                notes.push(format!("(from {})", weekday_abbr(o.date.weekday())));
            }
            if o.recurring {
                notes.push("repeats".to_owned());
            }
            if let Some(actual) = o.actual {
                notes.push(format!("(actual {})", fmt_range(actual.start, actual.end)));
            }
            Row {
                time: fmt_range(o.planned.start, o.planned.end),
                title: o.title.clone(),
                kind: type_label(&o.type_id).to_owned(),
                notes: notes.join("  "),
                id: short_id(&o.item_id),
            }
        })
        .collect();
    let width = |f: fn(&Row) -> &str| rows.iter().map(|r| f(r).chars().count()).max().unwrap_or(0);
    let (time_w, title_w) = (width(|r| &r.time), width(|r| &r.title));
    let (kind_w, notes_w) = (width(|r| &r.kind), width(|r| &r.notes));
    for row in &rows {
        let mut line = format!("  {}  {}", pad(&row.time, time_w), pad(&row.title, title_w));
        // A column nobody fills takes no room.
        if kind_w > 0 {
            line.push_str(&format!("  {}", pad(&row.kind, kind_w)));
        }
        if notes_w > 0 {
            line.push_str(&format!("  {}", pad(&row.notes, notes_w)));
        }
        line.push_str(&format!("  {}\n", row.id));
        text.push_str(&line);
    }
    text
}

/// A todo's text with what is known about it: `Write report  due Fri, Dec 4
/// !high  1h 30m`.
pub fn task_text(
    text: &str,
    due: Option<Date>,
    priority: Option<&str>,
    estimate_min: Option<u32>,
) -> String {
    let mut line = text.to_owned();
    if let Some(due) = due {
        line.push_str(&format!("  due {}", date_short(due)));
    }
    if let Some(priority) = priority {
        line.push_str(&format!("  !{priority}"));
    }
    if let Some(minutes) = estimate_min {
        line.push_str("  ");
        line.push_str(&fmt_dur(i32::try_from(minutes).unwrap_or(i32::MAX)));
    }
    line
}

/// The todo as `task_text` shows it.
pub fn todo_text(todo: &TodoDto) -> String {
    task_text(
        &todo.text,
        todo.due,
        todo.priority.as_deref(),
        todo.estimate_min,
    )
}

/// The fields of a `/todo` reading as `task_text` shows them.
fn fields_text(fields: &TaskFieldsDto) -> String {
    let due = fields.due.as_deref().and_then(|d| Date::parse(d).ok());
    task_text(
        &fields.text,
        due,
        fields.priority.as_deref(),
        fields.estimate_min,
    )
}

/// The todo as the line `Added todo:` says it.
pub fn added_todo(todo: &TodoDto) -> String {
    format!("Added todo: {}", todo_text(todo))
}

/// The todos as a tree, creation order, two spaces per level, each line
/// followed by the todo's short id in a column of its own. A todo whose
/// parent is not among `todos` (it is done and hidden, say) is shown at the
/// top. Empty is `No open todos.` (`No todos.` when `all`).
pub fn todo_tree(todos: &[TodoDto], all: bool) -> String {
    let shown: Vec<&TodoDto> = todos.iter().filter(|t| all || !t.done).collect();
    if shown.is_empty() {
        return if all {
            "No todos.\n"
        } else {
            "No open todos.\n"
        }
        .to_owned();
    }
    let is_shown = |id: &str| shown.iter().any(|t| t.id == id);
    let mut lines: Vec<(String, String)> = Vec::new();
    let roots = shown
        .iter()
        .filter(|t| t.parent_id.as_deref().is_none_or(|p| !is_shown(p)));
    for root in roots {
        push_todo(&mut lines, &shown, root, 0);
    }
    let width = lines
        .iter()
        .map(|(l, _)| l.chars().count())
        .max()
        .unwrap_or(0);
    lines
        .iter()
        .map(|(line, id)| format!("{}  {id}\n", pad(line, width)))
        .collect()
}

/// Appends `todo` and, indented, its children, each as its line and short id.
fn push_todo(lines: &mut Vec<(String, String)>, shown: &[&TodoDto], todo: &TodoDto, depth: usize) {
    let mark = if todo.done { "[x]" } else { "[ ]" };
    lines.push((
        format!("{}{mark} {}", "  ".repeat(depth), todo_text(todo)),
        short_id(&todo.id),
    ));
    for child in shown
        .iter()
        .filter(|t| t.parent_id.as_deref() == Some(todo.id.as_str()))
    {
        // A cycle is impossible (the store refuses one) and the depth is
        // capped at 32 levels, so this ends.
        push_todo(lines, shown, child, depth + 1);
    }
}

/// An item as `edit` reports it.
pub struct Shown {
    /// The title.
    pub title: String,
    /// The day; `None` for every day of a series.
    pub date: Option<Date>,
    /// Start, minutes from midnight.
    pub start: i32,
    /// Duration in minutes.
    pub dur: i32,
}

/// `Gym, Thu, Dec 10, 3–4pm`, or `Gym, every day, 3–4pm`.
pub fn edited_item(item: &Shown) -> String {
    let when = item.date.map_or_else(|| "every day".to_owned(), date_short);
    format!(
        "{}, {when}, {}",
        item.title,
        fmt_range(item.start, item.start.saturating_add(item.dur))
    )
}

/// `Standup, from Fri, Dec 11 on, 10–10:30am`: an `edit --following`.
pub fn edited_following(item: &Shown) -> String {
    let from = item
        .date
        .map_or_else(String::new, |d| format!("from {} on", date_short(d)));
    format!(
        "{}, {from}, {}",
        item.title,
        fmt_range(item.start, item.start.saturating_add(item.dur))
    )
}

/// `Moved Standup to start on Mon, Dec 14 (9–9:30am, repeats daily)`.
pub fn series_moved(title: &str, date: Date, start: i32, dur: i32, rule: &str) -> String {
    format!(
        "Moved {title} to start on {} ({}, repeats {rule})\n",
        date_short(date),
        fmt_range(start, start.saturating_add(dur))
    )
}

/// What a quick-add reading is, in words: `Gym, Thu, Dec 10, 3–4pm, block,
/// repeats weekly`, or `todo: Write report  due Fri, Dec 4`.
pub fn reading_summary(reading: &QuickReadingDto) -> String {
    if let Some(todo) = &reading.todo {
        return format!("todo: {}", fields_text(todo));
    }
    let mut parts = vec![reading.title.clone()];
    if let Ok(date) = Date::parse(&reading.date) {
        parts.push(date_short(date));
    }
    parts.push(fmt_range(
        reading.start_min,
        reading.start_min.saturating_add(reading.dur_min),
    ));
    let label = type_label(&reading.type_id);
    if !label.is_empty() {
        parts.push(label.to_owned());
    }
    if let Some(recur) = &reading.recur {
        parts.push(format!("repeats {recur}"));
    }
    parts.join(", ")
}

/// Search hits, one line each in the order the api returns them: an item as
/// `Thu, Dec 10, 2026  3–4pm  Gym  a1b2c3d4` (a note that matched adds
/// `note: <snippet>` before the id), a todo as `[ ] Pack the gym bag
/// a1b2c3d4`. Empty is `No matches.`
pub fn search_hits(hits: &[SearchHitDto]) -> String {
    if hits.is_empty() {
        return "No matches.\n".to_owned();
    }
    let mut text = String::new();
    for hit in hits {
        match hit {
            SearchHitDto::Item(item) => {
                text.push_str(&format!(
                    "{}  {}  {}",
                    date_long(item.date),
                    fmt_range(item.start_min, item.start_min.saturating_add(item.dur_min)),
                    item.title
                ));
                if let Some(note) = &item.note {
                    // A snippet can span lines; a hit stays on one.
                    let snippet = note.text.split_whitespace().collect::<Vec<_>>().join(" ");
                    text.push_str(&format!("  note: {snippet}"));
                }
                text.push_str(&format!("  {}\n", short_id(&item.item_id)));
            }
            SearchHitDto::Todo(hit) => {
                let mark = if hit.todo.done { "[x]" } else { "[ ]" };
                text.push_str(&format!(
                    "{mark} {}  {}\n",
                    hit.todo.text,
                    short_id(&hit.todo.id)
                ));
            }
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use diurna_core::Span;

    fn d(s: &str) -> Date {
        Date::parse(s).expect("date")
    }

    fn occurrence(date: &str, title: &str, type_id: &str, start: i32, end: i32) -> OccurrenceDto {
        OccurrenceDto {
            item_id: title.to_lowercase().replace(' ', "-"),
            date: d(date),
            title: title.to_owned(),
            type_id: type_id.to_owned(),
            planned: Span::new(start, end),
            recurring: false,
            actual: None,
            detached_from: None,
        }
    }

    #[test]
    fn dates_read_like_the_prototype() {
        assert_eq!(date_long(d("2026-12-03")), "Thu, Dec 3, 2026");
        assert_eq!(date_short(d("2026-01-31")), "Sat, Jan 31");
    }

    #[test]
    fn type_labels() {
        assert_eq!(type_label("core/event"), "");
        assert_eq!(type_label("core/block"), "block");
        assert_eq!(type_label("core-sleep/night"), "night");
        assert_eq!(type_label("odd"), "odd");
    }

    #[test]
    fn a_day_shows_the_tail_of_a_night_actuals_and_repeats() {
        let mut deep = occurrence("2026-12-03", "Deep work", "core/block", 540, 720);
        deep.recurring = true;
        let mut gym = occurrence("2026-12-03", "Gym", "core/event", 1080, 1140);
        gym.actual = Some(Span::new(1090, 1140));
        let occurrences = vec![
            gym,
            deep,
            occurrence("2026-12-03", "Standup", "core/event", 420, 470),
            occurrence("2026-12-02", "Sleep", "core-sleep/night", 1410, 1860),
        ];

        let text = day_block(d("2026-12-03"), &occurrences);

        assert_eq!(
            text,
            "Thu, Dec 3, 2026\n\
             \x20 11:30pm–7am  Sleep      night  (from Wed)         sleep\n\
             \x20 7–7:50am     Standup                              standup\n\
             \x20 9am–12pm     Deep work  block  repeats            deepwork\n\
             \x20 6–7pm        Gym               (actual 6:10–7pm)  gym\n"
        );
    }

    #[test]
    fn a_day_without_a_type_column_does_not_leave_a_gap() {
        let mut gym = occurrence("2026-12-03", "Gym", "core/event", 1080, 1140);
        gym.recurring = true;
        let text = day_block(d("2026-12-03"), &[gym]);
        assert_eq!(text, "Thu, Dec 3, 2026\n  6–7pm  Gym  repeats  gym\n");
    }

    #[test]
    fn a_day_prints_only_the_first_eight_characters_of_a_real_id() {
        let mut gym = occurrence("2026-12-03", "Gym", "core/event", 1080, 1140);
        gym.item_id = "a1b2c3d4-e5f6-4789-8abc-def012345678".to_owned();
        assert_eq!(
            day_block(d("2026-12-03"), &[gym]),
            "Thu, Dec 3, 2026\n  6–7pm  Gym  a1b2c3d4\n"
        );
    }

    #[test]
    fn an_empty_day_says_nothing_is_planned() {
        assert_eq!(
            day_block(d("2026-12-03"), &[]),
            "Thu, Dec 3, 2026\n  Nothing planned.\n"
        );
    }

    fn todo(id: &str, text: &str, done: bool, parent: Option<&str>) -> TodoDto {
        TodoDto {
            id: id.to_owned(),
            text: text.to_owned(),
            done,
            link: None,
            parent_id: parent.map(str::to_owned),
            due: None,
            priority: None,
            estimate_min: None,
            done_at: None,
        }
    }

    #[test]
    fn the_todo_tree_nests_and_promotes_orphans() {
        let mut report = todo("a", "Write report", false, None);
        report.due = Some(d("2026-12-04"));
        report.priority = Some("high".into());
        report.estimate_min = Some(90);
        let todos = vec![
            report,
            todo("b", "Outline", false, Some("a")),
            todo("c", "Buy milk", true, None),
            todo("d", "Done parent", true, None),
            todo("e", "Open child of a done parent", false, Some("d")),
        ];

        assert_eq!(
            todo_tree(&todos, false),
            "[ ] Write report  due Fri, Dec 4  !high  1h 30m  a\n\
             \x20 [ ] Outline                                    b\n\
             [ ] Open child of a done parent                  e\n"
        );
        assert_eq!(
            todo_tree(&todos, true),
            "[ ] Write report  due Fri, Dec 4  !high  1h 30m  a\n\
             \x20 [ ] Outline                                    b\n\
             [x] Buy milk                                     c\n\
             [x] Done parent                                  d\n\
             \x20 [ ] Open child of a done parent                e\n"
        );
        assert_eq!(todo_tree(&[], false), "No open todos.\n");
    }

    #[test]
    fn a_reading_is_summarised_with_its_date_range_type_and_repeat() {
        let reading = QuickReadingDto {
            type_id: "core/block".into(),
            title: "Deep work".into(),
            date: "2026-12-10".into(),
            start_min: 900,
            dur_min: 60,
            recur: Some("weekly".into()),
            ..QuickReadingDto::default()
        };
        assert_eq!(
            reading_summary(&reading),
            "Deep work, Thu, Dec 10, 3–4pm, block, repeats weekly"
        );
    }
}
