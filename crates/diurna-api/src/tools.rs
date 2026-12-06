//! Cross-cutting tools: search, undo and quick-add.
//!
//! These operate on the whole store rather than one entity: [`search`] over
//! items and todos, [`undo`] over the undo log, and the quick-add pair
//! [`parse_readings`] and [`quick_add`]. The parser works in two steps so the
//! UI can show the alternatives: it turns a typed line into
//! [`QuickReadingDto`]s (needing only the [`Clock`]), and the reading the user
//! picks is passed back to [`quick_add`] to create the item.
//!
//! # Examples
//!
//! ```
//! use std::sync::Arc;
//! use diurna_api::{self as api, FixedClock};
//! use diurna_store::Store;
//!
//! # fn main() -> Result<(), diurna_api::ApiError> {
//! // 2026-10-11 10:20:30 in UTC+2.
//! let clock = FixedClock::new(1_791_706_830_000, 2 * 3600);
//! let mut store = Store::open_in_memory().expect("in-memory store");
//! let host = api::builtin_host(&store, Arc::new(clock), None).expect("built-in plugins");
//! let readings = api::parse_readings(&store, &host, &clock, "gym 6pm 1h", "2026-10-11")?;
//! let id = api::quick_add(&mut store, &host, &clock, readings[0].clone())?.id;
//!
//! let item = api::get_item(&store, &id)?.expect("the item exists");
//! assert_eq!((item.title.as_str(), item.start_min, item.dur_min), ("Gym", 1080, 60));
//! assert_eq!(api::next_undo_label(&store)?.as_deref(), Some("Add item"));
//! # Ok(())
//! # }
//! ```

use diurna_builtin::overhead::{self, Preset};
use diurna_core::builtin::{BLOCK_TYPE_ID, CORE_PLUGIN_ID};
use diurna_core::tasks::{parse_task_line, BLOCK_OPEN_FIELD};
use diurna_host::{validate_field_write, Change};
use diurna_sdk::{Field, FieldValue, Phase};
use diurna_store::{NewEntry, NewItem, PlannedItem, Store};

use super::clock::Clock;
use super::dto::{
    AddedManyDto, AddedTaskDto, QuickReadingDto, SearchHitDto, SearchPageDto, UndoneDto,
};
use super::error::ApiError;
use super::plugins::ask_write_validator;
use crate::plugin_host::{now_ms, PluginHost};

/// Searches items (title, series note, day notes) and todos; "today" comes
/// from the clock. A blank query finds nothing.
///
/// # Errors
///
/// `internal` if the clock's today is out of range or a stored row is corrupt.
pub fn search(
    store: &Store,
    clock: &dyn Clock,
    query: &str,
) -> Result<Vec<SearchHitDto>, ApiError> {
    let hits = store.search(query, clock.today()?)?;
    Ok(hits.into_iter().map(Into::into).collect())
}

/// How many search hits the app asks for (D128): the rest are counted, not
/// built. The command line's `search` does not use it and lists everything.
pub const SEARCH_LIMIT: usize = 200;

/// Like [`search`], but returns only the first `limit` hits (the same hits in
/// the same order) and how many there are in all, so the caller can say how
/// many it left out (D128). The hits past the limit are counted, not built.
///
/// # Errors
///
/// As [`search`].
pub fn search_page(
    store: &Store,
    clock: &dyn Clock,
    query: &str,
    limit: usize,
) -> Result<SearchPageDto, ApiError> {
    let page = store.search_page(query, clock.today()?, limit)?;
    Ok(page.into())
}

/// Reverts the most recent change; `None` when there is nothing to undo.
/// An unreplayable step is discarded and reported as `undo_failed`.
///
/// # Errors
///
/// `undo_failed` as described; `internal` on a database failure.
pub fn undo(store: &mut Store) -> Result<Option<UndoneDto>, ApiError> {
    Ok(store.undo()?.map(Into::into))
}

