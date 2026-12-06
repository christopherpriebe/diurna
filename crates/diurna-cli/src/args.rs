//! The command line, read with the standard library only.
//!
//! Options may stand anywhere among the words; `--` ends them, so a todo can
//! be about `--json`. Words after the command are the command's arguments.

use crate::error::CliError;
use crate::input::Numbered;

/// The usage text printed by `diurna help`.
pub const USAGE: &str = "\
Usage: diurna [--data-dir DIR] [--json] <command> [args]

Commands:
  day [show] [DATE]          one day's occurrences (default today)
  week [show] [DATE]         Monday to Sunday of the week holding DATE (default today)
  task list [--all]          open todos as a tree (--all: done ones too)
  task add TEXT...           a todo from a task line: Write report due fri !high 1h30
  task edit [--no-due] [--no-priority] [--no-estimate] ID TEXT...
                             a todo takes the text of a task line and the fields it states
  task done ID               mark a todo done (with its open parts)
  task reopen ID             mark a todo open again
  task delete ID             delete a todo with its parts
  task move ID --under PARENT | --top
                             make a todo a part of another todo (its parts move with it), or a root again
  task link ID ITEM [DATE]   link a todo to an item's occurrence (DATE for a series)
  task unlink ID             detach a todo from its block
  delete ID [DATE]           delete an item; of a series only DATE's day, or all of it with --series
  edit [--series | --following] ID [DATE] LINE...
                             an item takes what a quick-add line states (title, time, length,
                             date); a series needs DATE (that day becomes its own item),
                             --series, or edit --following ID DATE LINE (that day and the
                             ones after); edit --series ID DATE moves a series' first day
  type [--series | --following] ID TYPE [DATE]
                             change an item's type (event, block, sleep, ...); of a series
                             DATE (that day becomes its own item), --following DATE or --series
  repeat ID RULE [DATE]      change how an item repeats: daily, weekdays, weekly; never DATE keeps
                             only that day of a series
  repeat ID until DATE|never the last day of a series, or no end
  add [--dry-run] LINE...    the quick-add line: Gym tomorrow 6pm 1h | /block 9am-12pm Deep work | /todo ...
                             add --lines -: every line of standard input, one undo step
  search TEXT...             items (titles and notes) and todos that contain TEXT
  undo STEP                  revert the change with that STEP, if it is still the newest (a write
                             prints `undo: diurna undo STEP` on a terminal's stderr; --json has undo_step)
  backup [PATH]              copy the database to backups/diurna-DATE-HHMM.sqlite, or into the
                             folder PATH, or to the new file PATH (works while Diurna runs)
  data-dir                   print the data folder in use
  help, -h, --help           this text
  --version, -V              the version (with --json: {\"version\": ...})

Options:
  --data-dir DIR   the data folder (also --data-dir=DIR; else $DIURNA_DATA_DIR, else Diurna's own folder)
  --json           print one JSON object instead of text (errors too, on stderr)
  --all            with task list: the done todos too
  --series         with delete: confirm deleting every day of a series; with edit: edit every day
                   (a lone DATE moves the series' first day); with type: change every day
  --following      with type or edit: change the given DATE and the days after it
  --lines          with add or task add, then -: every line of standard input, all one undo step
  --no-due, --no-priority, --no-estimate
                   with task edit: clear that field (the line must not state it)
  --under PARENT, --under=PARENT, --top
                   with task move: the new parent, or no parent
  --               end of options; the rest are words

A lone - for the line of add, task add, edit ID [DATE] and task edit ID reads that
line from standard input (one line; use -- to mean a literal -).

DATE is today, tomorrow (tmr, tmrw), yesterday, a weekday (the next one), M/D or YYYY-MM-DD.
In edit ID [DATE] LINE a first word that reads as a date is the DATE, so a title that starts
with one (Friday dinner) needs a DATE before it: edit ID fri Friday dinner.
A word that starts with a dash is an option; put -- before words of a line that do (add -- Fix -h).
ID is the id that task list, day and week print at the end of a line, or any
unique start of an id of 4 or more characters (--json shows the whole ids).
Reading and changing data work while Diurna is running; only add, edit and type are
refused (exit 3) when the running Diurna is a different build of the built-in plugins.
Exit codes: 0 done, 1 failed, 2 usage mistake, 3 Diurna runs a different build (add, edit, type).
";

/// What the command line asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Print the usage on stdout.
    Help,
    /// Print the version.
    Version,
    /// One day; `None` is today.
    Day(Option<String>),
    /// The week of a day; `None` is this week.
    Week(Option<String>),
    /// The todos; `all` includes the done ones.
    TaskList {
        /// Include done todos.
        all: bool,
    },
    /// A todo from a task line.
    TaskAdd(String),
    /// A todo from each line of standard input, as one undo step (D121). The
    /// parser leaves the lines empty; `input::resolve`
    /// reads them.
    TaskAddLines(Vec<Numbered>),
    /// A todo takes the text of a task line and the fields it states.
    TaskEdit {
        /// The id, whole or its start.
        id: String,
        /// The task line, its words joined with single spaces.
        text: String,
        /// The fields to clear.
        clear: Clear,
    },
    /// Delete a todo with its parts.
    TaskDelete(String),
    /// Move a todo under another todo, or to the top.
    TaskMove {
        /// The id of the todo, whole or its start.
        id: String,
        /// Where it goes.
        to: MoveTo,
    },
    /// Link a todo to an occurrence of an item.
    TaskLink {
        /// The id of the todo, whole or its start.
        id: String,
        /// The id of the item, whole or its start.
        item: String,
        /// The occurrence's day; `None` is the one day of a one-off.
        date: Option<String>,
    },
    /// Detach a todo from its block.
    TaskUnlink(String),
    /// Search items and todos for text.
    Search(String),
    /// Mark a todo done.
    TaskDone(String),
    /// Mark a todo open again.
    TaskReopen(String),
    /// Delete an item, or one day of a series.
    Delete {
        /// The id, whole or its start.
        id: String,
        /// The one day of a series to delete; `None` deletes the item.
        date: Option<String>,
        /// Confirms deleting every day of a series.
        series: bool,
    },
    /// An item takes what a quick-add line states.
    Edit {
        /// The id, whole or its start.
        id: String,
        /// The words after the id: an optional date first (decided with the
        /// clock, since a word is a date only if the day parser reads it),
        /// then the line.
        words: Vec<String>,
        /// Edit every day of a series.
        series: bool,
    },
    /// Change an item's type.
    Type {
        /// The id, whole or its start.
        id: String,
        /// The type as typed: a slash name or alias, with or without the
        /// slash, or a full type id. Resolved once the host is running.
        ty: String,
        /// The day of a series to change (with `following`, the first day);
        /// `None` for a one-off or with `series`.
        date: Option<String>,
        /// Change every day of a series.
        series: bool,
        /// Change `date` and the days after it.
        following: bool,
    },
    /// Change how an item repeats.
    Repeat {
        /// The id, whole or its start.
        id: String,
        /// The new rule, or `RepeatRule::Never`.
        rule: RepeatRule,
        /// With `never` on a series: the one day it keeps.
        date: Option<String>,
    },
    /// Set or clear the last day of a series.
    RepeatUntil {
        /// The id, whole or its start.
        id: String,
        /// The last day, or none.
        end: End,
    },
    /// An item takes what a quick-add line states, from one day of a series
    /// on.
    EditFollowing {
        /// The id, whole or its start.
        id: String,
        /// The words after the id: the DATE of the first day to change, then
        /// the line. The DATE is checked once the clock is known.
        words: Vec<String>,
    },
    /// Every line of standard input as a quick-add line, all as one undo step
    /// (D121). The parser leaves the lines empty;
    /// `input::resolve` reads them.
    AddLines {
        /// Parse and say what would be added, write nothing.
        dry_run: bool,
        /// The non-blank lines, numbered as they stand in the input.
        lines: Vec<Numbered>,
    },
    /// A quick-add line.
    Add {
        /// Parse and say what would be added, write nothing.
        dry_run: bool,
        /// The words of the line, joined with single spaces.
        line: String,
    },
    /// Revert the newest change, if it is this step.
    Undo(i64),
    /// Print the data folder.
    DataDir,
    /// Write a copy of the database, as the app's "Back up now" does: to
    /// `backups/` without a path, else to the path given (D122), which is a
    /// folder (the default file name goes in it) or a new file. Relative to
    /// the current directory, as typed.
    Backup(Option<String>),
}

/// The rule `repeat` sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepeatRule {
    /// Every day.
    Daily,
    /// Monday to Friday.
    Weekdays,
    /// Every week, on the weekday of the item.
    Weekly,
    /// No repeat: a series becomes the one day it keeps.
    Never,
}

impl RepeatRule {
    /// The rule a word names, in any case: the words the quick-add line
    /// reads (`daily`, `everyday`, `weekdays`, `weekday`, `weekly`) and
    /// `never` or `none`.
    pub fn from_word(word: &str) -> Option<Self> {
        match word.to_lowercase().as_str() {
            "daily" | "everyday" => Some(Self::Daily),
            "weekdays" | "weekday" => Some(Self::Weekdays),
            "weekly" => Some(Self::Weekly),
            "never" | "none" => Some(Self::Never),
            _ => None,
        }
    }

    /// The rule as the api writes it; `None` for [`RepeatRule::Never`].
    pub fn name(self) -> Option<&'static str> {
        match self {
            Self::Daily => Some("daily"),
            Self::Weekdays => Some("weekdays"),
            Self::Weekly => Some("weekly"),
            Self::Never => None,
        }
    }
}

/// What `repeat ID until` sets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    /// The last day, as typed (a DATE word).
    On(String),
    /// No end: `never` or `none`.
    Never,
}

/// Where `task move` puts a todo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveTo {
    /// A part of this todo (its id, whole or its start).
    Under(String),
    /// A root.
    Top,
}

