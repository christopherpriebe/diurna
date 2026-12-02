//! The slash commands of the quick-add line (D65): the table of names and the
//! pure resolver.
//!
//! A line whose first token starts with `/` is a command line: `/sleep 11pm
//! 7am`, `/block essay 9-11am`, `/todo report due fri`. The command is that
//! token only (see [`split`]); the rest of the line is its argument. A `/name`
//! later in the line is a title word. Plain text, with no leading `/`, never
//! runs a command.
//!
//! The module is pure. [`table`] builds the [`Table`] from the item types and
//! parse keywords the caller found in the plugin manifests, so a CLI can use
//! it as well as the app, and [`resolve`] reads a line against it.
//!
//! # Names
//!
//! - **Built-ins.** `event` ([`EVENT_TYPE_ID`]),
//!   `block` with the alias `task` ([`BLOCK_TYPE_ID`])
//!   and `todo` (a task line, [`Target::Todo`]). Other types in the input that
//!   carry those two ids are the same built-ins and are skipped.
//! - **Reserved for later:** `go`, `log`, `note` and `help`
//!   ([`RESERVED_LATER`]). No plugin gets them, and until they exist they are
//!   unknown commands.
//! - **Item types.** Every other type is one entry. Its primary name is the
//!   first of these candidates that is free:
//!   1. the first word of the label, as lower-case ASCII letters and digits;
//!   2. the local type id (the part after the plugin id);
//!   3. the whole label with its words joined by `-`;
//!   4. the full type id.
//!
//!   A candidate is free when it is not empty, has no whitespace, is not
//!   reserved, is not a name another type was already given, and is not the
//!   candidate of another type at the same step. When two types want the same
//!   word, neither gets it, so a built-in never loses a name to a plugin
//!   installed later.
//! - **Aliases** are the local id and the full id. An alias shared by two
//!   entries is dropped for both; one that is reserved, or another entry's
//!   primary name, is dropped; one equal to the entry's own name is left out.
//! - **Parse keywords** of a plugin that has `parse` are further names of that
//!   plugin's first entry ([`Entry::keywords`]). A keyword that is reserved,
//!   that two plugins both list, or that is another entry's name or alias is
//!   dropped and reported in [`Table::dropped_keywords`], and so is every
//!   keyword of a plugin that has no item type with a command.
//!
//! # Resolving
//!
//! [`resolve`] matches the command against the names, aliases and keywords
//! exactly: there is no prefix matching (autocomplete only helps typing the
//! full name). An unknown name gives a warning ("No command /slep; added as an
//! event") and the caller reads the whole line as plain text, so nothing typed
//! is lost. A lone `/`, or `/` followed by a space, is plain text without a
//! warning: the user is about to pick a command.
//!
//! `/event` is the escape for a title that starts with a command name, so
//! [`Table::command_names_after`] gives no names to warn about after it.
//!
//! # Example
//!
//! ```
//! use diurna_core::slash::{resolve, table, PluginKeywords, Resolved, TypeInfo};
//!
//! let types = [TypeInfo {
//!     id: "core-sleep/night",
//!     label: "Sleep",
//!     plugin: "core-sleep",
//! }];
//! let keywords: [PluginKeywords<'_>; 0] = [];
//! let table = table(&types, &keywords);
//!
//! match resolve(&table, "/Sleep, 11pm 7am") {
//!     Resolved::Command { entry, rest } => {
//!         assert_eq!(entry.name, "sleep");
//!         assert_eq!(rest, "11pm 7am");
//!     }
//!     other => panic!("not a command: {other:?}"),
//! }
//! match resolve(&table, "/slep 11pm") {
//!     Resolved::Unknown { warning, .. } => {
//!         assert_eq!(warning, "No command /slep; added as an event");
//!     }
//!     other => panic!("not unknown: {other:?}"),
//! }
//! ```

use std::collections::{HashMap, HashSet};

use crate::builtin::{BLOCK_TYPE_ID, CORE_PLUGIN_ID, EVENT_TYPE_ID};

#[cfg(test)]
mod tests;

/// Names kept for commands that do not exist yet. No plugin gets them.
pub const RESERVED_LATER: [&str; 4] = ["go", "log", "note", "help"];

/// The names of the built-in commands, `event`, `block`, `task` and `todo`,
/// which no plugin may take either.
const BUILTIN_NAMES: [&str; 4] = ["event", "block", "task", "todo"];

