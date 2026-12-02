//! Search over item titles, notes and todos ([`Store::search`]).
//!
//! A port of the prototype's `runSearch`, `snip` and `hl`: the query is
//! trimmed and matched as a case-insensitive *substring*, and each hit says
//! where the match is so the UI can highlight it.
//!
//! # How it finds things
//!
//! The `search_fts` table (kept in step by triggers) holds one
//! row per item title, note and todo. Its `trigram` tokenizer makes an FTS
//! `MATCH` a case-insensitive substring test, but only for queries of three
//! or more characters. Shorter queries cannot use it, so every title, note
//! and todo is checked in Rust instead (a full scan, which is what a `LIKE`
//! would be too, and exact where `LIKE` folds only ASCII case). For longer
//! queries the index only *nominates* candidates. Either way each candidate is
//! checked in Rust with the case-insensitive substring rule that also computes
//! the highlight ranges, so the two can never disagree, and the text shown
//! (snippets, titles, todos) is always read from the source tables, never from
//! the index.
//!
//! # Layout
//!
//! This module holds the public hit types, [`Store::search`] and the code that
//! turns candidate rows into hits: `Matcher` picks the candidates,
//! `item_hits` and `todo_hits` build the hits and `sort_key` orders the item
//! hits. The pure text helpers (the substring rule and snippets) live in the
//! private `text` submodule.
//!
//! The hit types and the ordering rules are documented on [`Store::search`].

mod text;

use std::collections::HashMap;

use diurna_core::{Date, Minutes, Rule};
use rusqlite::{params_from_iter, Connection};

use crate::columns::{collect_rows, opt_date_col};
use crate::items::query_items;
use crate::occurrences::{load_series_exceptions, recurrence_of};
use crate::todo_tree::Forest;
use crate::todos::query_todos_with_block;
use crate::{CoveringLink, Store, StoreError, StoredItem, Todo};
use text::{find_match, snippet};

/// The trigram tokenizer cannot match queries shorter than this many characters.
const TRIGRAM_LEN: usize = 3;

/// A half-open range of characters, `start..end`, in some text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextRange {
    /// Index of the first matched character.
    pub start: usize,
    /// Index one past the last matched character.
    pub end: usize,
}

/// A piece of a note around the first match, ready to display.
///
/// The text has its whitespace collapsed to single spaces and is cut to about
/// 30 characters before the match and 60 after it, with an `…` at each end
/// that was cut (the ellipsis is part of `text` and counted in `highlight`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snippet {
    /// The text to show.
    pub text: String,
    /// The match inside `text`, in characters.
    pub highlight: TextRange,
}

/// What kind of occurrence an [`ItemHit`] points at, which decides the label
/// under the hit's title.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemHitKind {
    /// A one-off item (or detached copy), on its own date.
    OneOff,
    /// A recurring series that matched by title or series note, shown at one
    /// of its occurrences: "Weekly, next Mon, Oct 12" or "..., last ...".
    Series {
        /// The series' rule, for the "Every day" / "Weekdays" / "Weekly" label.
        rule: Rule,
        /// `true` if the hit's date is today or later ("next"), `false` if it
        /// is the most recent occurrence in the past ("last").
        upcoming: bool,
    },
    /// A day note of a recurring series, on the day it belongs to.
    DayNote,
}

/// A hit on an item: its title, its note, or one of its day notes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemHit {
    /// The item id (the series id for a series).
    pub item_id: String,
    /// The item type id.
    pub type_id: String,
    /// The item's title.
    pub title: String,
    /// The occurrence the hit opens.
    pub date: Date,
    /// Planned start, in minutes from midnight.
    pub start_min: Minutes,
    /// Planned duration in minutes.
    pub dur_min: Minutes,
    /// What kind of occurrence this is.
    pub kind: ItemHitKind,
    /// Where the query occurs in `title`, if it does (the prototype
    /// highlights the title of every item hit).
    pub title_match: Option<TextRange>,
    /// The matching note, cut around the match: the item's own note for
    /// [`OneOff`](ItemHitKind::OneOff) and [`Series`](ItemHitKind::Series)
    /// hits, the day's note for [`DayNote`](ItemHitKind::DayNote). `None` when
    /// the note does not contain the query (the title did).
    pub note: Option<Snippet>,
}