/// The fields `task edit` is asked to clear.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Clear {
    /// `--no-due`.
    pub due: bool,
    /// `--no-priority`: the todo inherits its priority again.
    pub priority: bool,
    /// `--no-estimate`.
    pub estimate: bool,
}

/// The options that apply to every command.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    /// `--data-dir`, if given.
    pub data_dir: Option<String>,
    /// `--json`.
    pub json: bool,
}

/// A parsed command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    /// The options.
    pub options: Options,
    /// The command.
    pub command: Command,
    /// A lone `-` was given after `--`: it is the word `-`, not the line on
    /// standard input.
    pub dash_is_text: bool,
}

/// Whether `--json` is among the options of `args` (before any `--`). It is
/// asked separately so that even a command line that does not parse reports
/// its error as JSON.
pub fn wants_json(args: &[String]) -> bool {
    args.iter()
        .take_while(|a| a.as_str() != "--")
        .any(|a| a == "--json")
}

fn usage(message: impl Into<String>) -> CliError {
    CliError::Usage(message.into())
}

/// Reads the command line (without the program name).
///
/// # Errors
///
/// [`CliError::Usage`] for an unknown command or option, a missing value, a
/// missing or extra word, or an option the command does not take;
/// [`CliError::MissingCommand`] if there is no command.
pub fn parse(args: &[String]) -> Result<Parsed, CliError> {
    let mut options = Options::default();
    let (mut all, mut dry_run, mut series, mut following) = (false, false, false, false);
    // The spelling of the first help or version flag, if one was given.
    let (mut help, mut version) = (None::<&str>, None::<&str>);
    let mut lines = false;
    let mut clear = Clear::default();
    let (mut under, mut top) = (None::<String>, false);
    let mut words: Vec<&str> = Vec::new();
    let mut ended = false;
    let mut dash_is_text = false;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if ended || !arg.starts_with('-') || arg == "-" {
            dash_is_text |= ended && arg == "-";
            words.push(arg);
            continue;
        }
        match arg.as_str() {
            "--" => ended = true,
            "--json" => options.json = true,
            "-h" | "--help" => help = help.or(Some(arg)),
            "-V" | "--version" => version = version.or(Some(arg)),
            "--all" => all = true,
            "--dry-run" => dry_run = true,
            "--series" => series = true,
            "--following" => following = true,
            "--lines" => lines = true,
            "--no-due" => clear.due = true,
            "--no-priority" => clear.priority = true,
            "--no-estimate" => clear.estimate = true,
            "--top" => top = true,
            "--under" => {
                let value = rest
                    .next()
                    .ok_or_else(|| usage("--under needs the id of the parent todo"))?;
                set_under(&mut under, non_empty_parent(value)?)?;
            }
            "--data-dir" => {
                let value = rest
                    .next()
                    .ok_or_else(|| usage("--data-dir needs a folder"))?;
                options.data_dir = Some(non_empty_folder(value)?);
            }
            other => {
                if let Some(value) = other.strip_prefix("--data-dir=") {
                    options.data_dir = Some(non_empty_folder(value)?);
                } else if let Some(value) = other.strip_prefix("--under=") {
                    set_under(&mut under, non_empty_parent(value)?)?;
                } else {
                    return Err(usage(format!("unknown option {other} ({DASH_HINT})")));
                }
            }
        }
    }
    if let Some(flag) = help.or(version) {
        // A write command with words of its own would drop them silently: a
        // script that adds `Fix the -h flag` would add nothing and succeed.
        if line_words(&words) > 0 {
            return Err(usage(format!(
                "{flag} is not a word of the line ({DASH_HINT})"
            )));
        }
        let command = if help.is_some() {
            Command::Help
        } else {
            Command::Version
        };
        return Ok(Parsed {
            options,
            command,
            dash_is_text,
        });
    }
    let Some((&name, args)) = words.split_first() else {
        return Err(CliError::MissingCommand);
    };
    let command = match name {
        "help" => Command::Help,
        "day" => Command::Day(date_argument("day", args)?),
        "week" => Command::Week(date_argument("week", args)?),
        "task" => {
            match args.split_first() {
                Some((&"list", [])) => Command::TaskList { all },
                Some((&"list", _)) => return Err(usage("task list takes no words")),
                Some((&"add", text)) if lines => {
                    lines_dash(text, dash_is_text)?;
                    Command::TaskAddLines(Vec::new())
                }
                Some((&"add", text)) => {
                    Command::TaskAdd(joined(text, "task add needs the text of a todo")?)
                }
                Some((&"edit", [id, text @ ..])) => Command::TaskEdit {
                    id: (*id).to_owned(),
                    text: joined(text, "task edit needs the new text of the todo")?,
                    clear,
                },
                Some((&"edit", [])) => return Err(usage("task edit needs the id of a todo")),
                Some((&"move", id)) => Command::TaskMove {
                    id: one_id(id, "task move", "a todo")?,
                    to: match (under.take(), top) {
                        (Some(_), true) => {
                            return Err(usage("--under and --top contradict each other"))
                        }
                        (Some(parent), false) => MoveTo::Under(parent),
                        (None, true) => MoveTo::Top,
                        (None, false) => return Err(usage(
                            "task move needs --under PARENT or --top to say where the todo goes",
                        )),
                    },
                },
                Some((&"link", [])) => return Err(usage("task link needs the id of a todo")),
                Some((&"link", [_])) => return Err(usage("task link needs the id of an item")),
                Some((&"link", [id, item])) => Command::TaskLink {
                    id: (*id).to_owned(),
                    item: (*item).to_owned(),
                    date: None,
                },
                Some((&"link", [id, item, date])) => Command::TaskLink {
                    id: (*id).to_owned(),
                    item: (*item).to_owned(),
                    date: Some((*date).to_owned()),
                },
                Some((&"link", _)) => {
                    return Err(usage(
                        "task link takes a todo, an item and at most one date",
                    ))
                }
                Some((&"unlink", id)) => Command::TaskUnlink(one_id(id, "task unlink", "a todo")?),
                Some((&"delete", id)) => Command::TaskDelete(one_id(id, "task delete", "a todo")?),
                Some((&"done", id)) => Command::TaskDone(one_id(id, "task done", "a todo")?),
                Some((&"reopen", id)) => Command::TaskReopen(one_id(id, "task reopen", "a todo")?),
                Some((other, _)) => {
                    let guess = nearest(other, TASK_COMMANDS)
                        .map(|near| format!("did you mean {near}? "))
                        .unwrap_or_default();
                    return Err(usage(format!(
                "unknown task command {other} ({guess}expected list, add, edit, done, reopen, move, link, unlink or delete)"
            )));
                }
                None => {
                    return Err(usage(
                        "task needs list, add, edit, done, reopen, move, link, unlink or delete",
                    ))
                }
            }
        }
        "delete" => delete_command(args, series)?,
        "edit" => edit_command(args, series, following)?,
        "type" => type_command(args, series, following)?,
        "repeat" => repeat_command(args)?,
        "search" => Command::Search(joined(args, "search needs the text to look for")?),
        "add" if lines => {
            lines_dash(args, dash_is_text)?;
            Command::AddLines {
                dry_run,
                lines: Vec::new(),
            }
        }
        "add" => Command::Add {
            dry_run,
            line: joined(args, "add needs a line, such as: add Gym tomorrow 6pm 1h")?,
        },
        "undo" => match args {
            [step] => Command::Undo(step.parse().map_err(|_| {
                usage(format!(
                    "{step} is not an undo step (a number from undo_step)"
                ))
            })?),
            _ => return Err(usage("undo needs one step number")),
        },
        "data-dir" if args.is_empty() => Command::DataDir,
        "data-dir" => return Err(usage("data-dir takes no words")),
        "backup" => match args {
            [] => Command::Backup(None),
            [""] => return Err(usage("backup needs a path, not an empty word")),
            ["-"] => return Err(usage("backup writes a file, not standard output")),
            [path] => Command::Backup(Some((*path).to_owned())),
            _ => return Err(usage("backup takes one path at most")),
        },
        other => {
            let guess = nearest(other, COMMANDS)
                .map(|near| format!("did you mean {near}? "))
                .unwrap_or_default();
            return Err(usage(format!(
                "unknown command {other} ({guess}commands: {})",
                COMMANDS.join(", ")
            )));
        }
    };
    if lines && !matches!(command, Command::AddLines { .. } | Command::TaskAddLines(_)) {
        return Err(usage("--lines only applies to add and task add"));
    }
    if all && !matches!(command, Command::TaskList { .. }) {
        return Err(usage("--all only applies to task list"));
    }
    if series
        && !matches!(
            command,
            Command::Delete { .. } | Command::Edit { .. } | Command::Type { .. }
        )
    {
        return Err(usage("--series only applies to delete, edit and type"));
    }
    if following
        && !matches!(
            command,
            Command::Type { .. } | Command::EditFollowing { .. }
        )
    {
        return Err(usage("--following only applies to type and edit"));
    }
    if clear != Clear::default() && !matches!(command, Command::TaskEdit { .. }) {
        let flag = if clear.due {
            "--no-due"
        } else if clear.priority {
            "--no-priority"
        } else {
            "--no-estimate"
        };
        return Err(usage(format!("{flag} only applies to task edit")));
    }
    if dry_run && !matches!(command, Command::Add { .. } | Command::AddLines { .. }) {
        return Err(usage("--dry-run only applies to add"));
    }
    if !matches!(command, Command::TaskMove { .. }) {
        if under.is_some() {
            return Err(usage("--under only applies to task move"));
        }
        if top {
            return Err(usage("--top only applies to task move"));
        }
    }
    Ok(Parsed {
        options,
        command,
        dash_is_text,
    })
}

