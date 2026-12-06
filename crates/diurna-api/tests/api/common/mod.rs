//! Helpers shared by the `api_*` integration tests.
#![allow(dead_code)]

use diurna_api::dto::{ItemEditDto, NewItemDto, PluginsUpdateDto, ProposalDto};
use diurna_api::Db;
use diurna_api::{self as api, ApiError, Clock, ErrorCode, FixedClock, LocalTime};
use diurna_core::{Date, Rule};
use diurna_host::NativeRuntime;
use diurna_sdk::prelude::*;
use diurna_sdk::{FieldValue, Segment};
use diurna_store::Store;

/// `api::edit_occurrence` without a new date, for the tests that want the id of
/// the item that received the edit and not the undo step.
pub fn edit_occ(
    store: &mut Store,
    item_id: &str,
    date: &str,
    scope: &str,
    edit: ItemEditDto,
) -> Result<String, ApiError> {
    api::edit_occurrence(store, item_id, date, scope, edit, None).map(|done| done.item_id)
}

/// The fixed zone of the test clock: UTC+2.
pub const OFFSET_SECS: i32 = 2 * 3600;
const MS_PER_DAY: i64 = 86_400_000;

/// A fresh in-memory store.
pub fn store() -> Store {
    Store::open_in_memory().expect("in-memory store")
}

/// Epoch milliseconds of local `date` `hh:mm:ss` in the test zone (UTC+2).
pub fn local_ms(date: &str, hh: i64, mm: i64, ss: i64) -> i64 {
    let day = Date::parse(date).expect("test date").to_epoch_days();
    day * MS_PER_DAY + ((hh * 60 + mm) * 60 + ss) * 1000 - i64::from(OFFSET_SECS) * 1000
}

/// A clock frozen at local `date` `hh:mm:ss` in the test zone.
pub fn clock_at(date: &str, hh: i64, mm: i64, ss: i64) -> FixedClock {
    FixedClock::new(local_ms(date, hh, mm, ss), OFFSET_SECS)
}

/// The default test clock: Sunday 2026-10-11, 10:20:30 local.
pub fn clock() -> FixedClock {
    clock_at("2026-10-11", 10, 20, 30)
}

/// A one-off `core/event`.
pub fn event(title: &str, date: &str, start_min: i32, dur_min: i32) -> NewItemDto {
    NewItemDto {
        type_id: "core/event".into(),
        title: title.into(),
        date: date.into(),
        start_min,
        dur_min,
        recur: None,
        until: None,
    }
}

/// A `core/event` series.
pub fn series(title: &str, date: &str, rule: Rule, until: Option<&str>) -> NewItemDto {
    NewItemDto {
        recur: Some(rule.to_string()),
        until: until.map(String::from),
        ..event(title, date, 1080, 60)
    }
}

/// An edit that only changes the title.
pub fn rename(title: &str) -> ItemEditDto {
    ItemEditDto {
        title: Some(title.into()),
        ..ItemEditDto::default()
    }
}

/// Asserts the error code of a failed call.
pub fn assert_code<T: std::fmt::Debug>(result: Result<T, ApiError>, code: ErrorCode) -> ApiError {
    match result {
        Err(err) => {
            assert_eq!(err.code, code, "{err:?}");
            err
        }
        Ok(value) => panic!("expected {code:?}, got Ok({value:?})"),
    }
}

/// The occurrences that start on `day` (the range query also returns the
/// previous day's, so that midnight-crossing items can draw their tail).
pub fn on(store: &Store, day: &str) -> Vec<diurna_api::dto::OccurrenceDto> {
    diurna_api::occurrences(store, day, day)
        .expect("occurrences")
        .into_iter()
        .filter(|o| o.date.to_string() == day)
        .collect()
}

/// A clock that runs `SPEED` times faster than the wall clock from the
/// default test instant. The driver sleeps `due - now` in real milliseconds,
/// so the speed factor does not shorten the wait; it only makes sure that, on
/// waking, clock time has passed the scheduler's `due` instant (quiet period
/// 150 ms), so the recompute runs without a forced one.
pub struct FastClock {
    start: std::time::Instant,
    base: FixedClock,
}