/// One item type, as found in a plugin manifest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypeInfo<'a> {
    /// The full type id, such as `core-sleep/night`.
    pub id: &'a str,
    /// The label, such as `Sleep`.
    pub label: &'a str,
    /// The id of the plugin that provides the type.
    pub plugin: &'a str,
}

/// The parser side of one plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PluginKeywords<'a> {
    /// The plugin id.
    pub plugin: &'a str,
    /// Its parse keywords (lower case words).
    pub keywords: &'a [&'a str],
    /// Whether it provides the `parse` hook. Keywords of a plugin without it
    /// are not names.
    pub parse: bool,
}

/// What a command makes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// An item of this type.
    Type {
        /// The full type id.
        type_id: String,
        /// The id of the plugin that provides the type, [`CORE_PLUGIN_ID`] for
        /// `event` and `block`.
        plugin: String,
    },
    /// A todo in the inbox, through the task-line parser (`/todo`).
    Todo,
}

/// One command of the [`Table`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The primary name, lower case, without the slash.
    pub name: String,
    /// Other names: `task` for `block`, the local and full ids of a type.
    pub aliases: Vec<String>,
    /// Parse keywords of the entry's plugin that are names of this entry,
    /// apart from the ones already in `name` or `aliases`.
    pub keywords: Vec<String>,
    /// What the command makes.
    pub target: Target,
    /// The label of the type; "Todo" for `/todo`.
    pub label: String,
    /// Whether the entry's plugin provides `parse`, so that the plugin is
    /// asked when any of this entry's names is used. Always false for the
    /// built-ins.
    pub parse: bool,
}

impl Entry {
    /// Every name of the entry: the primary name, the aliases and the parse
    /// keywords.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.name.as_str())
            .chain(self.aliases.iter().map(String::as_str))
            .chain(self.keywords.iter().map(String::as_str))
    }
}

/// Why a parse keyword is not a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropReason {
    /// The word is a built-in or reserved name.
    Reserved,
    /// The word is also another entry's name or alias, or another plugin's
    /// parse keyword.
    Contested,
    /// The plugin has no item type with a command, so there is no entry to
    /// attach the keyword to.
    NoType,
}

/// A parse keyword that did not become a name, for the plugin's log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DroppedKeyword {
    /// The plugin that listed the keyword.
    pub plugin: String,
    /// The keyword, lower case.
    pub word: String,
    /// Why it was dropped.
    pub reason: DropReason,
}

impl DroppedKeyword {
    /// A line for the plugin's log.
    pub fn message(&self) -> String {
        match self.reason {
            DropReason::Reserved => format!(
                "parse keyword \"{}\" is a reserved command name and was not used",
                self.word
            ),
            DropReason::NoType => format!(
                "parse keyword \"{}\" was not used: the plugin has no item type command",
                self.word
            ),
            DropReason::Contested => format!(
                "parse keyword \"{}\" is claimed by another plugin or command and was not used",
                self.word
            ),
        }
    }
}

/// The slash commands: built-ins first, then plugin types in the order given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    /// The commands.
    pub entries: Vec<Entry>,
    /// The parse keywords that were not made names.
    pub dropped_keywords: Vec<DroppedKeyword>,
}

impl Table {
    /// The entry that has `name` (lower case, no slash) as its name, an alias
    /// or a keyword.
    pub fn find(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.names().any(|n| n == name))
    }

    /// Every command name, for
    /// [`QuickContext::commands`](crate::quick::QuickContext::commands).
    pub fn command_names(&self) -> Vec<&str> {
        self.entries.iter().flat_map(Entry::names).collect()
    }

    /// The command names that warn "Put /name first to use it" when they
    /// appear later in the argument of `entry`'s command: all of them, except
    /// after `/event`, which is the escape for a title that starts with a
    /// command name (none then).
    pub fn command_names_after(&self, entry: &Entry) -> Vec<&str> {
        let is_event =
            matches!(&entry.target, Target::Type { type_id, .. } if type_id == EVENT_TYPE_ID);
        if is_event {
            Vec::new()
        } else {
            self.command_names()
        }
    }
}

