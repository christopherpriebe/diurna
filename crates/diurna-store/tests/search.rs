//! Integration tests for search (`search_*`).

mod common;

use common::{assert_search_row_map, d, new_item, search_index_map, series};
use diurna_core::{Rule, Span};
use diurna_store::{
    CoveringLink, EditScope, ItemEdit, ItemHit, ItemHitKind, NewTask, SearchHit, Store, TaskFields,
    TextRange, TodoHit, TodoLink,
};

const TODAY: &str = "2026-10-11"; // a Sunday

fn items(hits: &[SearchHit]) -> Vec<&ItemHit> {
    hits.iter()
        .filter_map(|h| match h {
            SearchHit::Item(i) => Some(i),
            SearchHit::Todo(_) => None,
        })
        .collect()
}

fn todos(hits: &[SearchHit]) -> Vec<&TodoHit> {
    hits.iter()
        .filter_map(|h| match h {
            SearchHit::Todo(t) => Some(t),
            SearchHit::Item(_) => None,
        })
        .collect()
}

fn find(s: &Store, q: &str) -> Vec<SearchHit> {
    s.search(q, d(TODAY)).unwrap()
}

/// `(title, date)` of every item hit, in order.
fn item_dates(s: &Store, q: &str) -> Vec<(String, String)> {
    items(&find(s, q))
        .iter()
        .map(|i| (i.title.clone(), i.date.to_string()))
        .collect()
}

fn range(start: usize, end: usize) -> TextRange {
    TextRange { start, end }
}

/// Creates a one-off 30-minute event at 10:00 on 2026-10-20 and returns its id.
fn event(s: &mut Store, title: &str) -> String {
    s.create_item(&new_item(title, "2026-10-20", 600, 30))
        .unwrap()
}

/// Creates the 2-hour "Deep work" block on 2026-10-13 and returns its id.
fn deep_work(s: &mut Store) -> String {
    s.create_item(&new_item("Deep work", "2026-10-13", 540, 120))
        .unwrap()
}

/// Number of rows in the search index, optionally only those where `cond` holds.
fn index_rows(s: &Store, cond: &str) -> i64 {
    s.conn()
        .query_row(
            &format!("SELECT COUNT(*) FROM search_fts WHERE {cond}"),
            [],
            |r| r.get(0),
        )
        .unwrap()
}

/// The text of every index row of `kind` for the item or todo `ref_id`, sorted.
fn index_texts(s: &Store, kind: &str, ref_id: &str) -> Vec<String> {
    s.conn()
        .prepare("SELECT text FROM search_fts WHERE kind = ?1 AND ref_id = ?2 ORDER BY text")
        .unwrap()
        .query_map([kind, ref_id], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

#[test]
fn search_fts_with_trigram_is_available() {
    let s = Store::open_in_memory().unwrap();
    assert_eq!(index_rows(&s, "1"), 0);
}

#[test]
fn search_matches_one_off_title_with_highlight() {
    let mut s = Store::open_in_memory().unwrap();
    let id = event(&mut s, "Dentist appointment");
    s.create_item(&new_item("Gym", "2026-10-20", 700, 30))
        .unwrap();

    let hits = find(&s, "  APPOINT ");
    let [SearchHit::Item(hit)] = hits.as_slice() else {
        panic!("expected one item hit, got {hits:?}");
    };
    assert_eq!(hit.item_id, id);
    assert_eq!(hit.date, d("2026-10-20"));
    assert_eq!(hit.kind, ItemHitKind::OneOff);
    assert_eq!(hit.title_match, Some(range(8, 15)));
    assert_eq!(hit.note, None);
    assert_eq!((hit.start_min, hit.dur_min), (600, 30));
}

#[test]
fn search_empty_or_blank_query_finds_nothing() {
    let mut s = Store::open_in_memory().unwrap();
    event(&mut s, "Gym");
    s.add_todo("gym bag").unwrap();
    assert!(find(&s, "").is_empty());
    assert!(find(&s, "   \t\n").is_empty());
    assert!(find(&s, "zzzz").is_empty());
}

#[test]
fn search_one_off_note_gives_snippet() {
    let mut s = Store::open_in_memory().unwrap();
    let id = event(&mut s, "Call");
    s.set_note(&id, None, "Ask about the\n\n   invoice from March")
        .unwrap();

    let hits = find(&s, "Invoice");
    let item = items(&hits)[0];
    assert_eq!(item.title_match, None);
    let note = item.note.as_ref().unwrap();
    assert_eq!(note.text, "Ask about the invoice from March");
    assert_eq!(note.highlight, range(14, 21));
}

#[test]
fn search_series_title_hits_next_occurrence() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s
        .create_item(&series("Gym", "2026-10-05", Rule::Weekly, None))
        .unwrap();

    let hits = find(&s, "gym");
    let item = items(&hits)[0];
    assert_eq!(item.item_id, id);
    // Monday 2026-10-05 weekly: next from Sunday the 11th is the 12th.
    assert_eq!(item.date, d("2026-10-12"));
    assert_eq!(
        item.kind,
        ItemHitKind::Series {
            rule: Rule::Weekly,
            upcoming: true
        }
    );
    assert_eq!(hits.len(), 1);
}

#[test]
fn search_one_off_hit_says_whether_it_has_an_actual() {
    let mut s = Store::open_in_memory().unwrap();
    let id = event(&mut s, "Standup");
    assert!(!items(&find(&s, "standup"))[0].has_actual);

    s.set_actual(&id, d("2026-10-20"), Span::new(605, 640))
        .unwrap();
    assert!(items(&find(&s, "standup"))[0].has_actual);

    s.clear_actual(&id, d("2026-10-20")).unwrap();
    assert!(!items(&find(&s, "standup"))[0].has_actual);
}

#[test]
fn search_series_hit_has_an_actual_only_if_its_own_occurrence_has() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s
        .create_item(&series("Gym", "2026-10-05", Rule::Weekly, None))
        .unwrap();
    // The hit points at the next occurrence, Mon 2026-10-12. An actual on
    // another occurrence does not count.
    s.set_actual(&id, d("2026-10-19"), Span::new(540, 600))
        .unwrap();
    s.set_actual(&id, d("2026-10-05"), Span::new(540, 600))
        .unwrap();
    assert!(!items(&find(&s, "gym"))[0].has_actual);

    s.set_actual(&id, d("2026-10-12"), Span::new(540, 600))
        .unwrap();
    let hits = find(&s, "gym");
    let item = items(&hits)[0];
    assert_eq!(item.date, d("2026-10-12"));
    assert!(item.has_actual);
}