/// Reverts the most recent change if it is the step `step` (the `undo_step`
/// of the result of the change it names), so that an Undo button on a message
/// reverts that change and never a later one.
///
/// # Errors
///
/// `undo_superseded` if `step` is not the newest step (a later change was
/// recorded, it was undone already, or there is no history); nothing is
/// changed then. `undo_failed` and `internal` as for [`undo`].
pub fn undo_step(store: &mut Store, step: i64) -> Result<UndoneDto, ApiError> {
    Ok(store.undo_if(step)?.into())
}

/// A result that says which undo step its change recorded (see [`recording`]).
pub(crate) trait RecordsStep {
    /// Sets the step, `None` if the change recorded none.
    fn set_undo_step(&mut self, step: Option<i64>);
}

macro_rules! records_step {
    ($($dto:ty),* $(,)?) => {$(
        impl RecordsStep for $dto {
            fn set_undo_step(&mut self, step: Option<i64>) {
                self.undo_step = step;
            }
        }
    )*};
}

records_step!(
    super::dto::AcceptedDto,
    super::dto::DismissedDto,
    super::dto::CommandRunDto,
    AddedTaskDto,
    super::dto::TypeChangedDto,
    super::dto::AppliedDto,
    super::dto::OccurrenceEditedDto,
    super::dto::ItemDeletedDto,
    super::dto::CopiedDto,
    super::dto::AddedManyDto,
);

/// Runs a change and reports the undo step it recorded in its result (D87).
///
/// The step is the one the store committed **on this connection** for the
/// change ([`Store::committed_step`]), not the newest step in the file:
/// since D127 the command line writes beside the running app, and its commit
/// can land between this change and any later read of the newest step. A change
/// that recorded nothing (the store drops a step that logged no row), or that
/// was a no-op, leaves `None` and so no Undo is offered for it.
pub(crate) fn recording<T: RecordsStep>(
    store: &mut Store,
    change: impl FnOnce(&mut Store) -> Result<T, ApiError>,
) -> Result<T, ApiError> {
    store.forget_committed_step();
    let mut result = change(store)?;
    result.set_undo_step(store.committed_step());
    Ok(result)
}

/// The label of the change [`undo`] would revert, such as `Edit item`.
///
/// # Errors
///
/// `internal` on a database failure.
pub fn next_undo_label(store: &Store) -> Result<Option<String>, ApiError> {
    Ok(store.next_undo_label()?)
}

/// The overhead presets stored in the `core-overhead/presets` setting, read
/// leniently (a missing or malformed setting is no presets). The setting is a
/// rows value; the legacy text of before contract 0.2 is still read while it
/// awaits its upgrade.
fn stored_presets(store: &Store) -> Result<Vec<Preset>, ApiError> {
    let settings = store.settings(overhead::PLUGIN_ID)?;
    Ok(settings
        .iter()
        .find(|f| f.key == overhead::PRESETS)
        .map(|f| overhead::presets_of(&f.value))
        .unwrap_or_default())
}

/// The names of the stored overhead presets, which is all the quick-add parser
/// needs from the store. `Db::parse_readings` keeps them in the plugin host so
/// that typing does not take the store lock.
///
/// # Errors
///
/// `internal` if the stored setting cannot be read.
pub fn preset_names(store: &Store) -> Result<Vec<String>, ApiError> {
    Ok(stored_presets(store)?.into_iter().map(|p| p.name).collect())
}

/// Reads the overhead preset names from `store` into the plugin host's cache,
/// or empties the cache if the read fails (the next parse reads them again and
/// reports the error). Call it with the store lock held, after the change
/// that may have altered the presets, so no other change slips in between.
pub fn refresh_preset_names(store: &Store, host: &PluginHost) {
    match preset_names(store) {
        Ok(names) => host.set_preset_names(names.into()),
        Err(_) => host.forget_preset_names(),
    }
}