/// The reminder that ends the refusal of a word that looks like an option.
const DASH_HINT: &str = "put -- before words that start with a dash";

/// The commands `diurna` has, in the order the usage lists them, for the
/// message of a mistyped one.
const COMMANDS: [&str; 13] = [
    "day", "week", "task", "delete", "edit", "type", "repeat", "add", "search", "undo", "backup",
    "data-dir", "help",
];

/// The subcommands of `task`.
const TASK_COMMANDS: [&str; 9] = [
    "list", "add", "edit", "done", "reopen", "move", "link", "unlink", "delete",
];

/// How many words of the line a write command (`add`, `task add`, `edit`,
/// `task edit`) has among `words` (the command and its arguments, options
/// taken out); 0 for any other command. `edit` and `task edit` have an id
/// before the line, which is not a word of it.
fn line_words(words: &[&str]) -> usize {
    match words {
        ["add", rest @ ..] | ["task", "add", rest @ ..] => rest.len(),
        ["edit", rest @ ..] | ["task", "edit", rest @ ..] => rest.len().saturating_sub(1),
        _ => 0,
    }
}

/// The edit distance between `a` and `b`: single-character insertions,
/// deletions and replacements.
fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (diagonal + usize::from(ca != *cb))
                .min(row[j] + 1)
                .min(above + 1);
            diagonal = above;
        }
    }
    row[b.len()]
}