#[test]
fn search_day_note_hit_has_the_actual_of_its_own_day() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s
        .create_item(&series("Gym", "2026-10-05", Rule::Weekly, None))
        .unwrap();
    s.set_note(&id, Some(d("2026-10-12")), "leg day").unwrap();
    s.set_note(&id, Some(d("2026-10-19")), "leg press").unwrap();
    s.set_actual(&id, d("2026-10-19"), Span::new(540, 600))
        .unwrap();

    let hits = find(&s, "leg");
    let flags: Vec<(String, bool)> = items(&hits)
        .iter()
        .map(|i| (i.date.to_string(), i.has_actual))
        .collect();
    assert_eq!(
        flags,
        [
            ("2026-10-12".to_string(), false),
            ("2026-10-19".to_string(), true)
        ]
    );
}

#[test]
fn search_finished_series_hits_last_occurrence() {
    let mut s = Store::open_in_memory().unwrap();
    s.create_item(&series(
        "Course",
        "2026-09-01",
        Rule::Daily,
        Some("2026-09-10"),
    ))
    .unwrap();
    let hits = find(&s, "course");
    let item = items(&hits)[0];
    assert_eq!(item.date, d("2026-09-10"));
    assert_eq!(
        item.kind,
        ItemHitKind::Series {
            rule: Rule::Daily,
            upcoming: false
        }
    );
}

#[test]
fn search_finds_a_series_that_ended_over_400_days_ago() {
    let mut s = Store::open_in_memory().unwrap();
    s.create_item(&series(
        "Old stub",
        "2024-01-01",
        Rule::Daily,
        Some("2024-01-10"),
    ))
    .unwrap();
    let hits = find(&s, "stub");
    let item = items(&hits)[0];
    assert_eq!(item.date, d("2024-01-10"));
    assert_eq!(
        item.kind,
        ItemHitKind::Series {
            rule: Rule::Daily,
            upcoming: false
        }
    );
}

#[test]
fn search_finds_a_series_that_starts_over_400_days_ahead() {
    let mut s = Store::open_in_memory().unwrap();
    s.create_item(&series("Far plan", "2029-03-05", Rule::Weekly, None))
        .unwrap();
    let hits = find(&s, "far plan");
    let item = items(&hits)[0];
    assert_eq!(item.date, d("2029-03-05"));
    assert_eq!(
        item.kind,
        ItemHitKind::Series {
            rule: Rule::Weekly,
            upcoming: true
        }
    );
}

#[test]
fn search_series_note_hits_once_at_next_occurrence() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s
        .create_item(&series("Gym", "2026-10-05", Rule::Weekly, None))
        .unwrap();
    s.set_note(&id, None, "bring a towel").unwrap();

    let hits = find(&s, "towel");
    let item = items(&hits)[0];
    assert_eq!(hits.len(), 1);
    assert_eq!(item.date, d("2026-10-12"));
    assert_eq!(item.title_match, None);
    assert_eq!(item.note.as_ref().unwrap().highlight, range(8, 13));
}

#[test]
fn search_day_note_hits_that_day_and_skipped_day_is_excluded() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s
        .create_item(&series("Gym", "2026-10-05", Rule::Weekly, None))
        .unwrap();
    s.set_note(&id, Some(d("2026-10-12")), "leg day").unwrap();
    s.set_note(&id, Some(d("2026-10-19")), "also legs").unwrap();

    assert_eq!(
        item_dates(&s, "leg"),
        [
            ("Gym".into(), "2026-10-12".into()),
            ("Gym".into(), "2026-10-19".into())
        ]
    );
    let hits = find(&s, "leg day");
    let item = items(&hits)[0];
    assert_eq!(item.kind, ItemHitKind::DayNote);
    assert_eq!(item.date, d("2026-10-12"));

    s.skip(&id, d("2026-10-12")).unwrap();
    assert_eq!(item_dates(&s, "leg"), [("Gym".into(), "2026-10-19".into())]);
    // A day note left behind on a day that no longer occurs is never a hit,
    // even if the store keeps the row.
    s.conn()
        .execute(
            "INSERT OR REPLACE INTO item_notes (item_id, date, body) VALUES (?1, '2026-10-12', 'leg day')",
            [&id],
        )
        .unwrap();
    assert_eq!(item_dates(&s, "leg day"), []);
}

#[test]
fn search_series_with_title_and_day_note_gives_both_hits() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s
        .create_item(&series("Gym", "2026-10-05", Rule::Weekly, None))
        .unwrap();
    s.set_note(&id, Some(d("2026-10-19")), "gym with Sam")
        .unwrap();
    let hits = find(&s, "gym");
    let found = items(&hits);
    assert_eq!(found.len(), 2);
    assert_eq!(
        found[0].kind,
        ItemHitKind::Series {
            rule: Rule::Weekly,
            upcoming: true
        }
    );
    assert_eq!(found[0].date, d("2026-10-12"));
    assert_eq!(found[1].kind, ItemHitKind::DayNote);
    assert_eq!(found[1].date, d("2026-10-19"));
    assert_eq!(found[1].title_match, Some(range(0, 3)));
}