/// The result of reading a line against a [`Table`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolved<'a> {
    /// The line does not start with `/`, or its first token is only `/`:
    /// plain text, an event.
    Plain,
    /// The first token names `entry`; `rest` is the line after it.
    Command {
        /// The command.
        entry: &'a Entry,
        /// The argument: the line after the command token, without leading
        /// whitespace.
        rest: &'a str,
    },
    /// The first token starts with `/` but names no command. The caller reads
    /// the whole line as plain text and shows `warning`.
    Unknown {
        /// The name that was typed, lower case, without the slash.
        name: String,
        /// "No command /name; added as an event".
        warning: String,
    },
}

/// The first token of a command line, see [`split`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Split<'a> {
    /// The command name: the first token lower-cased, with one trailing comma
    /// and the slash removed. Empty for a lone `/`.
    pub name: String,
    /// The line after the first token, without leading whitespace.
    pub rest: &'a str,
}

/// Splits a line whose first token starts with `/` into the command name and
/// the rest. `None` for any other line (including a blank one).
///
/// Only the first token counts. The name is lower-cased and loses one
/// trailing comma, like every token of the quick-add parser.
pub fn split(line: &str) -> Option<Split<'_>> {
    let trimmed = line.trim_start();
    let end = trimmed.find(char::is_whitespace).unwrap_or(trimmed.len());
    let (token, rest) = trimmed.split_at(end);
    let token = token.strip_prefix('/')?;
    let lower = token.to_lowercase();
    let name = lower.strip_suffix(',').unwrap_or(&lower).to_owned();
    Some(Split {
        name,
        rest: rest.trim_start(),
    })
}

/// Reads `line` against `table`: plain text, a command, or an unknown name.
/// Names match exactly (case-insensitively); there is no prefix matching.
///
/// A lone `/`, or a `/` followed by a space, is plain text with no warning:
/// the user is about to pick a command.
pub fn resolve<'a>(table: &'a Table, line: &'a str) -> Resolved<'a> {
    let Some(Split { name, rest }) = split(line).filter(|s| !s.name.is_empty()) else {
        return Resolved::Plain;
    };
    match table.find(&name) {
        Some(entry) => Resolved::Command { entry, rest },
        None => {
            let warning = format!("No command /{name}; added as an event");
            Resolved::Unknown { name, warning }
        }
    }
}

/// The warning for a `/name` that names a command but is not the first token
/// of the line: it is a word of the title (or of the todo), and the command
/// has to come first to run. Shared by the quick-add parser and the app's
/// `/todo` reading so the wording stays in one place.
///
/// ```
/// assert_eq!(
///     diurna_core::slash::misplaced_command_warning("sleep"),
///     "Put /sleep first to use it"
/// );
/// ```
pub fn misplaced_command_warning(name: &str) -> String {
    format!("Put /{name} first to use it")
}

/// Whether `name` is a built-in or reserved word that no plugin may take.
fn is_reserved(name: &str) -> bool {
    BUILTIN_NAMES.contains(&name) || RESERVED_LATER.contains(&name)
}

/// Whether `name` can be typed as the first token after a slash.
fn is_usable(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('/') && !name.contains(char::is_whitespace)
}

/// The label's ASCII letters and digits, lower-cased, of one word.
fn ascii_word(word: &str) -> String {
    word.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// The part of a type id after the plugin id (or after the first `/`).
fn local_id<'a>(id: &'a str, plugin: &str) -> &'a str {
    id.strip_prefix(plugin)
        .and_then(|rest| rest.strip_prefix('/'))
        .or_else(|| id.split_once('/').map(|(_, local)| local))
        .unwrap_or(id)
}

/// How many primary-name candidates a type has, see [`candidates`].
const CANDIDATE_COUNT: usize = 4;

/// The primary-name candidates of a type, in order of preference.
fn candidates(ty: &TypeInfo<'_>) -> [String; CANDIDATE_COUNT] {
    let first = ty.label.split_whitespace().next().unwrap_or("");
    let hyphenated = ty
        .label
        .split_whitespace()
        .map(ascii_word)
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    [
        ascii_word(first),
        local_id(ty.id, ty.plugin).to_lowercase(),
        hyphenated,
        ty.id.to_lowercase(),
    ]
}

