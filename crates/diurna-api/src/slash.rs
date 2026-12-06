//! Slash commands in quick-add (D65): the command list and how a typed line
//! is routed.
//!
//! A line is read in one of four ways, decided by its first token:
//!
//! 1. **Plain text** (no leading `/`): the core's readings of an event. No
//!    plugin is asked and the store is not touched. The slash table is read
//!    only if a later token starts with `/`, to warn when it names a command.
//! 2. **`/todo …`:** one reading carrying a [`TaskFieldsDto`] from the
//!    task-line parser, with its warnings.
//! 3. **A type command** (`/block`, `/sleep`, `/run`, …): the core reads the
//!    rest as that type ([`quick::parse_argument`]), built from the manifest
//!    (label, default length, night = background layer). If the type's plugin
//!    provides `parse` it is asked as well, with the line as typed in `text`
//!    and the title words without the command in `core.words`. The readings
//!    are merged by score and nights are filed (D52).
//! 4. **An unknown command:** the line as an event, with the warning "No
//!    command /slep; added as an event". The token stays in the title.
//!
//! The table comes from the plugin host, which keeps it per plugin epoch
//! ([`PluginHost::slash_set`]).

use diurna_core::builtin::CORE_PLUGIN_ID;
use diurna_core::quick::{self, QuickContext, QuickParse, QuickType};
use diurna_core::slash::{self, misplaced_command_warning, Entry, Resolved, Target};
use diurna_core::tasks::parse_task_line;
use diurna_core::{Date, Minutes};
use diurna_sdk::Field;

use super::clock::Clock;
use super::dto::{QuickReadingDto, SlashCommandDto, SlashKind};
use super::error::ApiError;
use super::nights::file_reading;
use super::parse::date;
use super::parsers;
use crate::plugin_host::{moment, PluginHost, SlashSet};

/// The description of `/todo` in the command list.
const TODO_DESCRIPTION: &str = "Add a todo: due fri !high 45m";

/// The slash commands, built-ins first, then the item types of the plugins
/// that are on and not paused in registration order. Read from the host's
/// cache; no store lock.
pub fn slash_commands(host: &PluginHost) -> Vec<SlashCommandDto> {
    let set = host.slash_set();
    set.table()
        .entries
        .iter()
        .map(|entry| command_dto(&set, entry))
        .collect()
}

/// Checks that `type_id` can have items made or converted into it: a type of
/// a plugin that is on and not paused, or one of the built-in `core/event` and
/// `core/block`. The same list as the slash commands'.
///
/// # Errors
///
/// `invalid` if the type is not registered, or its plugin is off or paused.
pub(super) fn require_creatable_type(host: &PluginHost, type_id: &str) -> Result<(), ApiError> {
    match host.slash_set().type_of(type_id) {
        Some(_) => Ok(()),
        None => Err(ApiError::invalid(format!(
            "unknown item type {type_id:?}, or its plugin is off or paused"
        ))),
    }
}

/// The list entry for one command of the table.
fn command_dto(set: &SlashSet, entry: &Entry) -> SlashCommandDto {
    let aliases = entry
        .aliases
        .iter()
        .chain(&entry.keywords)
        .cloned()
        .collect();
    let (kind, type_id, plugin, description, color) = match &entry.target {
        Target::Todo => (
            SlashKind::Todo,
            None,
            None,
            TODO_DESCRIPTION.to_owned(),
            None,
        ),
        Target::Type { type_id, plugin } => {
            let data = set.type_of(type_id);
            let builtin = plugin == CORE_PLUGIN_ID;
            let description = match data {
                Some(data) if !builtin => format!("New {} · {}", entry.label, data.plugin_name),
                _ => format!("New {}", entry.label),
            };
            (
                SlashKind::Type,
                Some(type_id.clone()),
                (!builtin).then(|| plugin.clone()),
                description,
                data.map(|d| d.color.clone()).filter(|c| !c.is_empty()),
            )
        }
    };
    SlashCommandDto {
        name: entry.name.clone(),
        aliases,
        kind,
        type_id,
        plugin,
        label: entry.label.clone(),
        description,
        color,
    }
}

/// The date and time the line is read against, and the preset names.
struct When<'a> {
    today: Date,
    now_min: Minutes,
    selected: Date,
    presets: &'a [&'a str],
}