/// How many times faster than the wall clock a [`FastClock`] runs.
pub const SPEED: i64 = 100;

impl FastClock {
    /// A clock that starts at the default test instant.
    pub fn new() -> Self {
        FastClock {
            start: std::time::Instant::now(),
            base: clock(),
        }
    }
}

impl Clock for FastClock {
    fn now_ms(&self) -> i64 {
        let elapsed = i64::try_from(self.start.elapsed().as_millis()).unwrap_or(0);
        self.base.now_ms() + elapsed * SPEED
    }

    fn local_time(&self, ms: i64) -> Result<LocalTime, ApiError> {
        self.base.local_time(ms)
    }

    fn midnight_ms(&self, date: Date) -> i64 {
        self.base.midnight_ms(date)
    }
}

/// The id of the built-in sleep plugin.
pub const SLEEP: &str = "core-sleep";
/// The id of the built-in overhead plugin.
pub const OVERHEAD: &str = "core-overhead";

/// A [`Db`] over an in-memory store and the default test clock, with the
/// built-in plugins.
pub fn db() -> Db {
    Db::new(store(), Box::new(clock())).expect("built-ins load")
}

/// A [`Db`] over `store` with the built-in plugins and a data directory under
/// `tmp` (so backups can be made).
pub fn db_with_data_dir(tmp: &tempfile::TempDir, store: Store) -> Db {
    Db::with_plugins_dir(store, Box::new(clock()), tmp.path().join("plugins"))
        .expect("built-ins load")
}

/// Registers the native test plugin `P` in `db`, the way a freshly installed
/// plugin is (registered at time 0).
pub fn register_native<P: Plugin + 'static>(db: &Db) {
    let runtime = NativeRuntime::<P>::with_log_buffer(db.host().logs()).expect("plugin loads");
    db.host().register(runtime, 0).expect("plugin registers");
}

/// Swaps the registered plugin with `P`'s id for `P`, as an installed new
/// version of it would.
pub fn replace_native<P: Plugin + 'static>(db: &Db) {
    let runtime = NativeRuntime::<P>::with_log_buffer(db.host().logs()).expect("plugin loads");
    db.host()
        .registry()
        .replace(runtime)
        .expect("plugin replaces");
}

/// A db whose visible window is today through Saturday, recomputed once.
pub fn ready() -> (Db, PluginsUpdateDto) {
    let db = db();
    api::set_visible_window(db.host(), db.clock(), "2026-10-11", "2026-10-17").unwrap();
    let update = flush(&db);
    settle(&db);
    (db, update)
}

/// Runs the follow-up recomputes the first one triggered (standing proposals
/// that changed are fed back to the plugins that read them) until nothing is
/// dirty.
pub fn settle(db: &Db) {
    for _ in 0..10 {
        if db.recompute_pending(true).expect("recompute").is_none() {
            return;
        }
    }
    panic!("the recompute loop does not settle");
}

/// Runs the pending recompute and returns the event payload for it.
pub fn flush(db: &Db) -> PluginsUpdateDto {
    let result = db
        .recompute_pending(true)
        .expect("recompute")
        .expect("something was due");
    api::plugins_update(db.host(), result)
}

/// The proposals on offer.
pub fn proposals(db: &Db) -> Vec<ProposalDto> {
    api::list_proposals(db.host())
}

/// A `segments` field value.
pub fn segments(list: &[(&str, u32)]) -> FieldValue {
    FieldValue::Segments(
        list.iter()
            .map(|(label, minutes)| Segment {
                label: (*label).to_owned(),
                minutes: *minutes,
            })
            .collect(),
    )
}

/// The first proposed night of the sleep plugin.
pub fn first_night(db: &Db) -> ProposalDto {
    proposals(db)
        .into_iter()
        .find(|p| p.plugin == SLEEP)
        .expect("a sleep proposal")
}

/// The sample component built from the tree (`plugins/sample`); `None` when
/// `DIURNA_SKIP_WASM=1` and there is no target.
pub fn sample_component() -> Option<&'static [u8]> {
    diurna_wasm_build::build_plugin_cached("sample", "diurna_sample_plugin.wasm")
}