#[test]
fn search_orders_upcoming_ascending_then_past_descending_then_todos() {
    let mut s = Store::open_in_memory().unwrap();
    for (title, date) in [
        ("x past old", "2026-09-01"),
        ("x future late", "2026-12-01"),
        ("x past recent", "2026-10-10"),
        ("x today", TODAY),
        ("x future soon", "2026-10-12"),
    ] {
        s.create_item(&new_item(title, date, 600, 30)).unwrap();
    }
    let first = s.add_todo("x todo one").unwrap();
    s.add_todo("unrelated").unwrap();
    s.add_todo("x todo two").unwrap();

    let hits = find(&s, "x ");
    let titles: Vec<String> = hits
        .iter()
        .map(|h| match h {
            SearchHit::Item(i) => i.title.clone(),
            SearchHit::Todo(t) => t.todo.text.clone(),
        })
        .collect();
    assert_eq!(
        titles,
        [
            "x today",
            "x future soon",
            "x future late",
            "x past recent",
            "x past old",
            "x todo one",
            "x todo two"
        ]
    );
    assert_eq!(todos(&hits)[0].todo.id, first);
}

#[test]
fn search_todo_carries_link_and_done_flag() {
    let mut s = Store::open_in_memory().unwrap();
    let block = deep_work(&mut s);
    let linked = s
        .add_todo_to_block("Write report", &block, d("2026-10-13"))
        .unwrap();
    let inbox = s.add_todo("Write letters").unwrap();
    s.set_todo_done(&inbox, true, 1_000).unwrap();

    let hits = find(&s, "WRITE");
    let found = todos(&hits);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].todo.id, linked);
    let link = found[0].todo.link.as_ref().unwrap();
    assert_eq!(
        (link.item_id.as_str(), link.date),
        (block.as_str(), d("2026-10-13"))
    );
    assert_eq!(found[0].text_match, range(0, 5));
    assert!(!found[0].todo.done);
    assert!(found[1].todo.done);
    assert_eq!(found[1].todo.link, None);
}

#[test]
fn search_short_queries_scan_without_index() {
    let mut s = Store::open_in_memory().unwrap();
    let id = event(&mut s, "Xylophone");
    s.set_note(&id, None, "50% done_ok").unwrap();
    s.add_todo("Ça va").unwrap();
    s.add_todo("plain").unwrap();

    // One character, either case.
    assert_eq!(item_dates(&s, "x").len(), 1);
    assert_eq!(item_dates(&s, "X").len(), 1);
    // Two characters, matching the middle of a word.
    assert_eq!(item_dates(&s, "yl").len(), 1);
    // `%` and `_` are matched as plain characters.
    assert_eq!(item_dates(&s, "%").len(), 1);
    assert_eq!(item_dates(&s, "_o").len(), 1);
    assert_eq!(item_dates(&s, "_x").len(), 0);
    assert_eq!(item_dates(&s, "%x").len(), 0);
    // Non-ASCII case folding, in a todo.
    let hits = find(&s, "ça");
    assert_eq!(todos(&hits).len(), 1);
    assert_eq!(todos(&find(&s, "ÇA")).len(), 1);
    assert_eq!(todos(&find(&s, "a")).len(), 2);
}

#[test]
fn search_short_query_scan_handles_series_with_and_without_matches() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = s
        .create_item(&series("Gym", "2026-10-05", Rule::Weekly, None))
        .unwrap();
    s.set_note(&gym, Some(d("2026-10-19")), "xy").unwrap();
    // Nothing in this series contains "xy"; it is scanned but gives no hit.
    s.create_item(&series("Yoga", "2026-10-06", Rule::Daily, None))
        .unwrap();

    assert_eq!(item_dates(&s, "xy"), [("Gym".into(), "2026-10-19".into())]);
    assert_eq!(item_dates(&s, "yo").len(), 1);
    assert_eq!(items(&find(&s, "yo"))[0].title, "Yoga");
}

#[test]
fn search_is_case_insensitive_and_substring() {
    let mut s = Store::open_in_memory().unwrap();
    let id = event(&mut s, "Quarterly Review");
    s.set_note(&id, None, "Prepare SLIDES").unwrap();
    for q in [
        "quarterly",
        "QUARTERLY",
        "terly rev",
        "view",
        "slides",
        "pare sl",
    ] {
        assert_eq!(find(&s, q).len(), 1, "query {q:?}");
    }
    assert!(find(&s, "reviewed").is_empty());
    // Quotes and FTS syntax in the query are plain text.
    assert!(find(&s, "\"quarterly\" OR gym*").is_empty());
    s.add_todo("say \"hello\" AND NOT bye").unwrap();
    assert_eq!(find(&s, "\"hello\" AND NOT").len(), 1);
}

#[test]
fn search_unicode_snippets_count_characters() {
    let mut s = Store::open_in_memory().unwrap();
    let id = event(&mut s, "Ärztin");
    let before = "ä".repeat(40);
    let after = "ö".repeat(80);
    s.set_note(&id, None, &format!("{before}  Überraschung\t{after}"))
        .unwrap();

    let hits = find(&s, "überraschung");
    let item = items(&hits)[0];
    let note = item.note.as_ref().unwrap();
    assert!(note.text.starts_with('…') && note.text.ends_with('…'));
    // 30 before, the 12-character match, 60 after, two ellipses; the two
    // spaces around are collapsed, so 29 'ä' + ' ' make up the 30.
    assert_eq!(note.text.chars().count(), 30 + 12 + 60 + 2);
    let r = note.highlight;
    let marked: String = note
        .text
        .chars()
        .skip(r.start)
        .take(r.end - r.start)
        .collect();
    assert_eq!(marked, "Überraschung");

    let hits = find(&s, "ÄRZT");
    assert_eq!(items(&hits)[0].title_match, Some(range(0, 4)));
}

#[test]
fn search_snippet_without_cut_has_no_ellipsis() {
    let mut s = Store::open_in_memory().unwrap();
    let id = event(&mut s, "A");
    s.set_note(&id, None, "short note").unwrap();
    let hits = find(&s, "note");
    let note = items(&hits)[0].note.clone().unwrap();
    assert_eq!(note.text, "short note");
    assert_eq!(note.highlight, range(6, 10));
}