/// Parses a quick-add line into readings (best first, then alternatives for
/// Tab). `today` and the current minute (rounded up when seconds have
/// elapsed) come from the clock. A line without a leading `/` is an event; a
/// slash command (`/block`, `/sleep`, `/todo`, …) reads it as that type, and
/// asks the type's plugin if it has a parser (see [`slash_commands`] and
/// `slash`). A `+name` token, or a title equal to a name, selects an overhead
/// preset from the `core-overhead/presets` setting (read from `store`); the
/// reading carries the preset's name as stored. A night is answered filed
/// under the date it starts on (D52).
///
/// [`slash_commands`]: super::slash_commands
///
/// # Errors
///
/// `invalid` if `selected_date` is malformed; `internal` if the clock's now is
/// out of range or a stored setting is corrupt.
pub fn parse_readings(
    store: &Store,
    host: &PluginHost,
    clock: &dyn Clock,
    input: &str,
    selected_date: &str,
) -> Result<Vec<QuickReadingDto>, ApiError> {
    parse_readings_merged(
        host,
        &preset_names(store)?,
        clock,
        input,
        selected_date,
        &|plugin| Ok(store.settings(plugin)?),
    )
}

/// Like [`parse_readings`], with the overhead preset names already read (see
/// [`preset_names`]) and the plugins' settings read on demand: `settings`
/// gives the stored settings of a plugin and is called only for a plugin that
/// is asked, so a plain line needs no store at all.
///
/// The core's readings score [`CORE_SCORE`](super::CORE_SCORE) and are merged
/// with the asked plugin's by score (ties keep the core's first, D55).
///
/// # Errors
///
/// `invalid` if `selected_date` is malformed; `internal` if the clock's now is
/// out of range or `settings` fails.
pub fn parse_readings_merged(
    host: &PluginHost,
    preset_names: &[String],
    clock: &dyn Clock,
    input: &str,
    selected_date: &str,
    settings: &dyn Fn(&str) -> Result<Vec<Field>, ApiError>,
) -> Result<Vec<QuickReadingDto>, ApiError> {
    super::slash::read_line(host, preset_names, clock, input, selected_date, settings)
}

/// Creates the item a reading describes and returns its id with the warnings
/// of a `/todo` reading (none for an item).
///
/// When the reading names an overhead preset that is still stored, the
/// preset's `before` and `after` chains are written as the item's
/// `core-overhead` plan fields in the same undo step (series-level for a
/// repeating item), after the host validated them like [`set_plugin_field`]
/// does. An empty chain writes nothing. A preset that has since been removed
/// is ignored: the item is still created. A reading a plugin's parser made
/// (`plugin` set) creates the item with the reading's plan fields, each
/// checked as a field write of that plugin and written in the same undo step.
/// A reading with `open` (`+todos`, only for a `core/block`) also writes the
/// block's `core` field `open` in that step (series-level for a repeating
/// block). The change is reported to the host.
///
/// A reading with `todo` set (`/todo`) adds a todo instead of an item: the
/// reading's `title`, the task line as typed, goes to
/// [`add_task_line`](super::add_task_line) (no parent, no link), and the
/// result is the todo's id and the warnings of the task-line parser. Its
/// other fields are not used.
///
/// [`set_plugin_field`]: super::set_plugin_field
///
/// # Errors
///
/// `invalid` for a type that is not registered or whose plugin is off or
/// paused, a malformed date or repeat rule, a reading that is `open`
/// but not a `core/block`, or a value the store refuses (a negative
/// duration, an empty type id, or a preset chain the plugin's field limits refuse); for a todo,
/// as [`add_task_line`](super::add_task_line): `invalid` if nothing is left of
/// the text once the fields are taken out.
pub fn quick_add(
    store: &mut Store,
    host: &PluginHost,
    clock: &dyn Clock,
    reading: QuickReadingDto,
) -> Result<AddedTaskDto, ApiError> {
    super::tools::recording(store, |store| {
        if reading.todo.is_some() {
            return super::add_task_line(store, clock, &reading.title, None, None);
        }
        let planned = plan_reading(store, host, clock, reading)?;
        let plans: Vec<(&str, &[Field])> = planned
            .plans
            .iter()
            .map(|(namespace, plan)| (namespace.as_str(), plan.as_slice()))
            .collect();
        let id = store.create_item_with_plans(&planned.item, &plans, None)?;
        host.on_change(&Change::item([planned.item.type_id]), now_ms(clock));
        Ok(AddedTaskDto {
            id,
            warnings: Vec::new(),
            undo_step: None,
        })
    })
}