/// Builds the table of slash commands. See the [module docs](self) for the
/// rules.
///
/// `types` lists the item types in registration order (the built-in
/// `core/event` and `core/block` may be among them; they are skipped, the
/// built-in entries stand in for them). A type id listed twice counts once:
/// the first occurrence is kept and later ones are ignored. `keywords` lists
/// the plugins' parse keywords.
pub fn table(types: &[TypeInfo<'_>], keywords: &[PluginKeywords<'_>]) -> Table {
    let mut ids = HashSet::new();
    let plugin_types: Vec<&TypeInfo<'_>> = types
        .iter()
        .filter(|t| t.id != EVENT_TYPE_ID && t.id != BLOCK_TYPE_ID && ids.insert(t.id))
        .collect();
    let primaries = primary_names(&plugin_types);

    // Types that found no free name get no entry. The plugin entries follow
    // the built-ins and keep the order of `named`, so `named[i]` is
    // `entries[first_plugin_entry + i]`.
    let (named, names): (Vec<&TypeInfo<'_>>, Vec<String>) = plugin_types
        .into_iter()
        .zip(primaries)
        .filter_map(|(ty, name)| Some((ty, name?)))
        .unzip();
    let mut entries = builtin_entries();
    let first_plugin_entry = entries.len();
    entries.extend(
        named
            .iter()
            .zip(names)
            .map(|(ty, name)| plugin_entry(ty, name, keywords)),
    );

    assign_aliases(&mut entries, first_plugin_entry, &named);
    let dropped_keywords = assign_keywords(&mut entries, first_plugin_entry, &named, keywords);
    Table {
        entries,
        dropped_keywords,
    }
}

/// The entry of a plugin type under its primary `name`, before aliases and
/// keywords.
fn plugin_entry(ty: &TypeInfo<'_>, name: String, keywords: &[PluginKeywords<'_>]) -> Entry {
    Entry {
        name,
        aliases: Vec::new(),
        keywords: Vec::new(),
        target: Target::Type {
            type_id: ty.id.to_owned(),
            plugin: ty.plugin.to_owned(),
        },
        label: ty.label.to_owned(),
        parse: keywords.iter().any(|k| k.plugin == ty.plugin && k.parse),
    }
}

/// `event`, `block` (alias `task`) and `todo`.
fn builtin_entries() -> Vec<Entry> {
    let ty = |name: &str, aliases: &[&str], type_id: &str, label: &str| Entry {
        name: name.to_owned(),
        aliases: aliases.iter().map(|a| (*a).to_owned()).collect(),
        keywords: Vec::new(),
        target: Target::Type {
            type_id: type_id.to_owned(),
            plugin: CORE_PLUGIN_ID.to_owned(),
        },
        label: label.to_owned(),
        parse: false,
    };
    vec![
        ty("event", &[], EVENT_TYPE_ID, "Event"),
        ty("block", &["task"], BLOCK_TYPE_ID, "Task block"),
        Entry {
            name: "todo".to_owned(),
            aliases: Vec::new(),
            keywords: Vec::new(),
            target: Target::Todo,
            label: "Todo".to_owned(),
            parse: false,
        },
    ]
}