#[test]
fn search_index_follows_title_updates_and_deletes() {
    let mut s = Store::open_in_memory().unwrap();
    let id = event(&mut s, "Plumber");
    assert_eq!(find(&s, "plumber").len(), 1);

    s.update_item(
        &id,
        &ItemEdit {
            title: Some("Electrician".into()),
            ..ItemEdit::default()
        },
    )
    .unwrap();
    assert!(find(&s, "plumber").is_empty());
    assert_eq!(find(&s, "electric").len(), 1);
    // The index holds the new title and one row for the item, not the old one.
    assert_eq!(index_texts(&s, "title", &id), ["Electrician"]);
    assert_eq!(index_rows(&s, "1"), 1);

    s.set_note(&id, None, "rewire kitchen").unwrap();
    assert_eq!(index_texts(&s, "note", &id), ["rewire kitchen"]);
    s.set_note(&id, None, "rewire bathroom").unwrap();
    assert!(find(&s, "kitchen").is_empty());
    assert_eq!(find(&s, "bathroom").len(), 1);
    assert_eq!(index_texts(&s, "note", &id), ["rewire bathroom"]);
    assert_eq!(index_rows(&s, "1"), 2, "a title and a note");
    s.set_note(&id, None, "").unwrap();
    assert!(find(&s, "bathroom").is_empty());

    s.set_note(&id, None, "rewire hall").unwrap();
    s.delete_item(&id).unwrap();
    assert!(find(&s, "electric").is_empty());
    assert!(find(&s, "hall").is_empty());
    assert_eq!(
        index_rows(&s, "1"),
        0,
        "cascaded note rows are gone from the index too"
    );
}

#[test]
fn search_index_follows_todo_edits_and_deletes() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s.add_todo("Water plants").unwrap();
    assert_eq!(find(&s, "plants").len(), 1);
    s.set_todo_text(&id, "Feed the cat").unwrap();
    assert!(find(&s, "plants").is_empty());
    assert_eq!(find(&s, "cat").len(), 1);
    // One row for the todo, with the new text.
    assert_eq!(index_texts(&s, "todo", &id), ["Feed the cat"]);
    assert_eq!(index_rows(&s, "1"), 1);
    s.set_todo_done(&id, true, 1_000).unwrap();
    assert!(todos(&find(&s, "feed"))[0].todo.done);
    s.delete_todo(&id).unwrap();
    assert!(find(&s, "feed").is_empty());

    let a = s.add_todo("done thing").unwrap();
    s.set_todo_done(&a, true, 1_000).unwrap();
    s.clear_done_todos().unwrap();
    assert!(find(&s, "thing").is_empty());
}

#[test]
fn search_index_follows_scoped_edits() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = s
        .create_item(&series("Gym", "2026-10-05", Rule::Weekly, None))
        .unwrap();
    s.set_note(&gym, None, "towel").unwrap();
    s.set_note(&gym, Some(d("2026-10-19")), "leg day").unwrap();
    s.set_note(&gym, Some(d("2026-10-26")), "arms").unwrap();

    // Detach one day: the new one-off carries the merged note and is found
    // on its own date; the series no longer has that day.
    let detached = s
        .edit_occurrence(
            &gym,
            d("2026-10-19"),
            EditScope::This,
            &ItemEdit {
                title: Some("Gym with Sam".into()),
                ..ItemEdit::default()
            },
        )
        .unwrap();
    assert_ne!(detached, gym);
    let hits = find(&s, "leg day");
    let found = items(&hits);
    assert_eq!(found.len(), 1, "{hits:?}");
    assert_eq!(found[0].item_id, detached);
    assert_eq!(found[0].kind, ItemHitKind::OneOff);
    assert_eq!(found[0].date, d("2026-10-19"));
    assert_eq!(found[0].note.as_ref().unwrap().text, "towel leg day");
    assert_eq!(find(&s, "with sam").len(), 1);

    // Split the series: the later day note moves to the new series.
    let tail = s
        .edit_occurrence(
            &gym,
            d("2026-10-26"),
            EditScope::Future,
            &ItemEdit {
                title: Some("Boxing".into()),
                ..ItemEdit::default()
            },
        )
        .unwrap();
    assert_ne!(tail, gym);
    let hits = find(&s, "arms");
    let found = items(&hits);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].item_id, tail);
    assert_eq!(found[0].title, "Boxing");
    assert_eq!(find(&s, "boxing").len(), 1);

    // Deleting the series takes its detached copy with it.
    s.delete_item(&gym).unwrap();
    assert!(find(&s, "leg day").is_empty());
    assert!(find(&s, "with sam").is_empty());
    assert_eq!(find(&s, "arms").len(), 1, "the split-off series survives");
}

#[test]
fn search_index_follows_duplicates() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = s
        .create_item(&series("Gym", "2026-10-05", Rule::Weekly, None))
        .unwrap();
    s.set_note(&gym, None, "towel").unwrap();
    s.duplicate_occurrence(&gym, d("2026-10-12"), d("2026-10-14"))
        .unwrap();
    let hits = find(&s, "towel");
    assert_eq!(items(&hits).len(), 2);
}

#[test]
fn search_todo_hit_carries_block_label() {
    let mut s = Store::open_in_memory().unwrap();
    let block = deep_work(&mut s);
    s.add_todo_to_block("Write report", &block, d("2026-10-13"))
        .unwrap();
    s.add_todo("Write letters").unwrap();

    let hits = find(&s, "write");
    let found = todos(&hits);
    assert_eq!(found[0].block_title.as_deref(), Some("Deep work"));
    assert_eq!(found[0].block_start_min, Some(540));
    assert_eq!(found[1].block_title, None);
    assert_eq!(found[1].block_start_min, None);
}