/// The checking half of [`quick_add`] for a reading that makes an item: the
/// type must be creatable, a plugin's reading and the `+preset` are checked
/// and turned into plan fields, `+todos` into the block's `open` field. Writes
/// nothing.
fn plan_reading(
    store: &Store,
    host: &PluginHost,
    clock: &dyn Clock,
    reading: QuickReadingDto,
) -> Result<PlannedItem, ApiError> {
    // The preview may be older than a plugin switch: a type paused since can't be created.
    super::slash::require_creatable_type(host, &reading.type_id)?;
    // The parser's answer is filed already; a reading from elsewhere is filed here (D52).
    let reading = super::nights::file_reading(host, reading)?;
    let from_plugin = reading
        .plugin
        .as_deref()
        .map(|plugin| reading_plan(store, host, clock, plugin, &reading))
        .transpose()?;
    let preset = reading.preset.clone();
    let open = reading.open;
    let item = NewItem::try_from(reading)?;
    if open && item.type_id != BLOCK_TYPE_ID {
        return Err(ApiError::invalid(format!(
            "only a `{BLOCK_TYPE_ID}` can be open for todos, not `{}`",
            item.type_id
        )));
    }
    // The plugin's plan fields and the `+preset` of the line are both written.
    let (namespace, mut plan) = from_plugin.unwrap_or_default();
    let (preset_namespace, preset_plan) =
        selected_preset_plan(store, host, clock, preset.as_deref(), &item.type_id)?;
    let (preset_namespace, preset_plan) = if preset_namespace == namespace {
        plan.extend(preset_plan);
        (String::new(), Vec::new())
    } else {
        (preset_namespace, preset_plan)
    };
    // `+todos` is the block's own `open` field, written in the same step.
    let open_plan = if open {
        vec![Field::new(BLOCK_OPEN_FIELD, FieldValue::Flag(true))]
    } else {
        Vec::new()
    };
    Ok(PlannedItem {
        item,
        plans: vec![
            (namespace, plan),
            (preset_namespace, preset_plan),
            (CORE_PLUGIN_ID.to_owned(), open_plan),
        ],
    })
}

/// One reading or task line checked and ready to write with [`add_planned`]:
/// [`plan_quick_add`] and [`plan_task_line`] make it and write nothing.
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedAdd {
    entry: NewEntry,
    type_id: Option<String>,
    warnings: Vec<String>,
}

impl PlannedAdd {
    /// What the line did not use and left in the text (a reading's own
    /// warnings and a task line's), in plain words; empty for a clean line.
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// Whether it adds a todo rather than an item.
    pub fn is_todo(&self) -> bool {
        matches!(self.entry, NewEntry::Task(_))
    }
}

/// Checks a reading as [`quick_add`] does and returns what it would write,
/// without writing: the same refusals (a type or plugin that is off or paused,
/// a plugin's fields, a preset's chains, a malformed date), and for `/todo`
/// the task line read against the clock's today and checked (not blank, an
/// estimate in range). Use it to find the first bad line of several before
/// [`add_planned`] writes them all.
///
/// # Errors
///
/// As [`quick_add`], and `internal` if the clock's today is out of range.
pub fn plan_quick_add(
    store: &Store,
    host: &PluginHost,
    clock: &dyn Clock,
    reading: QuickReadingDto,
) -> Result<PlannedAdd, ApiError> {
    if reading.todo.is_some() {
        let mut planned = plan_task_line(clock, &reading.title)?;
        // The reading's own warnings come first, without repeating a task line's.
        let mut warnings = reading.warnings;
        for warning in planned.warnings.drain(..) {
            if !warnings.contains(&warning) {
                warnings.push(warning);
            }
        }
        planned.warnings = warnings;
        return Ok(planned);
    }
    let warnings = reading.warnings.clone();
    let planned = plan_reading(store, host, clock, reading)?;
    let type_id = planned.item.type_id.clone();
    // The store's own refusals (a duration over a day, a series that ends
    // before it starts, a plan field it does not accept) surface here, where
    // the caller can say which line, not later in `add_planned`.
    let entry = NewEntry::Item(planned);
    entry.check()?;
    Ok(PlannedAdd {
        type_id: Some(type_id),
        entry,
        warnings,
    })
}