/// A hit on a todo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoHit {
    /// The todo, including its done flag and its link (item id and day), if any.
    pub todo: Todo,
    /// Where the query occurs in `todo.text`.
    pub text_match: TextRange,
    /// Title of the item the todo is linked to, for the "in BLOCK, DAY"
    /// label; `None` for an inbox todo.
    pub block_title: Option<String>,
    /// Planned start of the linked item, in minutes from midnight; `None` for
    /// an inbox todo.
    pub block_start_min: Option<Minutes>,
    /// The texts of the todo's ancestors, root first; empty for a root todo.
    pub path: Vec<String>,
    /// The nearest link: the todo's own, or else the closest linked
    /// ancestor's that covers it, with the block's title and start. `None` if
    /// neither it nor an ancestor is linked.
    pub covered_by: Option<CoveringLink>,
}

/// One search result. See [`Store::search`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchHit {
    /// A match in an item's title or notes.
    Item(ItemHit),
    /// A match in a todo's text.
    Todo(TodoHit),
}

impl Store {
    /// Searches item titles, notes and todos for `query`, as the prototype's
    /// search palette does.
    ///
    /// The query is trimmed and matched as a case-insensitive substring; an
    /// empty or blank query finds nothing. `today` is the caller's current
    /// day: it decides which series occurrence is "next" and which hits are
    /// upcoming.
    ///
    /// # Hits and order
    ///
    /// - A series whose title or series note matches gives one [`ItemHit`] at the
    ///   series' next occurrence from today (or the most recent one, if none lies
    ///   ahead), see [`ItemHitKind::Series`].
    /// - Each day note of a series that matches gives one hit on that day, unless
    ///   the series no longer occurs then (skipped, detached, outside its range).
    /// - A one-off item (including a detached copy) whose title or note matches
    ///   gives one hit on its date.
    /// - Item hits come first: those on or after today by ascending date, then
    ///   the earlier ones by descending date. Ties keep a stable order (series
    ///   hit before day-note hit of the same series, then by start time and id).
    /// - Todo hits follow, in creation order. Todos at any depth are found;
    ///   each hit has the texts of its ancestors and its nearest link.
    ///
    /// Unlike the prototype, which searches `title + ' ' + notes` as one string,
    /// the title and the note are searched separately, so a query cannot match
    /// across the join.
    ///
    /// # Offsets
    ///
    /// All offsets are in *characters* (Unicode scalar values) from the start of
    /// the text they refer to, as half-open ranges. They are not bytes and not
    /// UTF-16 units, so the UI should index by code point.
    ///
    /// # Case folding
    ///
    /// The Rust check lowercases every character on its own (`char::to_lowercase`)
    /// and compares the results. That is close to the prototype's JavaScript
    /// `toLowerCase`, with one known difference: JavaScript picks the final form
    /// of a Greek sigma by context, Rust always gives it as the medial "σ", so
    /// "ς" and "Σ" at the end of a word match differently. For queries of three or
    /// more characters the FTS5 trigram tokenizer decides first, and its case
    /// fold table is older than Rust's Unicode data: for a few scripts whose
    /// case pairs were added later (Cherokee, Georgian Mtavruli, Osage) it can
    /// miss a match that Rust would accept. Queries of one or two characters are
    /// not affected, since they never use the index.
    ///
    /// # Errors
    ///
    /// [`StoreError::Sqlite`] on database failure and
    /// [`StoreError::MalformedRow`] if a matching row holds an invalid date.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::Date;
    /// use diurna_store::{SearchHit, Store};
    ///
    /// let mut store = Store::open_in_memory()?;
    /// store.add_todo("Buy MILK")?;
    /// let hits = store.search("milk", Date::parse("2026-10-11")?)?;
    /// let [SearchHit::Todo(hit)] = hits.as_slice() else { panic!("one todo hit") };
    /// assert_eq!((hit.text_match.start, hit.text_match.end), (4, 8));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn search(&self, query: &str, today: Date) -> Result<Vec<SearchHit>, StoreError> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let matcher = Matcher::new(query);