/// A [`Db`] over an in-memory store whose plugins folder is `dir`, loaded
/// (`Db::with_plugins_dir` itself does not read the folder, D97).
pub fn db_with_plugins(dir: &std::path::Path) -> Db {
    let db =
        Db::with_plugins_dir(store(), Box::new(clock()), dir.to_owned()).expect("built-ins load");
    db.load_plugins_folder();
    db
}

/// A [`Db`] whose plugins folder (a fresh tempdir, kept alive by the returned
/// handle) holds `files`, given as name and bytes.
pub fn db_with_plugin_files(files: &[(&str, &[u8])]) -> (Db, tempfile::TempDir) {
    let tmp = tempfile::tempdir().expect("tempdir");
    for (name, bytes) in files {
        std::fs::write(tmp.path().join(name), bytes).expect("plugin file");
    }
    (db_with_plugins(tmp.path()), tmp)
}

/// [`db_with_plugin_files`] with the sample component as `sample.wasm`, or
/// `None` if the component cannot be built here (see [`sample_component`]).
pub fn db_with_sample() -> Option<(Db, tempfile::TempDir)> {
    let wasm = sample_component()?;
    Some(db_with_plugin_files(&[("sample.wasm", wasm)]))
}

/// Warns about every note it sees: once about the note's second row of "tags",
/// once about its "height" field, once about the note as a whole; and about
/// today and about itself.
pub struct Noter;

impl Plugin for Noter {
    const HOOKS: &'static [Hook] = &[Hook::Check];

    fn describe() -> Info {
        Info::new("noter", "Noter", "1.0.0").item_type(
            ItemType::new("note", "Note", "#3553f0")
                .field(
                    "tags",
                    Kind::rows().column(ColumnDef::new("name", CellKind::text()).required()),
                    Phase::Plan,
                )
                .field("height", Kind::number(), Phase::Plan),
        )
    }

    fn check(ctx: &Context) -> Vec<Warning> {
        let mut out = vec![
            Warning::day(ctx.today, Severity::Conflict, "Too many notes today"),
            Warning::plugin(Severity::Info, "Noter has nothing to do"),
        ];
        for item in ctx.items.iter().filter(|i| i.type_id == "noter/note") {
            out.push(
                Warning::item(&item.id, Severity::Warn, "Second tag is odd")
                    .at(FieldRef::row("tags", 1)),
            );
            out.push(Warning::item(&item.id, Severity::Info, "Tall").at(FieldRef::new("height")));
            out.push(Warning::item(&item.id, Severity::Info, "A note"));
        }
        out
    }
}

/// Warns once about every item it is shown (an occurrence of a series, a
/// one-off, a standing proposal), so that warnings carry every shape of item
/// reference.
pub struct Frowner;

impl Plugin for Frowner {
    const HOOKS: &'static [Hook] = &[Hook::Check];

    fn describe() -> Info {
        Info::new("frowner", "Frowner", "1.0.0")
    }

    fn check(ctx: &Context) -> Vec<Warning> {
        ctx.items
            .iter()
            .map(|item| Warning::item(&item.id, Severity::Info, "Seen"))
            .collect()
    }
}

/// Reads `/chore ...` as a chore with a `level` plan field, and plans two
/// ghost chores for today whose reason counts the items it is shown, so that
/// accepting one changes the other.
pub struct Chorer;

impl Plugin for Chorer {
    const HOOKS: &'static [Hook] = &[Hook::Parse, Hook::Plan];

    fn describe() -> Info {
        Info::new("chorer", "Chorer", "1.0.0")
            .item_type(ItemType::new("chore", "Chore", "#2f9e44").field(
                "level",
                Kind::number(),
                Phase::Plan,
            ))
            .parse_keywords(["chore"])
            .history(["chorer/chore"], 7, 7)
    }

    fn parse(input: &ParseInput) -> Vec<Reading> {
        vec![Reading {
            score: 0.9,
            type_id: "chorer/chore".into(),
            title: input.core.words.join(" "),
            date: input.core.date,
            planned: Some(Span::new(600, 660)),
            plan: vec![Field::new("level", FieldValue::Number(2.0))],
            summary: "A chore".into(),
        }]
    }