impl<'a> When<'a> {
    /// The parser's context for a line read as `ty`, warning about the
    /// command names in `commands`.
    fn context<'b>(&'b self, ty: &'b QuickType, commands: &'b [&'b str]) -> QuickContext<'b> {
        QuickContext {
            today: self.today,
            now_min: self.now_min,
            selected_date: self.selected,
            presets: self.presets,
            ty,
            commands,
        }
    }
}

/// Reads `input` as described in the module docs. `settings` gives the stored
/// settings of a plugin and is called only for a plugin that is asked.
///
/// # Errors
///
/// `invalid` if `selected_date` is malformed; `internal` if the clock's now
/// is out of range or `settings` fails.
pub(super) fn read_line(
    host: &PluginHost,
    preset_names: &[String],
    clock: &dyn Clock,
    input: &str,
    selected_date: &str,
    settings: &dyn Fn(&str) -> Result<Vec<Field>, ApiError>,
) -> Result<Vec<QuickReadingDto>, ApiError> {
    let selected = date(selected_date)?;
    let (today, now_min) = clock.today_and_now_min()?;
    let names: Vec<&str> = preset_names.iter().map(String::as_str).collect();
    let when = When {
        today,
        now_min,
        selected,
        presets: &names,
    };
    let event = QuickType::event();
    // Plain text: no table unless a later `/word` might name a command.
    if !input.split_whitespace().any(|token| token.starts_with('/')) {
        return Ok(event_readings(&when, &event, input, &[], None));
    }
    let set = host.slash_set();
    let table = set.table();
    let all_commands = table.command_names();
    match slash::resolve(table, input) {
        Resolved::Plain => Ok(event_readings(&when, &event, input, &all_commands, None)),
        Resolved::Unknown { warning, .. } => Ok(event_readings(
            &when,
            &event,
            input,
            &all_commands,
            Some(&warning),
        )),
        Resolved::Command { entry, rest } => match &entry.target {
            Target::Todo => Ok(todo_readings(rest, &when, &all_commands)),
            Target::Type { type_id, plugin } => {
                let ty = set.type_of(type_id).ok_or_else(|| {
                    ApiError::internal(format!("slash table names unknown type `{type_id}`"))
                })?;
                let commands = table.command_names_after(entry);
                let core = quick::parse_argument(rest, &when.context(&ty.quick, &commands));
                let found = if entry.parse {
                    ask_plugin(host, clock, plugin, input, &core, &when, settings)?
                } else {
                    Vec::new()
                };
                let core = core.into_iter().map(Into::into).collect();
                parsers::merge_readings(core, found)
                    .into_iter()
                    .map(|reading| file_reading(host, reading))
                    .collect()
            }
        },
    }
}

/// The core's readings of `input` as an event, each carrying `warning` if
/// there is one.
fn event_readings(
    when: &When<'_>,
    event: &QuickType,
    input: &str,
    commands: &[&str],
    warning: Option<&str>,
) -> Vec<QuickReadingDto> {
    quick::parse_readings(input, &when.context(event, commands))
        .into_iter()
        .map(|parse| {
            let mut reading = QuickReadingDto::from(parse);
            reading.warnings.extend(warning.map(str::to_owned));
            reading
        })
        .collect()
}

/// The reading of `/todo <rest>`: the task line's fields and warnings. None
/// while nothing is left of the text once the fields are taken out, because
/// there is nothing to add yet.
///
/// The modifiers of an item (`+todos`, `+preset`) and a later `/command` are
/// words of the todo here; each stays in the text and is warned about, so the
/// user sees why it did nothing. `commands` are the names a later `/name` may
/// be.
fn todo_readings(rest: &str, when: &When<'_>, commands: &[&str]) -> Vec<QuickReadingDto> {
    let mut line = parse_task_line(rest, when.today);
    if line.fields.text.is_empty() {
        return Vec::new();
    }
    for raw in rest.split_whitespace() {
        let token = raw.to_lowercase();
        let token = token.strip_suffix(',').unwrap_or(&token);
        let warning = if token == "+todos" {
            Some("+todos only opens a task block; it is a word of the todo here".to_owned())
        } else if token
            .strip_prefix('+')
            .is_some_and(|name| when.presets.iter().any(|p| p.to_lowercase() == name))
        {
            Some(format!("{token} is a word of the todo here, not a preset"))
        } else {
            token
                .strip_prefix('/')
                .filter(|name| commands.contains(name))
                .map(misplaced_command_warning)
        };
        if let Some(warning) = warning.filter(|w| !line.warnings.contains(w)) {
            line.warnings.push(warning);
        }
    }
    vec![QuickReadingDto {
        title: rest.trim().to_owned(),
        date: when.selected.to_string(),
        warnings: line.warnings,
        todo: Some(line.fields.into()),
        ..QuickReadingDto::default()
    }]
}

/// Asks `plugin` to read `input`, given the core's first reading `core`.
/// Returns the readings with their scores; none if the plugin is off, paused
/// or fails.
fn ask_plugin(
    host: &PluginHost,
    clock: &dyn Clock,
    plugin: &str,
    input: &str,
    core: &[QuickParse],
    when: &When<'_>,
    settings: &dyn Fn(&str) -> Result<Vec<Field>, ApiError>,
) -> Result<Vec<(f32, QuickReadingDto)>, ApiError> {
    let Some(first) = core.first() else {
        return Ok(Vec::new());
    };
    let line = parsers::Line {
        text: input,
        selected: when.selected,
        core: first,
    };
    parsers::plugin_readings(host, moment(clock)?, plugin, &line, settings)
}