#[test]
fn search_short_query_matches_exactly_like_the_highlighter() {
    let mut s = Store::open_in_memory().unwrap();
    // U+212A KELVIN SIGN lowercases to "k"; SQL LIKE and a lower/upper
    // spelling guess would both miss it.
    event(&mut s, "\u{212A}ilo");
    s.add_todo("Stra\u{DF}e").unwrap();
    s.add_todo("\u{130}stanbul").unwrap();
    for q in ["k", "K", "ki", "KI"] {
        let hits = find(&s, q);
        let found = items(&hits);
        assert_eq!(found.len(), 1, "query {q:?}");
        assert_eq!(found[0].title_match.map(|r| r.start), Some(0));
    }
    assert_eq!(todos(&find(&s, "\u{DF}e")).len(), 1);
    assert_eq!(todos(&find(&s, "st")).len(), 2);
}

#[test]
fn search_index_survives_insert_or_replace() {
    let mut s = Store::open_in_memory().unwrap();
    let id = event(&mut s, "Call");
    s.set_note(&id, None, "old words").unwrap();
    s.conn()
        .execute(
            "INSERT OR REPLACE INTO item_notes (item_id, date, body) VALUES (?1, NULL, 'new words')",
            [&id],
        )
        .unwrap();
    // The unique index on (item, COALESCE(date, '')) made REPLACE delete the
    // old row, and its index row must have gone with it.
    assert!(find(&s, "old words").is_empty());
    assert_eq!(find(&s, "new words").len(), 1);
    // Search re-reads the notes table, so look at the index itself too.
    assert_eq!(index_rows(&s, "kind = 'note'"), 1);
}

#[test]
fn search_index_follows_a_raw_note_update() {
    // `set_note` deletes and inserts, so the update trigger is reached only by
    // a write outside the typed API; the index must follow that too.
    let mut s = Store::open_in_memory().unwrap();
    let gym = s
        .create_item(&series("Gym", "2026-10-05", Rule::Weekly, None))
        .unwrap();
    s.set_note(&gym, None, "towel").unwrap();
    s.set_note(&gym, Some(d("2026-10-19")), "leg day").unwrap();

    s.conn()
        .execute(
            "UPDATE item_notes SET body = 'chest day' WHERE item_id = ?1 AND date = '2026-10-19'",
            [&gym],
        )
        .unwrap();
    // The day note has one row with the new text; the series note is as it was.
    assert_eq!(
        index_texts(&s, "note", &gym),
        ["chest day", "towel"],
        "one row per note"
    );
    assert!(find(&s, "leg day").is_empty());
    assert_eq!(find(&s, "chest day").len(), 1);

    s.conn()
        .execute(
            "UPDATE item_notes SET body = 'sauna' WHERE item_id = ?1 AND date IS NULL",
            [&gym],
        )
        .unwrap();
    assert_eq!(index_texts(&s, "note", &gym), ["chest day", "sauna"]);
    assert_eq!(index_rows(&s, "kind = 'note'"), 2);
    assert!(find(&s, "towel").is_empty());
}

#[test]
fn search_reads_note_text_from_the_notes_table() {
    let mut s = Store::open_in_memory().unwrap();
    let id = event(&mut s, "Call");
    s.set_note(&id, None, "fresh text").unwrap();
    // Drift the index on purpose: the shown snippet must still be the real note.
    s.conn()
        .execute(
            "UPDATE search_fts SET text = 'stale text fresh' WHERE kind = 'note'",
            [],
        )
        .unwrap();
    let hits = find(&s, "fresh");
    assert_eq!(items(&hits)[0].note.as_ref().unwrap().text, "fresh text");
    assert!(find(&s, "stale").is_empty());
}

#[test]
fn search_hit_carries_path_and_nearest_link() {
    let mut s = Store::open_in_memory().unwrap();
    let block = deep_work(&mut s);
    let other = s
        .create_item(&new_item("Review", "2026-10-14", 540, 60))
        .unwrap();
    let day = d("2026-10-13");
    let sub = |s: &mut Store, text: &str, parent: &str| {
        s.add_task(&NewTask {
            fields: TaskFields::new(text),
            parent_id: Some(parent.into()),
            link: None,
        })
        .unwrap()
    };
    let root = s.add_todo_to_block("Write report", &block, day).unwrap();
    let draft = sub(&mut s, "Draft intro", &root);
    sub(&mut s, "Find sources", &draft);
    let own = sub(&mut s, "Find sources again", &draft);
    s.link_todo(&own, &other, d("2026-10-14")).unwrap();
    let free = s.add_todo("Find a pen").unwrap();

    let hits = find(&s, "find");
    let found = todos(&hits);
    let by_text = |text: &str| found.iter().find(|h| h.todo.text == text).unwrap();

    // The covering link comes from the nearest linked ancestor, and the path
    // lists the ancestors' texts, root first.
    let covered = by_text("Find sources");
    assert_eq!(covered.path, ["Write report", "Draft intro"]);
    assert_eq!(
        covered.covered_by,
        Some(CoveringLink {
            link: TodoLink {
                item_id: block.clone(),
                date: day
            },
            block_title: "Deep work".into(),
            block_start_min: 540,
            block_end_min: 660,
        })
    );
    assert_eq!(covered.todo.link, None);
    assert_eq!(covered.block_title, None);
    // A todo's own link wins over the ancestor's.
    let owned = by_text("Find sources again");
    assert_eq!(owned.path, ["Write report", "Draft intro"]);
    assert_eq!(
        owned.covered_by,
        Some(CoveringLink {
            link: TodoLink {
                item_id: other,
                date: d("2026-10-14")
            },
            block_title: "Review".into(),
            block_start_min: 540,
            block_end_min: 600,
        })
    );
    // A root has an empty path, and an unlinked tree has no link.
    let pen = by_text("Find a pen");
    assert!(pen.path.is_empty() && pen.covered_by.is_none());
    assert_eq!(pen.todo.id, free);
    // The root itself is its own nearest link.
    let hits = find(&s, "write report");
    let root_hit = todos(&hits)[0];
    assert!(root_hit.path.is_empty());
    assert_eq!(root_hit.covered_by.as_ref().map(|c| c.link.date), Some(day));
    // A match in an ancestor's text only is not a hit on its descendants.
    assert_eq!(todos(&find(&s, "intro")).len(), 1);
}