/// The candidate nearest to `word` if it is within two edits of it (the
/// first of equals), else `None`.
fn nearest<'a>(word: &str, candidates: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    candidates
        .into_iter()
        .map(|candidate| (edit_distance(word, candidate), candidate))
        .filter(|(distance, _)| *distance <= 2)
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, candidate)| candidate)
}

/// `--lines` takes exactly one word, the `-` that names standard input (not
/// the text `-` after `--`).
fn lines_dash(words: &[&str], dash_is_text: bool) -> Result<(), CliError> {
    if words == ["-"] && !dash_is_text {
        Ok(())
    } else {
        Err(usage(
            "--lines reads the lines from standard input: give - (add --lines -)",
        ))
    }
}

fn non_empty_folder(value: &str) -> Result<String, CliError> {
    if value.is_empty() {
        Err(usage("--data-dir needs a folder"))
    } else {
        Ok(value.to_owned())
    }
}

/// Records the parent of `task move`; a second `--under` is a mistake, since
/// a todo has one parent.
fn set_under(under: &mut Option<String>, value: String) -> Result<(), CliError> {
    if under.is_some() {
        return Err(usage("--under was given twice; a todo has one parent"));
    }
    *under = Some(value);
    Ok(())
}

fn non_empty_parent(value: &str) -> Result<String, CliError> {
    // An id never starts with a dash: `--under --` or `--under --top` forgot it.
    if value.is_empty() || value.starts_with('-') {
        Err(usage("--under needs the id of the parent todo"))
    } else {
        Ok(value.to_owned())
    }
}

/// The words joined with single spaces; `missing` is the usage error if
/// there are none.
fn joined(words: &[&str], missing: &str) -> Result<String, CliError> {
    let text = words.join(" ");
    if text.trim().is_empty() {
        Err(usage(missing))
    } else {
        Ok(text)
    }
}

/// The one id word of `task done` and `task reopen`; `what` is what it names.
fn one_id(args: &[&str], command: &str, what: &str) -> Result<String, CliError> {
    match args {
        [id] => Ok((*id).to_owned()),
        [] => Err(usage(format!("{command} needs the id of {what}"))),
        _ => Err(usage(format!("{command} takes one id"))),
    }
}

/// `delete ID [DATE]` with `--series` if it was given.
fn delete_command(args: &[&str], series: bool) -> Result<Command, CliError> {
    let (id, date) = match args {
        [id] => ((*id).to_owned(), None),
        [id, date] => ((*id).to_owned(), Some((*date).to_owned())),
        [] => return Err(usage("delete needs the id of an item")),
        _ => return Err(usage("delete takes an id and at most one date")),
    };
    if series && date.is_some() {
        return Err(usage(
            "--series deletes every day of a series; leave out the DATE, or leave out --series to delete that day",
        ));
    }
    Ok(Command::Delete { id, date, series })
}

/// The usage mistake of `edit --following` with no DATE before the line.
const FOLLOWING_NEEDS_DATE: &str =
    "--following needs the DATE of the first day to change: edit --following ID DATE LINE";

/// `edit [--series | --following] ID [DATE] LINE...`. With `--following` the
/// DATE is not optional: it is the first day to change.
fn edit_command(args: &[&str], series: bool, following: bool) -> Result<Command, CliError> {
    let (id, words) = match args.split_first() {
        None => return Err(usage("edit needs the id of an item")),
        Some((_, [])) => {
            return Err(usage(
                "edit needs a line, such as: edit ID Gym 4pm (or a date, a length, a range)",
            ))
        }
        Some((id, words)) => (
            (*id).to_owned(),
            words.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>(),
        ),
    };
    if !following {
        return Ok(Command::Edit { id, words, series });
    }
    if series {
        return Err(usage("--series and --following contradict each other"));
    }
    // A DATE and a line: one word is the line without a DATE, or a DATE with
    // nothing to change.
    if words.len() < 2 {
        return Err(usage(FOLLOWING_NEEDS_DATE));
    }
    Ok(Command::EditFollowing { id, words })
}

/// `type [--series | --following] ID TYPE [DATE]`.
fn type_command(args: &[&str], series: bool, following: bool) -> Result<Command, CliError> {
    let (id, ty, date) = match args {
        [] => return Err(usage("type needs the id of an item")),
        [_] => return Err(usage("type needs the new type, such as: type ID block")),
        [id, ty] => ((*id).to_owned(), (*ty).to_owned(), None),
        [id, ty, date] => ((*id).to_owned(), (*ty).to_owned(), Some((*date).to_owned())),
        _ => return Err(usage("type takes an id, a type and at most one date")),
    };
    if series && following {
        return Err(usage("--series and --following contradict each other"));
    }
    if series && date.is_some() {
        return Err(usage(
            "--series changes every day; leave out the DATE, or leave out --series to change that day",
        ));
    }
    if following && date.is_none() {
        return Err(usage(
            "--following needs the DATE of the first day to change",
        ));
    }
    Ok(Command::Type {
        id,
        ty,
        date,
        series,
        following,
    })
}

/// `repeat ID RULE [DATE]`.
fn repeat_command(args: &[&str]) -> Result<Command, CliError> {
    if let [id, word, rest @ ..] = args {
        if word.eq_ignore_ascii_case("until") {
            return until_command(id, rest);
        }
    }
    let (id, word, date) = match args {
        [] => return Err(usage("repeat needs the id of an item")),
        [_] => return Err(usage(
            "repeat needs the rule, such as: repeat ID weekly (daily, weekdays, weekly or never)",
        )),
        [id, word] => ((*id).to_owned(), *word, None),
        [id, word, date] => ((*id).to_owned(), *word, Some((*date).to_owned())),
        _ => return Err(usage("repeat takes an id, a rule and at most one date")),
    };
    let rule = RepeatRule::from_word(word).ok_or_else(|| {
        usage(format!(
            "cannot read {word} as a repeat (daily, weekdays, weekly or never)"
        ))
    })?;
    if rule != RepeatRule::Never && date.is_some() {
        return Err(usage(
            "a DATE only goes with never (the day the item keeps)",
        ));
    }
    Ok(Command::Repeat { id, rule, date })
}