    fn plan(ctx: &Context) -> Result<Vec<Proposal>, String> {
        let reason = format!("{} items shown", ctx.items.len());
        Ok(["a", "b"]
            .into_iter()
            .map(|key| {
                Proposal::new(
                    key,
                    "chorer/chore",
                    "Chore",
                    ctx.today,
                    Span::new(700, 730),
                    reason.clone(),
                )
                .field("level", FieldValue::Number(1.0))
            })
            .collect())
    }
}

/// A plugin whose `plan` always fails, so that its health carries an error
/// and its log has a line for the failed call.
pub struct Failer;

impl Plugin for Failer {
    const HOOKS: &'static [Hook] = &[Hook::Plan];

    fn describe() -> Info {
        Info::new("failer", "Failer", "1.0.0")
    }

    fn plan(_ctx: &Context) -> Result<Vec<Proposal>, String> {
        Err("boom".into())
    }
}

/// Registers the [`Failer`] test plugin in `db`.
pub fn register_failer(db: &Db) {
    register_native::<Failer>(db);
}

/// Registers the [`Chorer`] test plugin in `db`.
pub fn register_chorer(db: &Db) {
    register_native::<Chorer>(db);
}

/// Registers the [`Frowner`] test plugin in `db`.
pub fn register_frowner(db: &Db) {
    register_native::<Frowner>(db);
}

/// Registers the [`Noter`] test plugin in `db`.
pub fn register_noter(db: &Db) {
    register_native::<Noter>(db);
}

/// Stores a `noter/note` item `id` on `date` with a two-row `tags` table, so a
/// warning may point at a row of it.
pub fn add_note(store: &mut Store, id: &str, title: &str, date: &str) -> String {
    store
        .conn()
        .execute(
            "INSERT INTO items (id, type_id, title, date, start_min, dur_min)
             VALUES (?1, 'noter/note', ?2, ?3, 600, 30)",
            rusqlite::params![id, title, date],
        )
        .expect("seed note");
    let tags = FieldValue::Rows(vec![
        Row::new().cell("name", CellValue::Text("a".into())),
        Row::new().cell("name", CellValue::Text("b".into())),
    ]);
    store
        .set_field(id, None, "noter", "tags", Phase::Plan, &tags)
        .expect("tags");
    id.to_owned()
}

/// Owns the collection `lists/items` (a name each), checks the window and has
/// one command, `add` (on a day), which puts an entry "Third".
pub struct Lister;

impl Plugin for Lister {
    const HOOKS: &'static [Hook] = &[Hook::Check, Hook::Command];

    fn describe() -> Info {
        Info::new("lists", "Lists", "1.0.0")
            .collection(
                CollectionDef::new("items", "Items", "name")
                    .field_def(FieldDef::setting("name", Kind::text()).placeholder("e.g. Milk"))
                    .unique(["name"]),
            )
            .reads("lists/items")
            .command(
                CommandDef::new("add", "Add item")
                    .keywords(["new"])
                    .target(CommandTarget::Day),
            )
    }

    fn prepare(_: &Invocation) -> Result<Prepared, String> {
        Ok(Prepared::new("Add Third")
            .detail("To Items")
            .edit(Edit::PutEntry(EntryPut {
                collection: "lists/items".into(),
                key: None,
                fields: vec![Field::new("name", FieldValue::Text("Third".into()))],
            })))
    }
}

/// Registers the [`Lister`] test plugin in `db`.
pub fn register_lister(db: &Db) {
    register_native::<Lister>(db);
}

/// Puts the entries `e1` ("First") and `e2` ("Second") into `lists/items`.
pub fn seed_lister_entries(store: &mut Store) {
    let rules = diurna_store::CollectionRules::new(Vec::<String>::new(), 100);
    for (key, name) in [("e1", "First"), ("e2", "Second")] {
        let fields = [Field::new("name", FieldValue::Text(name.into()))];
        store
            .put_collection_entry("lists", "lists/items", &rules, Some(key), &fields)
            .expect("seed entry");
    }
}