/// The primary name of each type (or `None` if no candidate was free), in the
/// order of `types`. Decided in rounds, one per candidate: a candidate is
/// given out when it is usable, not reserved, not yet taken, and wanted by one
/// type only in that round. So the result does not depend on the order.
fn primary_names(types: &[&TypeInfo<'_>]) -> Vec<Option<String>> {
    let all: Vec<[String; CANDIDATE_COUNT]> = types.iter().map(|t| candidates(t)).collect();
    let mut names: Vec<Option<String>> = vec![None; types.len()];
    let mut taken: HashSet<String> = HashSet::new();
    for step in 0..CANDIDATE_COUNT {
        let mut wanted: HashMap<&str, usize> = HashMap::new();
        for (c, _) in all.iter().zip(&names).filter(|(_, n)| n.is_none()) {
            *wanted.entry(c[step].as_str()).or_default() += 1;
        }
        // Collect first: names given in this round must not block each other.
        let given: Vec<(usize, String)> = all
            .iter()
            .enumerate()
            .filter(|(i, c)| {
                let word = c[step].as_str();
                names[*i].is_none()
                    && is_usable(word)
                    && !is_reserved(word)
                    && !taken.contains(word)
                    && wanted.get(word) == Some(&1)
            })
            .map(|(i, c)| (i, c[step].clone()))
            .collect();
        for (i, word) in given {
            taken.insert(word.clone());
            names[i] = Some(word);
        }
    }
    names
}

/// Gives each plugin entry its aliases: the local and full type ids, minus
/// the ones that are reserved, equal to a primary name, or shared by two
/// entries.
///
/// `types[i]` is the type of `entries[first_plugin_entry + i]`.
fn assign_aliases(entries: &mut [Entry], first_plugin_entry: usize, types: &[&TypeInfo<'_>]) {
    let primaries: HashSet<String> = entries.iter().map(|e| e.name.clone()).collect();
    let wanted: Vec<Vec<String>> = types
        .iter()
        .map(|ty| {
            let mut aliases = vec![
                local_id(ty.id, ty.plugin).to_lowercase(),
                ty.id.to_lowercase(),
            ];
            aliases.dedup();
            aliases
        })
        .collect();
    let mut count: HashMap<&str, usize> = HashMap::new();
    for alias in wanted.iter().flatten() {
        *count.entry(alias.as_str()).or_default() += 1;
    }
    for (entry, aliases) in entries[first_plugin_entry..].iter_mut().zip(&wanted) {
        entry.aliases = aliases
            .iter()
            .filter(|a| {
                is_usable(a)
                    && !is_reserved(a)
                    && **a != entry.name
                    && !primaries.contains(*a)
                    && count.get(a.as_str()) == Some(&1)
            })
            .cloned()
            .collect();
    }
}

/// Adds the parse keywords of each plugin with `parse` to its first entry and
/// returns the ones dropped.
///
/// `types[i]` is the type of `entries[first_plugin_entry + i]`.
fn assign_keywords(
    entries: &mut [Entry],
    first_plugin_entry: usize,
    types: &[&TypeInfo<'_>],
    keywords: &[PluginKeywords<'_>],
) -> Vec<DroppedKeyword> {
    let listed = plugins_listing_each_word(types, keywords);
    let mut dropped = Vec::new();
    let mut seen: HashSet<(&str, String)> = HashSet::new();
    for k in keywords.iter().filter(|k| k.parse) {
        let owner = types
            .iter()
            .position(|t| t.plugin == k.plugin)
            .map(|first| first_plugin_entry + first);
        for word in k.keywords {
            let word = word.to_lowercase();
            if !is_usable(&word) || !seen.insert((k.plugin, word.clone())) {
                continue;
            }
            let Some(owner) = owner else {
                dropped.push(DroppedKeyword {
                    plugin: k.plugin.to_owned(),
                    word,
                    reason: DropReason::NoType,
                });
                continue;
            };
            match keyword_drop_reason(entries, owner, &word, &listed) {
                Some(reason) => dropped.push(DroppedKeyword {
                    plugin: k.plugin.to_owned(),
                    word,
                    reason,
                }),
                None => {
                    let entry = &mut entries[owner];
                    if !entry.names().any(|n| n == word) {
                        entry.keywords.push(word);
                    }
                }
            }
        }
    }
    dropped
}

/// For each lower-cased keyword, the plugins (that have an entry and `parse`)
/// that list it.
fn plugins_listing_each_word<'a>(
    types: &[&TypeInfo<'_>],
    keywords: &[PluginKeywords<'a>],
) -> HashMap<String, HashSet<&'a str>> {
    let has_entry = |plugin: &str| types.iter().any(|t| t.plugin == plugin);
    let mut listed: HashMap<String, HashSet<&str>> = HashMap::new();
    for k in keywords.iter().filter(|k| k.parse && has_entry(k.plugin)) {
        for word in k.keywords {
            listed
                .entry(word.to_lowercase())
                .or_default()
                .insert(k.plugin);
        }
    }
    listed
}

/// Why `word`, a keyword of the plugin that owns `entries[owner]`, cannot be a
/// name; `None` if it can.
fn keyword_drop_reason(
    entries: &[Entry],
    owner: usize,
    word: &str,
    listed: &HashMap<String, HashSet<&str>>,
) -> Option<DropReason> {
    if is_reserved(word) {
        return Some(DropReason::Reserved);
    }
    let listed_by_two_plugins = listed.get(word).is_some_and(|plugins| plugins.len() > 1);
    let names_another_entry = entries
        .iter()
        .enumerate()
        .any(|(i, e)| i != owner && e.names().any(|n| n == word));
    (listed_by_two_plugins || names_another_entry).then_some(DropReason::Contested)
}