/// `repeat ID until DATE` and `repeat ID until never`; `rest` is what follows
/// `until`.
fn until_command(id: &str, rest: &[&str]) -> Result<Command, CliError> {
    let end = match rest {
        [] => {
            return Err(usage(
                "repeat ID until needs a DATE for the last day, or never to clear it",
            ))
        }
        [word] if ["never", "none"].contains(&word.to_lowercase().as_str()) => End::Never,
        [date] => End::On((*date).to_owned()),
        _ => return Err(usage("repeat ID until takes one DATE (or never)")),
    };
    Ok(Command::RepeatUntil {
        id: id.to_owned(),
        end,
    })
}

/// The optional date word of `day` and `week`, after an optional `show`.
fn date_argument(command: &str, args: &[&str]) -> Result<Option<String>, CliError> {
    let args = args.strip_prefix(&["show"]).unwrap_or(args);
    match args {
        [] => Ok(None),
        [date] => Ok(Some((*date).to_owned())),
        _ => Err(usage(format!("{command} takes one date"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_words(line: &str) -> Result<Parsed, CliError> {
        let args: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
        parse(&args)
    }

    fn command(line: &str) -> Command {
        parse_words(line).expect("parses").command
    }

    #[test]
    fn the_command_table() {
        assert_eq!(command("day"), Command::Day(None));
        assert_eq!(command("day show"), Command::Day(None));
        assert_eq!(command("day fri"), Command::Day(Some("fri".into())));
        assert_eq!(
            command("day show 12/10"),
            Command::Day(Some("12/10".into()))
        );
        assert_eq!(command("week"), Command::Week(None));
        assert_eq!(
            command("week show tomorrow"),
            Command::Week(Some("tomorrow".into()))
        );
        assert_eq!(command("task list"), Command::TaskList { all: false });
        assert_eq!(command("task list --all"), Command::TaskList { all: true });
        assert_eq!(
            command("task add Buy milk"),
            Command::TaskAdd("Buy milk".into())
        );
        assert_eq!(
            command("add Gym tomorrow 6pm"),
            Command::Add {
                dry_run: false,
                line: "Gym tomorrow 6pm".into()
            }
        );
        assert_eq!(
            command("add --dry-run /block 9am-12pm Deep work"),
            Command::Add {
                dry_run: true,
                line: "/block 9am-12pm Deep work".into()
            }
        );
        assert_eq!(
            command("task edit a1b2 Write the report due fri"),
            Command::TaskEdit {
                id: "a1b2".into(),
                text: "Write the report due fri".into(),
                clear: Clear::default()
            }
        );
        assert_eq!(
            command("task edit a1b2 --no-due Write --no-estimate --no-priority"),
            Command::TaskEdit {
                id: "a1b2".into(),
                text: "Write".into(),
                clear: Clear {
                    due: true,
                    priority: true,
                    estimate: true
                }
            }
        );
        assert_eq!(
            command("task delete a1b2"),
            Command::TaskDelete("a1b2".into())
        );
        assert_eq!(command("task done a1b2"), Command::TaskDone("a1b2".into()));
        assert_eq!(
            command("task reopen a1b2c3d4"),
            Command::TaskReopen("a1b2c3d4".into())
        );
        assert_eq!(
            command("delete a1b2"),
            Command::Delete {
                id: "a1b2".into(),
                date: None,
                series: false
            }
        );
        assert_eq!(
            command("delete a1b2 fri"),
            Command::Delete {
                id: "a1b2".into(),
                date: Some("fri".into()),
                series: false
            }
        );
        assert_eq!(
            command("delete --series a1b2"),
            Command::Delete {
                id: "a1b2".into(),
                date: None,
                series: true
            }
        );
        assert_eq!(
            command("edit a1b2 fri 4pm"),
            Command::Edit {
                id: "a1b2".into(),
                words: vec!["fri".into(), "4pm".into()],
                series: false
            }
        );
        assert_eq!(
            command("edit --series a1b2 Sync 10am"),
            Command::Edit {
                id: "a1b2".into(),
                words: vec!["Sync".into(), "10am".into()],
                series: true
            }
        );
        assert_eq!(command("search gym bag"), Command::Search("gym bag".into()));
        assert_eq!(
            command("task move a1b2 --under c3d4"),
            Command::TaskMove {
                id: "a1b2".into(),
                to: MoveTo::Under("c3d4".into())
            }
        );
        assert_eq!(
            command("task move a1b2 --under=c3d4"),
            Command::TaskMove {
                id: "a1b2".into(),
                to: MoveTo::Under("c3d4".into())
            }
        );
        assert_eq!(
            command("task move --top a1b2"),
            Command::TaskMove {
                id: "a1b2".into(),
                to: MoveTo::Top
            }
        );
        assert_eq!(
            command("task link a1b2 c3d4"),
            Command::TaskLink {
                id: "a1b2".into(),
                item: "c3d4".into(),
                date: None
            }
        );
        assert_eq!(
            command("task link a1b2 c3d4 fri"),
            Command::TaskLink {
                id: "a1b2".into(),
                item: "c3d4".into(),
                date: Some("fri".into())
            }
        );
        assert_eq!(
            command("task unlink a1b2"),
            Command::TaskUnlink("a1b2".into())
        );
        assert_eq!(command("undo 42"), Command::Undo(42));
        assert_eq!(command("data-dir"), Command::DataDir);
        assert_eq!(command("backup"), Command::Backup(None));
        assert_eq!(
            command("backup /tmp/x.sqlite"),
            Command::Backup(Some("/tmp/x.sqlite".into()))
        );
        assert_eq!(
            command("backup --json out"),
            Command::Backup(Some("out".into()))
        );
        assert_eq!(
            command("backup -- -odd"),
            Command::Backup(Some("-odd".into()))
        );
        for help in ["help", "-h", "--help", "day --help", "bogus --help"] {
            assert_eq!(command(help), Command::Help, "{help}");
        }
        for version in ["--version", "-V"] {
            assert_eq!(command(version), Command::Version);
        }
    }

    #[test]
    fn options_may_stand_anywhere() {
        let parsed = parse_words("--json task --data-dir /tmp/d list").expect("parses");
        assert_eq!(parsed.command, Command::TaskList { all: false });
        assert_eq!(
            parsed.options,
            Options {
                data_dir: Some("/tmp/d".into()),
                json: true
            }
        );
        let parsed = parse_words("task list --data-dir=/x --json").expect("parses");
        assert_eq!(parsed.options.data_dir.as_deref(), Some("/x"));
    }

    #[test]
    fn add_dry_run_lines_parses() {
        assert_eq!(
            command("add --lines -"),
            Command::AddLines {
                dry_run: false,
                lines: Vec::new()
            }
        );
        assert_eq!(
            command("add --dry-run --lines -"),
            Command::AddLines {
                dry_run: true,
                lines: Vec::new()
            }
        );
        assert_eq!(
            command("add - --lines"),
            Command::AddLines {
                dry_run: false,
                lines: Vec::new()
            }
        );
        assert_eq!(
            command("task add --lines -"),
            Command::TaskAddLines(Vec::new())
        );
    }

    #[test]
    fn lines_needs_a_lone_dash() {
        let text = "--lines reads the lines from standard input: give - (add --lines -)";
        for line in [
            "add --lines",
            "add --lines Gym",
            "add --lines - -",
            "add --lines Gym -",
            "add --lines -- -",
            "task add --lines",
            "task add --lines Buy milk",
            "task add --lines -- -",
        ] {
            let error = parse_words(line).expect_err(line);
            assert!(matches!(error, CliError::Usage(_)), "{line}");
            assert_eq!(error.to_string(), text, "{line}");
        }
    }

    #[test]
    fn lines_only_applies_to_add_and_task_add() {
        for line in [
            "day --lines",
            "task list --lines",
            "task done a1b2 --lines",
            "edit --lines a1b2 -",
            "task edit --lines a1b2 -",
            "search --lines x",
        ] {
            let error = parse_words(line).expect_err(line);
            assert_eq!(
                error.to_string(),
                "--lines only applies to add and task add",
                "{line}"
            );
        }
    }

    #[test]
    fn double_dash_ends_the_options() {
        assert_eq!(
            command("task add -- --json is text"),
            Command::TaskAdd("--json is text".into())
        );
        let parsed = parse_words("--json add -- --dry-run").expect("parses");
        assert_eq!(
            parsed.command,
            Command::Add {
                dry_run: false,
                line: "--dry-run".into()
            }
        );
        assert!(parsed.options.json);
    }

    #[test]
    fn a_dash_is_stdin_unless_it_follows_double_dash() {
        assert!(!parse_words("task add -").expect("parses").dash_is_text);
        assert!(parse_words("task add -- -").expect("parses").dash_is_text);
        assert!(!parse_words("task add -- x").expect("parses").dash_is_text);
        assert_eq!(command("task add -"), Command::TaskAdd("-".into()));
    }

    #[test]
    fn words_are_joined_with_single_spaces() {
        let args = ["add", "Gym", "", "6pm"].map(str::to_owned);
        let Command::Add { line, .. } = parse(&args).expect("parses").command else {
            panic!("not add");
        };
        assert_eq!(line, "Gym  6pm", "an empty argument stays an empty word");
        let args = ["task", "add", "Write  report"].map(str::to_owned);
        assert_eq!(
            parse(&args).expect("parses").command,
            Command::TaskAdd("Write  report".into())
        );
    }

    #[test]
    fn usage_errors() {
        for (line, expect) in [
            (
                "task",
                "task needs list, add, edit, done, reopen, move, link, unlink or delete",
            ),
            ("task frob", "unknown task command frob"),
            ("task edit", "task edit needs the id of a todo"),
            ("task edit a1b2", "task edit needs the new text"),
            ("task edit a1b2 --no-due", "task edit needs the new text"),
            ("task delete", "task delete needs the id of a todo"),
            ("task delete a b", "task delete takes one id"),
            ("task add x --no-due", "--no-due only applies to task edit"),
            (
                "task done a1b2 --no-estimate",
                "--no-estimate only applies to task edit",
            ),
            (
                "day --no-priority",
                "--no-priority only applies to task edit",
            ),
            ("task add", "task add needs"),
            ("search", "search needs the text"),
            ("search --json", "search needs the text"),
            ("task move", "task move needs the id of a todo"),
            ("task move a1b2", "--under PARENT or --top"),
            ("task move a1b2 --under b --top", "--under and --top"),
            ("task move a1b2 --under", "--under needs"),
            ("task move a1b2 --under=", "--under needs"),
            ("task move a b --top", "task move takes one id"),
            ("task done a1b2 --top", "--top only applies to task move"),
            ("day --under a1b2", "--under only applies to task move"),
            ("task link", "task link needs the id of a todo"),
            ("task link a1b2", "task link needs the id of an item"),
            ("task link a b c d", "at most one date"),
            ("task unlink", "task unlink needs the id of a todo"),
            ("task unlink a b", "task unlink takes one id"),
            ("task list now", "task list takes no words"),
            ("add", "add needs a line"),
            ("add --dry-run", "add needs a line"),
            ("task done", "task done needs the id of a todo"),
            ("task reopen", "task reopen needs the id of a todo"),
            ("task done a b", "task done takes one id"),
            ("delete", "delete needs the id of an item"),
            ("delete a b c", "delete takes an id and at most one date"),
            ("delete a --series fri", "--series deletes every day"),
            ("edit", "edit needs the id of an item"),
            ("edit a1b2", "edit needs a line"),
            (
                "task list --series",
                "--series only applies to delete, edit and type",
            ),
            (
                "day --series",
                "--series only applies to delete, edit and type",
            ),
            ("undo", "undo needs one step"),
            ("undo 1 2", "undo needs one step"),
            ("undo soon", "soon is not an undo step"),
            ("day a b", "day takes one date"),
            ("day --bogus", "unknown option --bogus"),
            ("--data-dir", "--data-dir needs a folder"),
            ("--data-dir= day", "--data-dir needs a folder"),
            ("day --all", "--all only applies to task list"),
            ("task list --dry-run", "--dry-run only applies to add"),
            ("data-dir x", "data-dir takes no words"),
            ("frobnicate", "unknown command frobnicate"),
        ] {
            let error = parse_words(line).expect_err(line);
            assert!(matches!(error, CliError::Usage(_)), "{line}: {error:?}");
            assert!(error.to_string().contains(expect), "{line}: {error}");
        }
        assert!(matches!(parse_words(""), Err(CliError::MissingCommand)));
        assert!(matches!(
            parse_words("--json"),
            Err(CliError::MissingCommand)
        ));
    }

    #[test]
    fn wants_json_stops_at_double_dash() {
        let args = |line: &str| -> Vec<String> { line.split(' ').map(str::to_owned).collect() };
        assert!(wants_json(&args("frob --json")));
        assert!(!wants_json(&args("task add -- --json")));
        assert!(!wants_json(&args("day")));
    }

    #[test]
    fn the_usage_names_every_command() {
        for word in [
            "day",
            "week",
            "task list",
            "task add",
            "task done",
            "task reopen",
            "task edit",
            "task delete",
            "task move",
            "--under",
            "--top",
            "task link",
            "task unlink",
            "search",
            "--no-due",
            "--no-priority",
            "--no-estimate",
            "delete",
            "edit",
            "--series",
            "add",
            "undo",
            "data-dir",
            "backup",
            "--json",
            "--data-dir",
        ] {
            assert!(USAGE.contains(word), "{word}");
        }
    }

    #[test]
    fn backup_takes_at_most_one_path_and_not_standard_output() {
        for (line, message) in [
            ("backup -", "backup writes a file, not standard output"),
            ("backup a b", "backup takes one path at most"),
            ("backup a b c", "backup takes one path at most"),
        ] {
            let error = parse_words(line).expect_err(line);
            assert!(matches!(error, CliError::Usage(_)), "{line}");
            assert!(error.to_string().contains(message), "{line}: {error}");
        }
        let empty = parse(&["backup".to_owned(), String::new()]).expect_err("an empty path");
        assert!(matches!(empty, CliError::Usage(_)));
        assert!(empty.to_string().contains("backup needs a path"), "{empty}");
    }

    #[test]
    fn type_and_repeat_in_the_command_table() {
        assert_eq!(
            command("type ab12 block"),
            Command::Type {
                id: "ab12".into(),
                ty: "block".into(),
                date: None,
                series: false,
                following: false
            }
        );
        assert_eq!(
            command("type ab12 block fri --following"),
            Command::Type {
                id: "ab12".into(),
                ty: "block".into(),
                date: Some("fri".into()),
                series: false,
                following: true
            }
        );
        assert_eq!(
            command("type --series ab12 /sleep"),
            Command::Type {
                id: "ab12".into(),
                ty: "/sleep".into(),
                date: None,
                series: true,
                following: false
            }
        );
        assert_eq!(
            command("repeat ab12 everyday"),
            Command::Repeat {
                id: "ab12".into(),
                rule: RepeatRule::Daily,
                date: None
            }
        );
        assert_eq!(
            command("repeat ab12 Weekdays"),
            Command::Repeat {
                id: "ab12".into(),
                rule: RepeatRule::Weekdays,
                date: None
            }
        );
        assert_eq!(
            command("repeat ab12 never fri"),
            Command::Repeat {
                id: "ab12".into(),
                rule: RepeatRule::Never,
                date: Some("fri".into())
            }
        );
        assert_eq!(
            command("repeat ab12 none"),
            Command::Repeat {
                id: "ab12".into(),
                rule: RepeatRule::Never,
                date: None
            }
        );
    }

    #[test]
    fn type_usage_mistakes() {
        for (line, expect) in [
            ("type", "type needs the id of an item"),
            ("type ab12", "type needs the new type, such as: type ID block"),
            ("type ab12 block fri sat", "type takes an id, a type and at most one date"),
            (
                "type --series ab12 block fri",
                "--series changes every day; leave out the DATE, or leave out --series to change that day",
            ),
            (
                "type --following ab12 block",
                "--following needs the DATE of the first day to change",
            ),
            (
                "type --series --following ab12 block",
                "--series and --following contradict each other",
            ),
        ] {
            let error = parse_words(line).expect_err(line);
            assert!(matches!(error, CliError::Usage(_)), "{line}: {error:?}");
            assert!(error.to_string().contains(expect), "{line}: {error}");
        }
    }

    #[test]
    fn repeat_usage_mistakes() {
        for (line, expect) in [
            ("repeat", "repeat needs the id of an item"),
            ("repeat ab12", "repeat needs the rule"),
            (
                "repeat ab12 weekly fri",
                "a DATE only goes with never (the day the item keeps)",
            ),
            (
                "repeat ab12 monthly",
                "cannot read monthly as a repeat (daily, weekdays, weekly or never)",
            ),
            (
                "repeat ab12 never fri sat",
                "repeat takes an id, a rule and at most one date",
            ),
        ] {
            let error = parse_words(line).expect_err(line);
            assert!(matches!(error, CliError::Usage(_)), "{line}: {error:?}");
            assert!(error.to_string().contains(expect), "{line}: {error}");
        }
    }

    #[test]
    fn following_only_applies_to_type_and_edit() {
        for line in ["day --following", "delete ab12 --following"] {
            let error = parse_words(line).expect_err(line);
            assert!(matches!(error, CliError::Usage(_)), "{line}: {error:?}");
            assert!(
                error
                    .to_string()
                    .contains("--following only applies to type and edit"),
                "{line}: {error}"
            );
        }
    }

    #[test]
    fn series_also_applies_to_type() {
        let error = parse_words("repeat ab12 never --series").expect_err("not repeat");
        assert!(
            error.to_string().contains("--series only applies to"),
            "{error}"
        );
    }

    #[test]
    fn under_twice_or_without_an_id_is_a_usage_error() {
        for (line, expect) in [
            (
                "task move a1b2 --under c3d4 --under e5f6",
                "--under was given twice",
            ),
            (
                "task move a1b2 --under c3d4 --under=e5f6",
                "--under was given twice",
            ),
            (
                "task move a1b2 --under --",
                "--under needs the id of the parent",
            ),
            (
                "task move a1b2 --under -- c3d4",
                "--under needs the id of the parent",
            ),
            (
                "task move a1b2 --under --top",
                "--under needs the id of the parent",
            ),
        ] {
            let error = parse_words(line).expect_err(line);
            assert!(matches!(error, CliError::Usage(_)), "{line}: {error:?}");
            assert!(error.to_string().contains(expect), "{line}: {error}");
        }
    }

    #[test]
    fn the_usage_names_type_and_repeat() {
        for word in ["type", "repeat", "--following"] {
            assert!(USAGE.contains(word), "{word}");
        }
    }

    #[test]
    fn until_in_the_command_table() {
        assert_eq!(
            command("repeat ab12 until fri"),
            Command::RepeatUntil {
                id: "ab12".into(),
                end: End::On("fri".into())
            }
        );
        for line in [
            "repeat ab12 until never",
            "repeat ab12 until none",
            "repeat ab12 UNTIL Never",
        ] {
            assert_eq!(
                command(line),
                Command::RepeatUntil {
                    id: "ab12".into(),
                    end: End::Never
                },
                "{line}"
            );
        }
        assert_eq!(
            command("repeat ab12 Until 2026-12-31"),
            Command::RepeatUntil {
                id: "ab12".into(),
                end: End::On("2026-12-31".into())
            }
        );
    }

    #[test]
    fn until_usage_mistakes() {
        for (line, expect) in [
            ("repeat ab12 until", "repeat ID until needs a DATE"),
            (
                "repeat ab12 until fri sat",
                "repeat ID until takes one DATE",
            ),
            ("repeat ab12 until fri --series", "--series only applies to"),
            (
                "repeat ab12 until fri --following",
                "--following only applies to type and edit",
            ),
        ] {
            let error = parse_words(line).expect_err(line);
            assert!(matches!(error, CliError::Usage(_)), "{line}: {error:?}");
            assert!(error.to_string().contains(expect), "{line}: {error}");
        }
    }

    #[test]
    fn edit_following_in_the_command_table() {
        assert_eq!(
            command("edit --following ab12 fri 10am"),
            Command::EditFollowing {
                id: "ab12".into(),
                words: vec!["fri".into(), "10am".into()]
            }
        );
        assert_eq!(
            command("edit ab12 --following fri Sync 10am"),
            Command::EditFollowing {
                id: "ab12".into(),
                words: vec!["fri".into(), "Sync".into(), "10am".into()]
            }
        );
    }

    #[test]
    fn edit_following_usage_mistakes() {
        for (line, expect) in [
            (
                "edit --following ab12 10am",
                "--following needs the DATE of the first day to change",
            ),
            (
                "edit ab12 x --following",
                "--following needs the DATE of the first day to change",
            ),
            (
                "edit --following ab12 10am",
                "edit --following ID DATE LINE",
            ),
            (
                "edit --series --following ab12 fri 10am",
                "--series and --following contradict each other",
            ),
            ("edit --following ab12", "edit needs a line"),
            ("edit --following", "edit needs the id of an item"),
        ] {
            let error = parse_words(line).expect_err(line);
            assert!(matches!(error, CliError::Usage(_)), "{line}: {error:?}");
            assert!(error.to_string().contains(expect), "{line}: {error}");
        }
        // The wording is the usage and nothing else: no parenthetical about
        // where the flag applies (D112, D113).
        let error = parse_words("edit --following ab12 10am").expect_err("no date");
        assert_eq!(
            error.to_string(),
            "--following needs the DATE of the first day to change: edit --following ID DATE LINE"
        );
    }

    #[test]
    fn following_applies_to_type_and_edit_only() {
        for line in ["day --following", "delete ab12 --following"] {
            let error = parse_words(line).expect_err(line);
            assert!(
                error
                    .to_string()
                    .contains("--following only applies to type and edit"),
                "{line}: {error}"
            );
        }
    }

    #[test]
    fn the_usage_names_until_and_edit_following() {
        for word in ["repeat ID until", "edit --following ID DATE LINE", "never"] {
            assert!(USAGE.contains(word), "{word}");
        }
    }

    #[test]
    fn a_mistyped_command_gets_the_nearest_match_and_the_list() {
        for (line, near) in [
            ("tsk list", "task"),
            ("taks list", "task"),
            ("serach x", "search"),
            ("wek", "week"),
            ("dya", "day"),
            ("backpu", "backup"),
        ] {
            let error = parse_words(line).expect_err(line);
            let text = error.to_string();
            assert!(matches!(error, CliError::Usage(_)), "{line}");
            assert!(text.contains("unknown command"), "{line}: {text}");
            assert!(
                text.contains(&format!("did you mean {near}?")),
                "{line}: {text}"
            );
            assert!(text.contains("day, week, task"), "{line}: {text}");
        }
    }

    #[test]
    fn a_command_that_is_far_from_all_gets_the_list_and_no_guess() {
        let text = parse_words("frobnicate").expect_err("unknown").to_string();
        assert!(text.contains("unknown command frobnicate"), "{text}");
        assert!(!text.contains("did you mean"), "{text}");
        assert!(text.contains("day, week, task"), "{text}");
    }

    #[test]
    fn a_mistyped_task_command_gets_the_nearest_match() {
        for (line, near) in [
            ("task lsit", "list"),
            ("task ad x", "add"),
            ("task dne x", "done"),
        ] {
            let text = parse_words(line).expect_err(line).to_string();
            assert!(text.contains("unknown task command"), "{line}: {text}");
            assert!(
                text.contains(&format!("did you mean {near}?")),
                "{line}: {text}"
            );
            assert!(text.contains("expected list, add"), "{line}: {text}");
        }
        let text = parse_words("task frobnicate")
            .expect_err("unknown")
            .to_string();
        assert!(!text.contains("did you mean"), "{text}");
    }

    #[test]
    fn the_nearest_match_is_within_two_edits() {
        assert_eq!(nearest("tsk", ["task", "day"]), Some("task"));
        assert_eq!(nearest("tsak", ["task", "day"]), Some("task"));
        assert_eq!(nearest("txxx", ["task", "day"]), None);
        assert_eq!(nearest("task", ["task"]), Some("task"));
        assert_eq!(nearest("", ["day"]), None);
    }

    #[test]
    fn an_unknown_option_says_how_to_write_a_word_with_a_dash() {
        for line in ["task add Buy milk -urgent", "add Fix -x", "day --bogus"] {
            let text = parse_words(line).expect_err(line).to_string();
            assert!(
                text.contains("(put -- before words that start with a dash)"),
                "{line}: {text}"
            );
            assert!(text.starts_with("unknown option -"), "{line}: {text}");
        }
    }

    #[test]
    fn a_help_flag_among_the_words_of_a_write_command_is_a_usage_error() {
        for line in [
            "add Fix the -h flag",
            "add Fix the --help flag",
            "add --dry-run Fix -h",
            "task add Fix -h",
            "task add -h Fix",
            "edit a1b2 Fix -h",
            "edit --series a1b2 Fix --help",
            "task edit a1b2 Fix -h",
            "edit --following a1b2 fri Fix -h",
        ] {
            let error = parse_words(line).expect_err(line);
            assert!(matches!(error, CliError::Usage(_)), "{line}: {error:?}");
            assert!(
                error
                    .to_string()
                    .contains("put -- before words that start with a dash"),
                "{line}: {error}"
            );
        }
    }

    #[test]
    fn a_help_flag_alone_or_after_a_dash_dash_stays_what_it_was() {
        for line in [
            "add --help",
            "add -h",
            "task add --help",
            "edit --help",
            "edit a1b2 --help",
            "task edit -h",
            "task edit a1b2 -h",
            "day --help",
            "search foo --help",
            "bogus --help",
        ] {
            assert_eq!(command(line), Command::Help, "{line}");
        }
        assert_eq!(
            command("add Fix the -- -h flag"),
            Command::Add {
                dry_run: false,
                line: "Fix the -h flag".into()
            }
        );
    }

    #[test]
    fn the_usage_names_the_version_the_short_dates_and_the_equals_forms() {
        for word in [
            "tmr",
            "tmrw",
            "--under=PARENT",
            "--data-dir=DIR",
            "--version",
            "-V",
        ] {
            assert!(USAGE.contains(word), "{word}");
        }
        for line in ["task move a1b2 --under=c3d4", "day --data-dir=/x"] {
            parse_words(line).expect(line);
        }
        assert_eq!(command("day tmr"), Command::Day(Some("tmr".into())));
        assert_eq!(command("week tmrw"), Command::Week(Some("tmrw".into())));
    }
}