/// Reads `text` as a task line against the clock's today (see
/// [`add_task_line`](super::add_task_line)) and checks it, without writing: a
/// todo with no parent and no link.
///
/// # Errors
///
/// `invalid` if nothing is left of the text once the fields are taken out;
/// `internal` if the clock's today is out of range.
pub fn plan_task_line(clock: &dyn Clock, text: &str) -> Result<PlannedAdd, ApiError> {
    let line = parse_task_line(text, clock.today()?);
    let entry = NewEntry::Task(super::todos::new_task(line.fields, None, None)?);
    entry.check()?;
    Ok(PlannedAdd {
        entry,
        type_id: None,
        warnings: line.warnings,
    })
}

/// Writes everything [`plan_quick_add`] and [`plan_task_line`] planned, in
/// order, as one undo step (`Add items`, `Add todos` or `Add items and todos`),
/// and tells the host once which item types changed. The ids come back in the
/// order given. An empty list writes nothing and records no step.
///
/// # Errors
///
/// As [`Store::create_entries`]; nothing is written on error.
pub fn add_planned(
    store: &mut Store,
    host: Option<&PluginHost>,
    clock: &dyn Clock,
    planned: Vec<PlannedAdd>,
) -> Result<AddedManyDto, ApiError> {
    let items = planned.iter().filter(|p| !p.is_todo()).count();
    let label = match (items, planned.len() - items) {
        (_, 0) => "Add items",
        (0, _) => "Add todos",
        _ => "Add items and todos",
    };
    let mut type_ids: Vec<String> = planned.iter().filter_map(|p| p.type_id.clone()).collect();
    type_ids.sort();
    type_ids.dedup();
    let entries: Vec<NewEntry> = planned.into_iter().map(|p| p.entry).collect();
    recording(store, |store| {
        let ids = store.create_entries(&entries, label)?;
        if let (Some(host), false) = (host, type_ids.is_empty()) {
            host.on_change(&Change::item(type_ids), now_ms(clock));
        }
        Ok(AddedManyDto {
            ids,
            undo_step: None,
        })
    })
}

/// The plan fields of the overhead preset `name` a core reading selected,
/// written on an item of type `type_id`, with their namespace; none if it
/// selected no preset, or one that has since been removed.
fn selected_preset_plan(
    store: &Store,
    host: &PluginHost,
    clock: &dyn Clock,
    name: Option<&str>,
    type_id: &str,
) -> Result<(String, Vec<Field>), ApiError> {
    let Some(name) = name else {
        return Ok((String::new(), Vec::new()));
    };
    match stored_presets(store)?.into_iter().find(|p| p.name == name) {
        Some(preset) => preset_plan(host, clock, type_id, preset),
        None => Ok((String::new(), Vec::new())),
    }
}

/// The plan fields a plugin's reading writes on the new item, checked as an
/// accepted proposal and a field write are: the item type is one of the
/// plugin's own, each field is declared by the plugin for the plan phase and
/// fits it (put into declared form), the `ref`s name entries that exist
/// (all of them are new) and the plugin's validator accepts the value. Returns
/// the plugin's namespace and the fields.
fn reading_plan(
    store: &Store,
    host: &PluginHost,
    clock: &dyn Clock,
    plugin: &str,
    reading: &QuickReadingDto,
) -> Result<(String, Vec<Field>), ApiError> {
    let status = host.registry().status(plugin)?;
    if !status.enabled || status.health.is_paused() {
        return Err(ApiError::invalid(format!(
            "plugin `{plugin}` is off or paused, so its reading can't be added"
        )));
    }
    let info = host.registry().info(plugin)?;
    if !info.item_types.iter().any(|t| t.id == reading.type_id) {
        return Err(ApiError::invalid(format!(
            "`{}` is not an item type of plugin `{plugin}`",
            reading.type_id
        )));
    }
    let mut plan = Vec::new();
    for field in &reading.plan {
        let write = validate_field_write(
            &info,
            &reading.type_id,
            &field.key,
            Phase::Plan,
            &field.value,
        )?;
        super::plugins::check_value_refs(
            host,
            store,
            &info,
            Some(&reading.type_id),
            write.key,
            &write.value,
            None,
        )?;
        ask_write_validator(host, clock, &write)?;
        plan.push(Field::new(write.key, write.value.into_owned()));
    }
    Ok((plugin.to_owned(), plan))
}