        let mut items = item_hits(&self.conn, &matcher, today)?;
        items.sort_by_key(|hit| sort_key(hit, today));
        let todos = todo_hits(&self.conn, &matcher)?;
        Ok(items
            .into_iter()
            .map(SearchHit::Item)
            .chain(todos.into_iter().map(SearchHit::Todo))
            .collect())
    }
}

/// The prototype's order: upcoming hits (date >= today) first, ascending,
/// then past ones, newest first.
fn sort_key(hit: &ItemHit, today: Date) -> (bool, i64, Minutes) {
    let days = hit.date.to_epoch_days();
    let upcoming = hit.date >= today;
    (
        !upcoming,
        if upcoming { days } else { -days },
        hit.start_min,
    )
}

/// The todo hits, in creation order, each with its ancestors' texts and its
/// nearest link.
fn todo_hits(conn: &Connection, matcher: &Matcher) -> Result<Vec<TodoHit>, StoreError> {
    let todos = query_todos_with_block(
        conn,
        &format!("WHERE {}", matcher.nominate("t.id", "ref_id", "'todo'")),
        params_from_iter(&matcher.phrase),
    )?;
    let mut hits = Vec::new();
    for (todo, block) in todos {
        let Some(text_match) = find_match(&todo.text, matcher.query) else {
            continue;
        };
        let (block_title, block_start_min) = match block {
            Some(b) => (Some(b.title), Some(b.start_min)),
            None => (None, None),
        };
        hits.push(TodoHit {
            todo,
            text_match,
            block_title,
            block_start_min,
            path: Vec::new(),
            covered_by: None,
        });
    }
    if !hits.is_empty() {
        // The tree around the hits, from one more query.
        let forest = Forest::load(conn)?;
        for hit in &mut hits {
            if let Some(i) = forest.position(&hit.todo.id) {
                hit.path = forest.path(i);
                hit.covered_by = forest.covered_by(i);
            }
        }
    }
    Ok(hits)
}

/// The candidate notes of the items, split into each item's own note and the
/// day notes of series.
#[derive(Default)]
struct CandidateNotes {
    /// Item id to its own (one-off or series) note text.
    own: HashMap<String, String>,
    /// Series id to its `(day, text)` day notes.
    days: HashMap<String, Vec<(Date, String)>>,
}