// --- the row map ---------------------------------------------------------

fn count(s: &Store, sql: &str) -> i64 {
    s.conn().query_row(sql, [], |r| r.get(0)).unwrap()
}

/// `search_fts_rows` mirrors `search_fts` row for row, and both hold exactly
/// one row per item, note and todo.
fn assert_row_map_in_step(s: &Store, when: &str) {
    assert_search_row_map(s.conn());
    for (kind, source) in [
        ("title", "items"),
        ("note", "item_notes"),
        ("todo", "todos"),
    ] {
        assert_eq!(
            index_rows(s, &format!("kind = '{kind}'")),
            count(s, &format!("SELECT COUNT(*) FROM {source}")),
            "{kind} rows differ from {source} {when}"
        );
    }
}

#[test]
fn search_row_map_stays_in_step_with_the_index() {
    let mut s = Store::open_in_memory().unwrap();
    assert_row_map_in_step(&s, "when empty");

    let one = event(&mut s, "Plumber");
    let weekly = s
        .create_item(&series("Gym", "2026-10-12", Rule::Weekly, None))
        .unwrap();
    assert_row_map_in_step(&s, "after creating items");
    // Each index row got its own rowid, and the map's rowid is the FTS row's.
    let rows = search_index_map(s.conn(), "search_fts_rows");
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows.iter().map(|r| r.2.as_str()).collect::<Vec<_>>(),
        [one.as_str(), weekly.as_str()]
    );

    s.update_item(
        &one,
        &ItemEdit {
            title: Some("Electrician".into()),
            ..ItemEdit::default()
        },
    )
    .unwrap();
    assert_row_map_in_step(&s, "after a rename");
    assert_eq!(index_texts(&s, "title", &one), ["Electrician"]);

    s.set_note(&weekly, None, "towel").unwrap();
    s.set_note(&weekly, Some(d("2026-10-19")), "leg day")
        .unwrap();
    s.set_note(&one, None, "rewire").unwrap();
    assert_row_map_in_step(&s, "after setting notes");

    // Raw updates of a note's body and of its date fire the update trigger.
    s.conn()
        .execute(
            "UPDATE item_notes SET body = 'chest day' WHERE item_id = ?1 AND date = '2026-10-19'",
            [&weekly],
        )
        .unwrap();
    assert_row_map_in_step(&s, "after a raw body update");
    assert_eq!(index_texts(&s, "note", &weekly), ["chest day", "towel"]);
    s.conn()
        .execute(
            "UPDATE item_notes SET date = '2026-10-26' WHERE item_id = ?1 AND date = '2026-10-19'",
            [&weekly],
        )
        .unwrap();
    assert_row_map_in_step(&s, "after a raw date update");
    assert_eq!(
        index_rows(
            &s,
            &format!("kind = 'note' AND ref_id = '{weekly}' AND day = '2026-10-26'")
        ),
        1
    );
    s.conn()
        .execute(
            "UPDATE item_notes SET body = 'own note' WHERE item_id = ?1 AND date IS NULL",
            [&weekly],
        )
        .unwrap();
    assert_row_map_in_step(&s, "after a raw update of the own note");
    assert_eq!(index_texts(&s, "note", &weekly), ["chest day", "own note"]);

    // INSERT OR REPLACE over an existing note deletes it (recursive triggers)
    // and inserts the new one.
    s.conn()
        .execute(
            "INSERT OR REPLACE INTO item_notes (item_id, date, body) VALUES (?1, NULL, 'replaced own')",
            [&weekly],
        )
        .unwrap();
    assert_row_map_in_step(&s, "after INSERT OR REPLACE of a note");
    assert_eq!(
        index_texts(&s, "note", &weekly),
        ["chest day", "replaced own"]
    );
    // Moving a note to another item.
    s.conn()
        .execute(
            "UPDATE item_notes SET item_id = ?1 WHERE item_id = ?2 AND date = '2026-10-26'",
            [&one, &weekly],
        )
        .unwrap();
    assert_row_map_in_step(&s, "after moving a note to another item");
    assert_eq!(index_texts(&s, "note", &weekly), ["replaced own"]);
    assert_eq!(index_texts(&s, "note", &one), ["chest day", "rewire"]);

    let t1 = s.add_todo("buy milk").unwrap();
    let t2 = s.add_todo("call mum").unwrap();
    s.set_todo_text(&t1, "buy oat milk").unwrap();
    assert_row_map_in_step(&s, "after todo edits");
    assert_eq!(index_texts(&s, "todo", &t1), ["buy oat milk"]);
    s.delete_todo(&t2).unwrap();
    assert_row_map_in_step(&s, "after a todo delete");

    // Deleting an item cascades to its notes.
    s.delete_item(&weekly).unwrap();
    assert_row_map_in_step(&s, "after deleting an item with notes");
    assert_eq!(index_rows(&s, &format!("ref_id = '{weekly}'")), 0);

    // Undo replays the inverse statements, which fire the triggers again.
    let mut undone = 0;
    while undone < 6 {
        assert!(s.undo().unwrap().is_some(), "history is long enough");
        undone += 1;
        assert_row_map_in_step(&s, &format!("after undoing {undone} steps"));
    }
    // The series is back with its title and own note.
    assert_eq!(index_rows(&s, &format!("ref_id = '{weekly}'")), 2);
}

/// Inserts a decoy row into the index with no map row.
fn decoy(s: &Store, text: &str, kind: &str, ref_id: &str, day: Option<&str>) {
    s.conn()
        .execute(
            "INSERT INTO search_fts (text, kind, ref_id, day) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![text, kind, ref_id, day],
        )
        .unwrap();
}