/// The plan fields a preset writes on an item of type `type_id`, with the
/// namespace to store them under: both chains are validated first (an empty
/// chain is left out; the plugin's own validator is asked too), and the
/// namespace, keys and values are the validated, normalised ones.
fn preset_plan(
    host: &PluginHost,
    clock: &dyn Clock,
    type_id: &str,
    preset: Preset,
) -> Result<(String, Vec<Field>), ApiError> {
    let info = host.registry().info(overhead::PLUGIN_ID)?;
    let mut namespace = String::new();
    let mut plan = Vec::new();
    for (key, chain) in [
        (overhead::BEFORE, preset.before),
        (overhead::AFTER, preset.after),
    ] {
        if chain.is_empty() {
            continue;
        }
        let value = FieldValue::Segments(chain);
        let write = validate_field_write(&info, type_id, key, Phase::Plan, &value)?;
        // The plugin has its say like on any write of its fields.
        ask_write_validator(host, clock, &write)?;
        namespace = write.plugin.to_owned();
        plan.push(Field::new(write.key, write.value.into_owned()));
    }
    Ok((namespace, plan))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A result that only keeps the step, to look at what `recording` sets.
    struct Stepped(Option<i64>);

    impl RecordsStep for Stepped {
        fn set_undo_step(&mut self, step: Option<i64>) {
            self.0 = step;
        }
    }

    fn two_connections() -> (tempfile::TempDir, Store, Store) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("diurna.sqlite");
        let mine = Store::open(&path).unwrap();
        let theirs = Store::open(&path).unwrap();
        (dir, mine, theirs)
    }

    #[test]
    fn recording_names_this_connections_step_when_another_process_commits_after_it() {
        let (_dir, mut mine, mut theirs) = two_connections();
        let mut my_step = None;
        let result = recording(&mut mine, |store| {
            store.add_todo("Mine")?;
            my_step = store.next_undo()?.map(|s| s.id);
            // Another process (a guest CLI, D127) commits between this change
            // and the read of its step.
            theirs.add_todo("Theirs")?;
            Ok(Stepped(None))
        })
        .unwrap();
        let their_step = theirs.next_undo().unwrap().unwrap().id;
        assert_ne!(my_step, Some(their_step));
        assert_eq!(result.0, my_step, "the step of this connection's change");
    }

    #[test]
    fn a_recording_inside_a_recording_leaves_the_step_for_the_outer_one() {
        let (_dir, mut mine, _theirs) = two_connections();
        let result = recording(&mut mine, |store| {
            // As `quick_add`'s todo path does: the inner call reads the step.
            let inner = recording(store, |store| {
                store.add_todo("Mine")?;
                Ok(Stepped(None))
            })?;
            assert!(inner.0.is_some());
            Ok(Stepped(None))
        })
        .unwrap();
        assert_eq!(result.0, mine.next_undo().unwrap().map(|s| s.id));
        assert!(result.0.is_some());
    }

    #[test]
    fn recording_gives_no_step_for_a_change_that_recorded_none_even_if_another_committed() {
        let (_dir, mut mine, mut theirs) = two_connections();
        mine.add_todo("Earlier").unwrap();
        let result = recording(&mut mine, |_| {
            theirs.add_todo("Theirs")?;
            Ok(Stepped(Some(0)))
        })
        .unwrap();
        assert_eq!(result.0, None);
    }
}