impl CandidateNotes {
    /// Reads the notes `matcher` nominates, with their text, from `item_notes`.
    fn load(conn: &Connection, matcher: &Matcher) -> Result<Self, StoreError> {
        let sql = format!(
            "SELECT item_id, date, body FROM item_notes n WHERE {}",
            matcher.nominate(
                "(n.item_id, IFNULL(n.date, ''))",
                "ref_id, IFNULL(day, '')",
                "'note'"
            )
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = collect_rows(&mut stmt, params_from_iter(&matcher.phrase), |r| {
            let item_id: String = r.get(0)?;
            let day = opt_date_col(r, 1, "item_notes", &item_id)?;
            Ok((item_id, day, r.get::<_, String>(2)?))
        })?;
        let mut notes = CandidateNotes::default();
        for (item_id, day, text) in rows {
            match day {
                Some(day) => notes.days.entry(item_id).or_default().push((day, text)),
                None => {
                    notes.own.insert(item_id, text);
                }
            }
        }
        Ok(notes)
    }
}

/// All item hits, unordered except that each series' own hit precedes its
/// day-note hits and the rest follows item id order.
fn item_hits(
    conn: &Connection,
    matcher: &Matcher,
    today: Date,
) -> Result<Vec<ItemHit>, StoreError> {
    let mut notes = CandidateNotes::load(conn, matcher)?;
    // Items whose title or note was nominated.
    let items = query_items(
        conn,
        &format!(
            "WHERE {} ORDER BY id",
            matcher.nominate("id", "ref_id", "'title', 'note'")
        ),
        params_from_iter(&matcher.phrase),
    )?;

    let mut hits = Vec::new();
    for item in &items {
        hits.extend(hits_for_item(conn, matcher, today, item, &mut notes)?);
    }
    Ok(hits)
}

/// The hits of one candidate `item`: one for a one-off, or for a series one
/// at its next occurrence and one per matching day note. Takes the item's
/// day notes out of `notes`.
fn hits_for_item(
    conn: &Connection,
    matcher: &Matcher,
    today: Date,
    item: &StoredItem,
    notes: &mut CandidateNotes,
) -> Result<Vec<ItemHit>, StoreError> {
    let query = matcher.query;
    let title_match = find_match(&item.title, query);
    let own_note = notes.own.get(&item.id).and_then(|t| snippet(t, query));
    let main_matches = title_match.is_some() || own_note.is_some();
    let mut day_notes = notes.days.remove(&item.id).unwrap_or_default();

    let Some(recurrence) = recurrence_of(item) else {
        return Ok(if main_matches {
            vec![hit(
                item,
                item.date,
                ItemHitKind::OneOff,
                title_match,
                own_note,
            )]
        } else {
            Vec::new()
        });
    };
    // A scan nominates every series; skip loading the exceptions (a query
    // per series) of those that cannot produce a hit.
    if !main_matches && day_notes.is_empty() {
        return Ok(Vec::new());
    }
    let exceptions = load_series_exceptions(conn, &item.id)?;

    let mut hits = Vec::new();
    if let (true, Some(rule)) = (main_matches, item.recur) {
        if let Some(date) = recurrence.next_occurrence(today, &exceptions) {
            let kind = ItemHitKind::Series {
                rule,
                upcoming: date >= today,
            };
            hits.push(hit(item, date, kind, title_match, own_note));
        }
    }
    day_notes.sort();
    for (date, text) in day_notes {
        if !recurrence.occurs_on(date, &exceptions) {
            continue;
        }
        if let Some(note) = snippet(&text, query) {
            let kind = ItemHitKind::DayNote;
            hits.push(hit(item, date, kind, title_match, Some(note)));
        }
    }
    Ok(hits)
}

/// Builds a hit for `item` on `date`.
fn hit(
    item: &StoredItem,
    date: Date,
    kind: ItemHitKind,
    title_match: Option<TextRange>,
    note: Option<Snippet>,
) -> ItemHit {
    ItemHit {
        item_id: item.id.clone(),
        type_id: item.type_id.clone(),
        title: item.title.clone(),
        date,
        start_min: item.start_min,
        dur_min: item.dur_min,
        kind,
        title_match,
        note,
    }
}

/// How candidate rows are nominated: through the FTS index for queries it
/// can serve, otherwise not at all (every row is a candidate).
struct Matcher<'a> {
    /// The trimmed, non-empty query, matched in Rust on every candidate.
    query: &'a str,
    /// The FTS5 phrase for the query, bound as `?1`; `None` means scan.
    phrase: Option<String>,
}

impl<'a> Matcher<'a> {
    fn new(query: &'a str) -> Self {
        // A quoted phrase of a trigram table is a substring test, but needs
        // at least three characters.
        let phrase = (query.chars().count() >= TRIGRAM_LEN)
            .then(|| format!("\"{}\"", query.replace('"', "\"\"")));
        Matcher { query, phrase }
    }

    /// A SQL condition restricting `key` to the rows `search_fts` nominates
    /// for the given `kinds` (`select` is the matching `search_fts` column
    /// list), or `1` when everything is a candidate. Binds `?1` iff
    /// `self.phrase` is set.
    fn nominate(&self, key: &str, select: &str, kinds: &str) -> String {
        match self.phrase {
            Some(_) => format!(
                "{key} IN (SELECT {select} FROM search_fts WHERE kind IN ({kinds}) AND search_fts MATCH ?1)"
            ),
            None => "1".into(),
        }
    }
}