/// The triggers address `search_fts` by the rowid the map gives them, not by
/// `kind` and `ref_id` (which would scan). A decoy index row with the same
/// kind, ref_id and day as a real one, but no map row, must survive every edit
/// and delete of its source row untouched.
#[test]
fn search_triggers_address_the_index_by_rowid() {
    let mut s = Store::open_in_memory().unwrap();
    let item = s
        .create_item(&series("Gym", "2026-10-12", Rule::Weekly, None))
        .unwrap();
    s.set_note(&item, None, "own").unwrap();
    s.set_note(&item, Some(d("2026-10-19")), "day").unwrap();
    let todo = s.add_todo("milk").unwrap();
    decoy(&s, "decoy title", "title", &item, None);
    decoy(&s, "decoy own", "note", &item, None);
    decoy(&s, "decoy day", "note", &item, Some("2026-10-19"));
    decoy(&s, "decoy todo", "todo", &todo, None);
    let decoys = |s: &Store| -> Vec<String> {
        s.conn()
            .prepare("SELECT text FROM search_fts WHERE text LIKE 'decoy%' ORDER BY text")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    let all = ["decoy day", "decoy own", "decoy title", "decoy todo"];
    assert_eq!(decoys(&s), all);

    // Edits: title and todo text (UPDATE triggers), notes (delete + insert).
    s.update_item(
        &item,
        &ItemEdit {
            title: Some("Gym session".into()),
            ..ItemEdit::default()
        },
    )
    .unwrap();
    s.set_todo_text(&todo, "oat milk").unwrap();
    s.set_note(&item, None, "own edited").unwrap();
    s.set_note(&item, Some(d("2026-10-19")), "day edited")
        .unwrap();
    s.conn()
        .execute(
            "UPDATE item_notes SET body = 'raw edited' WHERE item_id = ?1 AND date IS NULL",
            [&item],
        )
        .unwrap();
    assert_eq!(decoys(&s), all, "decoys survive edits unchanged");
    assert_eq!(
        index_texts(&s, "title", &item),
        ["Gym session", "decoy title"]
    );
    assert_eq!(index_texts(&s, "todo", &todo), ["decoy todo", "oat milk"]);

    // Deletes of the source rows.
    s.delete_todo(&todo).unwrap();
    s.delete_item(&item).unwrap();
    assert_eq!(decoys(&s), all, "decoys survive deletes");
    assert_eq!(index_rows(&s, "text NOT LIKE 'decoy%'"), 0);
}

/// The lookup the update and delete triggers make must use the map's index,
/// not scan it.
#[test]
fn search_row_map_lookup_uses_its_index() {
    let s = Store::open_in_memory().unwrap();
    for sql in [
        "SELECT rowid FROM search_fts_rows WHERE ref_id = 'x' AND kind = 'title' AND day IS NULL",
        "SELECT rowid FROM search_fts_rows WHERE ref_id = 'x' AND kind = 'todo' AND day IS NULL",
        "SELECT rowid FROM search_fts_rows WHERE ref_id = 'x' AND kind = 'note' AND day IS '2026-10-19'",
    ] {
        let steps: Vec<String> = s
            .conn()
            .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
            .unwrap()
            .query_map([], |r| r.get::<_, String>(3))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert!(
            steps
                .iter()
                .any(|st| st.starts_with("SEARCH") && st.contains("USING") && st.contains("INDEX")),
            "plan for {sql:?} does not search by index: {steps:?}"
        );
        assert!(
            !steps.iter().any(|st| st.starts_with("SCAN")),
            "plan for {sql:?} scans: {steps:?}"
        );
    }
}

/// A store with every kind of hit for the query "x": one-offs before and
/// after today, a series with a title hit and day-note hits, a series that
/// matches only by a day note, and todos (one nested, one linked).
fn store_with_every_kind_of_hit() -> Store {
    let mut s = Store::open_in_memory().unwrap();
    for (i, date) in [
        "2026-09-01",
        "2026-12-01",
        "2026-10-10",
        TODAY,
        "2026-10-12",
        "2026-10-12",
    ]
    .iter()
    .enumerate()
    {
        s.create_item(&new_item(
            &format!("x item {i}"),
            date,
            600 + 10 * i as i32,
            30,
        ))
        .unwrap();
    }
    let gym = s
        .create_item(&series("Xgym", "2026-10-05", Rule::Weekly, None))
        .unwrap();
    s.set_note(&gym, Some(d("2026-10-19")), "x again").unwrap();
    s.set_note(&gym, Some(d("2026-10-26")), "x more").unwrap();
    let quiet = s
        .create_item(&series("Quiet", "2026-10-05", Rule::Daily, None))
        .unwrap();
    s.set_note(&quiet, Some(d("2026-10-14")), "an x here")
        .unwrap();
    let block = deep_work(&mut s);
    let parent = s.add_todo("x parent").unwrap();
    s.add_todo("unrelated").unwrap();
    s.add_todo_to_block("x linked", &block, d("2026-10-13"))
        .unwrap();
    s.add_task(&NewTask {
        fields: TaskFields::new("x child"),
        parent_id: Some(parent),
        link: None,
    })
    .unwrap();
    s
}

#[test]
fn search_page_is_search_cut_after_limit_with_the_total() {
    let s = store_with_every_kind_of_hit();
    for query in ["x", "x ", "x i"] {
        let all = find(&s, query);
        assert!(all.len() >= 6, "{query:?} should give a rich result");
        for limit in 0..=all.len() + 2 {
            let page = s.search_page(query, d(TODAY), limit).unwrap();
            assert_eq!(
                page.total,
                all.len(),
                "total, query {query:?}, limit {limit}"
            );
            let shown = limit.min(all.len());
            assert_eq!(
                page.hits,
                all[..shown],
                "hits, query {query:?}, limit {limit}"
            );
        }
    }
}

#[test]
fn search_page_cuts_inside_the_item_hits_and_counts_the_todos_after_them() {
    let s = store_with_every_kind_of_hit();
    let all = find(&s, "x");
    let item_count = items(&all).len();
    let todo_count = todos(&all).len();
    assert!(item_count > 2 && todo_count > 2);

    let page = s.search_page("x", d(TODAY), 2).unwrap();
    assert_eq!(page.hits.len(), 2);
    assert!(page.hits.iter().all(|h| matches!(h, SearchHit::Item(_))));
    assert_eq!(page.total, item_count + todo_count);
}

#[test]
fn search_page_cuts_inside_the_todo_hits_in_creation_order() {
    let s = store_with_every_kind_of_hit();
    let all = find(&s, "x");
    let item_count = items(&all).len();

    let page = s.search_page("x", d(TODAY), item_count + 2).unwrap();
    let shown = todos(&page.hits);
    assert_eq!(items(&page.hits).len(), item_count);
    let expected: Vec<&str> = todos(&all)[..2]
        .iter()
        .map(|t| t.todo.text.as_str())
        .collect();
    assert_eq!(
        shown
            .iter()
            .map(|t| t.todo.text.as_str())
            .collect::<Vec<_>>(),
        expected
    );
    assert_eq!(page.total, all.len());
    // The shown todo hits are complete, as in `search`.
    assert_eq!(page.hits, all[..item_count + 2]);
}

#[test]
fn search_page_with_a_limit_over_the_hits_has_all_of_them_and_nothing_left_out() {
    let s = store_with_every_kind_of_hit();
    let all = find(&s, "x");
    let page = s.search_page("x", d(TODAY), 200).unwrap();
    assert_eq!(page.hits, all);
    assert_eq!(page.total, page.hits.len());
}

#[test]
fn search_page_of_a_blank_query_or_no_match_is_empty() {
    let s = store_with_every_kind_of_hit();
    for query in ["", "   ", "zzzzq"] {
        let page = s.search_page(query, d(TODAY), 200).unwrap();
        assert!(page.hits.is_empty());
        assert_eq!(page.total, 0);
    }
}

#[test]
fn search_page_caps_a_one_character_query_over_many_hits() {
    let mut s = Store::open_in_memory().unwrap();
    for i in 0..230 {
        let date = d("2026-11-01").add_days(i % 40).unwrap();
        s.create_item(&new_item(&format!("q {i}"), &date.to_string(), 540, 30))
            .unwrap();
    }
    for i in 0..30 {
        s.add_todo(&format!("q todo {i}")).unwrap();
    }
    let all = find(&s, "q");
    assert_eq!(all.len(), 260);

    let page = s.search_page("q", d(TODAY), 200).unwrap();
    assert_eq!(page.hits.len(), 200);
    assert_eq!(page.total, 260);
    assert_eq!(page.hits, all[..200]);
    assert!(items(&page.hits).len() == 200 && todos(&page.hits).is_empty());
}

// --- Todo search binds a bounded number of variables and reads one snapshot ---

/// A store with `n` todos, "Task e 0" ... , all matching "e", in creation order.
fn store_with_todos(n: usize) -> Store {
    let mut store = Store::open_in_memory().unwrap();
    for i in 0..n {
        store.add_todo(&format!("Task e {i}")).unwrap();
    }
    store
}

#[test]
fn a_search_with_more_todo_hits_than_sqlite_has_variables_still_works() {
    use rusqlite::limits::Limit;
    let store = store_with_todos(250);
    // SQLite's default is 32,766 variables; 120 stands for it with fewer rows.
    store
        .conn()
        .set_limit(Limit::SQLITE_LIMIT_VARIABLE_NUMBER, 120)
        .unwrap();

    let all = store.search("e", d(TODAY)).unwrap();
    let texts: Vec<String> = todos(&all).iter().map(|t| t.todo.text.clone()).collect();
    let expected: Vec<String> = (0..250).map(|i| format!("Task e {i}")).collect();
    assert_eq!(texts, expected, "every hit, in creation order");

    let page = store.search_page("e", d(TODAY), 25).unwrap();
    assert_eq!((page.hits.len(), page.total), (25, 250));
    let texts: Vec<String> = todos(&page.hits)
        .iter()
        .map(|t| t.todo.text.clone())
        .collect();
    assert_eq!(texts, expected[..25]);
}

#[test]
fn the_todo_search_reads_one_snapshot_when_another_connection_writes_between_its_reads() {
    use rusqlite::trace::{TraceEvent, TraceEventCodes};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::OnceLock;

    static OTHER_DB: OnceLock<PathBuf> = OnceLock::new();
    static FIRED: AtomicBool = AtomicBool::new(false);

    // When the search starts re-reading its kept todos, another connection
    // deletes the first of them and commits.
    fn on_statement(event: TraceEvent<'_>) {
        let TraceEvent::Stmt(_, sql) = event else {
            return;
        };
        if !sql.contains("t.id IN (") || FIRED.swap(true, Ordering::SeqCst) {
            return;
        }
        let path = OTHER_DB.get().unwrap();
        let mut other = Store::open(path).unwrap();
        let first = other.list_todos().unwrap().remove(0);
        other.delete_todo(&first.id).unwrap();
    }

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("diurna.sqlite");
    OTHER_DB.set(path.clone()).unwrap();
    {
        let mut store = Store::open(&path).unwrap();
        for i in 0..30 {
            store.add_todo(&format!("Task e {i}")).unwrap();
        }
    }
    let reader = Store::open_read_only(&path).unwrap();
    reader
        .conn()
        .trace_v2(TraceEventCodes::SQLITE_TRACE_STMT, Some(on_statement));

    let page = reader.search_page("e", d(TODAY), 100).unwrap();

    assert!(FIRED.load(Ordering::SeqCst), "the write happened");
    assert_eq!(page.total, 30);
    assert_eq!(page.hits.len(), page.total, "the count and the hits agree");
}
