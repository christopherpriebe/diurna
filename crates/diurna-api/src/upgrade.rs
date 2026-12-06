//! Migrations at registration (D47, D56): converting what a plugin stored in
//! an older form into the form its manifest declares today.
//!
//! When a plugin is registered (at start, on install, on replace) the app
//! runs, in this order:
//!
//! 1. **The `upgrade` command**, if the plugin declares one
//!    ([`UPGRADE_COMMAND`], target none): its migration step, for changes a
//!    value-by-value conversion cannot make (D56). Each round builds the
//!    plugin's context, with the history of its own item types reaching back
//!    to the earliest stored one
//!    ([`ContextBuilder::migration_context`]), calls `prepare`, checks the
//!    edits exactly as `run_command` does (`validate::prepared` in the
//!    runtime, then [`plan_edits`]), makes the backup before the first write,
//!    applies them in one transaction with no undo step
//!    ([`Store::apply_edits_unlogged`]), announces what they touched and
//!    repeats. A refusal from `prepare` or an empty edit list ends the loop:
//!    the plugin has nothing left to do. The loop also stops, with a note in
//!    the plugin's log and the version not recorded, after [`MAX_ROUNDS`]
//!    rounds, or when a round proposes the very edits of the round before (it
//!    changed nothing); the next registration continues. A failure (the
//!    plugin fails, an edit is refused) is logged and records nothing; what
//!    earlier rounds wrote stays.
//! 2. **The `upgrade` hook**, if declared, for the stored values whose kind no
//!    longer matches the declaration (`FieldKind::holds`): below.
//!
//! The version is recorded (below) only when both finished.
//!
//! Both steps are migration calls: they run under the migration budget (ten
//! times an ordinary call's fuel and deadline, D38) because their context or
//! their values may reach the plugin's whole history, and their failures are
//! logged but never count towards pausing the plugin (D56). The whole upgrade
//! is also bounded by [`MIGRATION_WALL_CAP`] of wall-clock time, checked
//! before each round of the command and each chunk of values after the
//! first: when it is over, the upgrade stops with a note in the plugin's log
//! and the version not recorded, and continues at the next registration. The
//! store is held for the whole upgrade, so this bounds how long the app
//! waits (worst cases in D38).
//!
//! The value step looks for the plugin's stored values (item fields and
//! settings) whose kind no longer matches the declaration, asks the hook for
//! their new form in chunks of [`CHUNK`] and writes the answers back. Around
//! both steps:
//!
//! - **Backup first.** If anything is going to change, a `VACUUM INTO` copy of
//!   the database is made as
//!   `backups/diurna-pre-upgrade-<plugin>-<version>.sqlite` in the app data
//!   directory right before the first write: after the plugin answered and
//!   its edits passed the checks, and only if at least one edit or answer
//!   changes something. (An upgrade that is skipped, fails, declines or keeps
//!   every value makes none. A host without a data directory, an in-memory
//!   database in tests, makes none either.) A backup that already exists from
//!   an earlier attempt is kept: it is the older state. The command and the
//!   value step share it.
//! - **A chunk at a time.** The answers of a chunk are written in one
//!   transaction ([`Store::replace_values`]): a failure leaves that chunk
//!   unwritten and the version unrecorded, while the chunks before it stay
//!   written (their values are of the new kind, so the next attempt finds only
//!   the rest).
//! - **Once per version.** `app_settings` key `upgraded:<plugin>` holds the
//!   version that ran; the same version does not run again. An upgrade that
//!   fails or is skipped (the plugin is off or paused) leaves it unset, so the
//!   next registration tries again.
//! - **Resume cursor.** A value step that stops (the time limit, a failing
//!   chunk) keeps the position of the last value it handled in the app
//!   setting `upgrading:<plugin>` with the plugin's version; the next start
//!   skips the values up to it. Values the hook keeps stay stale, so without
//!   it a large migration could stop on the same ones at every start. The
//!   cursor is emptied just before the version is recorded (so a crash
//!   between the two runs the upgrade again from the start) and is ignored
//!   under another version.
//! - **Not an edit, and an undo barrier.** The writes open no undo step.
//!   Writing values with [`Store::replace_values`], and applying a command's
//!   edits with [`Store::apply_edits_unlogged`], each drop the undo history
//!   recorded so far (D67), so undo cannot bring an old value back; steps
//!   recorded afterwards undo as usual.
//! - **`None` keeps the value.** A value the plugin does not convert stays as
//!   it was, and the plugin keeps reading the legacy form.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use diurna_host::{
    check_refs, find_field, Change, ContextBuilder, Level, LogSink, RefScope, Reply,
};
use diurna_sdk::{
    Edit, FieldValue, Hook, Info, Invocation, Owner, Phase, Prepared, Stored, UPGRADE_COMMAND,
};
use diurna_store::{Store, StoredValue, ValuePlace};
use serde::{Deserialize, Serialize};

use super::clock::Clock;
use super::edit_plan::{apply_edits_unlogged, plan_edits, Planned};
use super::error::ApiError;
use crate::plugin_host::{moment, now_ms, PluginHost};

/// How many values are sent to `upgrade` in one call.
pub const CHUNK: usize = 100;

/// The most rounds the `upgrade` command runs in one registration; with
/// 200 edits a round (`MAX_EDITS`) that is 10 000 edits, and the next
/// registration continues.
pub const MAX_ROUNDS: usize = 50;

/// How long one upgrade may run, from its first round or chunk: no further
/// round of the `upgrade` command and no further chunk of values is started
/// once it is over (the one in flight finishes, within the migration budget).
pub const MIGRATION_WALL_CAP: Duration = Duration::from_secs(3);

/// The `app_settings` key that records the version of `plugin` that upgraded
/// its stored values.
pub fn upgraded_key(plugin: &str) -> String {
    format!("upgraded:{plugin}")
}

/// What an upgrade did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Upgraded {
    /// How many stored values were rewritten.
    pub rewritten: usize,
    /// How many stored values had the old form (rewritten or kept).
    pub found: usize,
    /// The backup made before writing, if one was.
    pub backup: Option<PathBuf>,
    /// False if nothing ran: the version already did, or the plugin has no
    /// `upgrade` hook or command, or it was not asked (off or paused).
    pub ran: bool,
    /// How many rounds of the `upgrade` command applied edits.
    pub command_rounds: usize,
    /// How many edits the `upgrade` command applied in all.
    pub command_edits: usize,
    /// Whether the version was recorded: every step finished. False when the
    /// command loop stopped at its limits, or nothing ran.
    pub complete: bool,
}

/// Where the value step visits a stored value in [`stale_values`]'s order,
/// which is the order of [`Store::plugin_values`]: item fields by item id, day
/// (none first), phase and key, then settings by key. Comparing positions
/// compares that order (both sort text bytewise).
type Position = (u8, String, String, String, String);

/// The [`Position`] of `value`.
fn position(value: &StoredValue) -> Position {
    match &value.place {
        ValuePlace::Field {
            item_id,
            date,
            phase,
        } => (
            0,
            item_id.clone(),
            date.map(|d| d.to_string()).unwrap_or_default(),
            match phase {
                Phase::Plan => "plan",
                Phase::Actual => "actual",
                // Never stored (a slot is in one phase); sorted somewhere.
                Phase::Both => "both",
            }
            .to_owned(),
            value.key.clone(),
        ),
        ValuePlace::Setting => (
            1,
            String::new(),
            String::new(),
            String::new(),
            value.key.clone(),
        ),
    }
}

/// How far the value step of a stopped upgrade got, kept in the app setting
/// [`Cursor::key`] so the next start goes on after it: values the hook keeps
/// stay stale, and without it they would use up the time limit at every start
/// and the values after them would never be reached. It belongs to one
/// version of the plugin and is dropped when the version is recorded; a
/// cursor of another version is ignored (and overwritten by the next save).
///
/// The `upgrade` command needs no cursor: each round commits its edits, and
/// the plugin finds what is left from the data.
#[derive(Serialize, Deserialize)]
struct Cursor {
    /// The plugin version the position was reached under.
    version: String,
    /// The position of the last value handled.
    after: Position,
}

impl Cursor {
    /// The app setting that holds the cursor of `plugin`.
    fn key(plugin: &str) -> String {
        format!("upgrading:{plugin}")
    }

    /// The position to go on after under `info`'s version, if one was kept.
    fn load(store: &Store, info: &Info) -> Result<Option<Position>, ApiError> {
        let Some(text) = store.app_setting(&Self::key(&info.id))? else {
            return Ok(None);
        };
        Ok(serde_json::from_str::<Cursor>(&text)
            .ok()
            .filter(|c| c.version == info.version)
            .map(|c| c.after))
    }

    /// Keeps `after` as the position reached under `info`'s version.
    fn save(store: &mut Store, info: &Info, after: &Position) -> Result<(), ApiError> {
        let cursor = Cursor {
            version: info.version.clone(),
            after: after.clone(),
        };
        let json = serde_json::to_string(&cursor)
            .map_err(|e| ApiError::internal(format!("cannot save the upgrade position: {e}")))?;
        Ok(store.set_app_setting(&Self::key(&info.id), &json)?)
    }

    /// Forgets the cursor of `plugin` (the setting is emptied; there is no
    /// way to delete one, and an empty one reads as none).
    fn clear(store: &mut Store, plugin: &str) -> Result<(), ApiError> {
        let key = Self::key(plugin);
        if store.app_setting(&key)?.is_some_and(|c| !c.is_empty()) {
            store.set_app_setting(&key, "")?;
        }
        Ok(())
    }
}

/// A stored value of the old form with the declaration it should match.
struct Stale {
    value: StoredValue,
    owner: Owner,
}

/// The values of `plugin` stored in a form its manifest no longer declares.
fn stale_values(store: &Store, info: &Info) -> Result<Vec<Stale>, ApiError> {
    let mut stale = Vec::new();
    for value in store.plugin_values(&info.id)? {
        let Some((def, owner)) = find_field(info, value.item_type.as_deref(), &value.key) else {
            continue;
        };
        if !def.kind.holds(&value.value) {
            stale.push(Stale { value, owner });
        }
    }
    Ok(stale)
}

/// Makes the pre-upgrade backup; `None` where there is nowhere to put it.
fn backup(store: &Store, host: &PluginHost, info: &Info) -> Result<Option<PathBuf>, ApiError> {
    let Some(data_dir) = host.data_dir() else {
        return Ok(None);
    };
    let dir = data_dir.join("backups");
    std::fs::create_dir_all(&dir)
        .map_err(|e| ApiError::internal(format!("cannot create {}: {e}", dir.display())))?;
    let path = dir.join(format!(
        "diurna-pre-upgrade-{}-{}.sqlite",
        info.id, info.version
    ));
    if path.symlink_metadata().is_err() {
        store.backup_to(&path)?;
    }
    Ok(Some(path))
}

/// Upgrades the registered plugin `plugin`: its `upgrade` command, then the
/// stored values of the old form; see the module docs.
///
/// # Errors
///
/// `not_found` for an unknown plugin; `internal` if the backup cannot be made,
/// the plugin's `upgrade` fails (nothing after the failing round or chunk is
/// written, the version is not recorded), the command's edits are refused or
/// the database fails.
pub fn upgrade_plugin(
    store: &mut Store,
    host: &PluginHost,
    clock: &dyn Clock,
    plugin: &str,
) -> Result<Upgraded, ApiError> {
    upgrade_plugin_capped(store, host, clock, plugin, host.migration_wall_cap())
}

/// [`upgrade_plugin`] with the wall-clock cap of `cap` instead of
/// [`MIGRATION_WALL_CAP`] (for tests).
///
/// # Errors
///
/// As [`upgrade_plugin`].
pub fn upgrade_plugin_capped(
    store: &mut Store,
    host: &PluginHost,
    clock: &dyn Clock,
    plugin: &str,
    cap: Duration,
) -> Result<Upgraded, ApiError> {
    let wall = WallCap::start(cap);
    let info = host.registry().info(plugin)?;
    let has_command = info.commands.iter().any(|c| c.id == UPGRADE_COMMAND);
    let has_values = info.provides(Hook::Upgrade);
    if !(has_command || has_values)
        || store.app_setting(&upgraded_key(plugin))?.as_deref() == Some(info.version.as_str())
    {
        return Ok(Upgraded::default());
    }
    let mut done = Upgraded {
        ran: true,
        ..Upgraded::default()
    };
    if has_command {
        match command_step(store, host, clock, &info, &mut done, &wall)? {
            CommandEnd::Declined => {}
            CommandEnd::Skipped => {
                done.ran = false;
                return Ok(done);
            }
            CommandEnd::Stopped => return Ok(done),
        }
    }
    let at_ms = now_ms(clock);
    let mut touched = Touched::default();
    if has_values && !values_step(store, host, &info, at_ms, &mut done, &mut touched, &wall)? {
        // Stopped at the time limit: what was written is announced, the
        // version is not recorded.
        touched.announce(host, plugin, at_ms);
        return Ok(done);
    }
    if done.ran {
        record_version(store, &info)?;
        done.complete = true;
    }
    touched.announce(host, plugin, at_ms);
    Ok(done)
}

/// Records that `info`'s version finished its upgrade: the resume cursor is
/// emptied first, then the marker set. A crash between the two writes leaves
/// the version unrecorded, so the upgrade just runs again from the start;
/// the other order would leave a cursor that a later start never uses.
fn record_version(store: &mut Store, info: &Info) -> Result<(), ApiError> {
    Cursor::clear(store, &info.id)?;
    store.set_app_setting(&upgraded_key(&info.id), &info.version)?;
    Ok(())
}

/// The wall-clock cap of one upgrade ([`MIGRATION_WALL_CAP`] in the app).
struct WallCap {
    started: Instant,
    cap: Duration,
}

impl WallCap {
    /// A cap of `cap`, counted from now.
    fn start(cap: Duration) -> Self {
        Self {
            started: Instant::now(),
            cap,
        }
    }

    /// Whether the time is used up: no further round or chunk is started.
    fn is_over(&self) -> bool {
        self.started.elapsed() >= self.cap
    }
}

/// What the plugin's log says when an upgrade stops at [`MIGRATION_WALL_CAP`].
const TIME_LIMIT_NOTE: &str =
    "the upgrade reached its time limit and was stopped; it continues at the next start";

/// How the `upgrade` command loop ended.
enum CommandEnd {
    /// The plugin has nothing left to do (it declined or proposed no edits).
    Declined,
    /// The plugin was not asked: it is off or paused.
    Skipped,
    /// The loop hit [`MAX_ROUNDS`], the wall-clock cap or a round that changed
    /// nothing; the version is not recorded.
    Stopped,
}

/// What the plugin answered to one round of the `upgrade` command.
enum Proposal {
    /// Edits to apply.
    Edits(Prepared),
    /// It has nothing left to do: it refused, or proposed no edits.
    Declined,
    /// It was not asked: it is off or paused.
    Skipped,
}

/// Runs the plugin's `upgrade` command in rounds; see the module docs. The
/// wall-clock cap is not asked before the first round.
fn command_step(
    store: &mut Store,
    host: &PluginHost,
    clock: &dyn Clock,
    info: &Info,
    done: &mut Upgraded,
    wall: &WallCap,
) -> Result<CommandEnd, ApiError> {
    let plugin = info.id.as_str();
    // No cursor here: each round commits its edits, and the plugin finds what
    // is left from the data, so a stopped loop continues by itself.
    let mut previous: Option<Vec<Edit>> = None;
    for round in 0..MAX_ROUNDS {
        if round > 0 && wall.is_over() {
            host.logs().log(plugin, Level::Warn, TIME_LIMIT_NOTE);
            return Ok(CommandEnd::Stopped);
        }
        let at = moment(clock)?;
        let inv = Invocation {
            command: UPGRADE_COMMAND.to_owned(),
            item: None,
            day: None,
            ctx: ContextBuilder::new(host.registry(), &*store)
                .migration_context(at, &host.offered(), plugin)
                .map_err(|e| ApiError::internal(e.to_string()))?,
        };
        let prepared = match propose(host, info, at.now_ms, &inv)? {
            Proposal::Edits(prepared) => prepared,
            Proposal::Declined => return Ok(CommandEnd::Declined),
            Proposal::Skipped => return Ok(CommandEnd::Skipped),
        };
        if previous.as_ref() == Some(&prepared.edits) {
            host.logs().log(
                plugin,
                Level::Warn,
                "the upgrade command proposed the same edits twice: the first round changed nothing, so it was stopped; it runs again at the next start",
            );
            return Ok(CommandEnd::Stopped);
        }
        let planned = apply_round(store, host, clock, info, &inv, &prepared, done)?;
        done.command_rounds += 1;
        done.command_edits += planned.edits.len();
        planned.report(store, host, plugin, at.now_ms);
        host.logs().log(
            plugin,
            Level::Info,
            &format!(
                "upgrade: {} (round {}, {} edits)",
                prepared.summary,
                done.command_rounds,
                prepared.edits.len()
            ),
        );
        previous = Some(prepared.edits);
    }
    host.logs().log(
        plugin,
        Level::Warn,
        &format!(
            "the upgrade command was stopped after {MAX_ROUNDS} rounds; it continues at the next start"
        ),
    );
    Ok(CommandEnd::Stopped)
}

/// Asks the plugin to prepare its `upgrade` command for `inv`, under the
/// migration budget (D38).
///
/// # Errors
///
/// `internal` if the call fails, worded as `run_command` words it.
fn propose(
    host: &PluginHost,
    info: &Info,
    now_ms: u64,
    inv: &Invocation,
) -> Result<Proposal, ApiError> {
    let plugin = info.id.as_str();
    match host.registry().prepare_migration(plugin, now_ms, inv)? {
        Reply::Done(Ok(prepared)) if prepared.edits.is_empty() => Ok(Proposal::Declined),
        Reply::Done(Ok(prepared)) => Ok(Proposal::Edits(prepared)),
        Reply::Done(Err(_)) => Ok(Proposal::Declined),
        Reply::Skipped => Ok(Proposal::Skipped),
        Reply::Failed(error) => {
            let label = info
                .commands
                .iter()
                .find(|c| c.id == UPGRADE_COMMAND)
                .map_or(UPGRADE_COMMAND, |c| c.label.as_str());
            Err(ApiError::internal(format!(
                "plugin `{plugin}` could not run `{label}`: {error}"
            )))
        }
    }
}

/// Checks the edits of one round exactly as `run_command` does, makes the
/// backup if this is the first write and applies them as one transaction
/// without an undo step. Returns what was applied, to report.
fn apply_round(
    store: &mut Store,
    host: &PluginHost,
    clock: &dyn Clock,
    info: &Info,
    inv: &Invocation,
    prepared: &Prepared,
    done: &mut Upgraded,
) -> Result<Planned, ApiError> {
    let planned = plan_edits(store, host, clock, &info.id, inv, prepared, true)?;
    if done.backup.is_none() {
        done.backup = backup(store, host, info)?;
    }
    apply_edits_unlogged(store, host, &planned)?;
    Ok(planned)
}

/// Upgrades the stored values of `info`'s plugin whose kind no longer matches
/// the declaration through its `upgrade` hook. Clears `done.ran` if the plugin
/// was not asked. Returns `false` if the wall-clock cap (not asked before the
/// first chunk) stopped it before the last chunk.
fn values_step(
    store: &mut Store,
    host: &PluginHost,
    info: &Info,
    now_ms: u64,
    done: &mut Upgraded,
    touched: &mut Touched,
    wall: &WallCap,
) -> Result<bool, ApiError> {
    let plugin = info.id.as_str();
    let mut stale = stale_values(store, info)?;
    done.found = stale.len();
    // Values the hook keeps stay stale and would come first at every start:
    // go on after the last one an earlier, stopped upgrade of this version
    // got to.
    if let Some(after) = Cursor::load(store, info)? {
        stale.retain(|s| position(&s.value) > after);
    }
    for (n, chunk) in stale.chunks(CHUNK).enumerate() {
        if n > 0 && wall.is_over() {
            host.logs().log(plugin, Level::Warn, TIME_LIMIT_NOTE);
            return Ok(false);
        }
        let Some(answers) = ask_chunk(host, plugin, now_ms, chunk)? else {
            done.ran = false;
            break;
        };
        write_answers(store, host, info, chunk, &answers, done, touched)?;
        if let Some(last) = chunk.last() {
            Cursor::save(store, info, &position(&last.value))?;
        }
    }
    Ok(true)
}

/// Writes the answers to `chunk` in one transaction: those that are not
/// `None` and whose refs hold ([`refs_hold`]). The backup is made before the
/// first write.
fn write_answers(
    store: &mut Store,
    host: &PluginHost,
    info: &Info,
    chunk: &[Stale],
    answers: &[Option<FieldValue>],
    done: &mut Upgraded,
    touched: &mut Touched,
) -> Result<(), ApiError> {
    let replacements: Vec<(&StoredValue, &FieldValue)> = chunk
        .iter()
        .zip(answers)
        .filter_map(|(stale, answer)| Some((&stale.value, answer.as_ref()?)))
        .filter(|(at, answer)| refs_hold(store, host, info, at, answer))
        .collect();
    if replacements.is_empty() {
        return Ok(());
    }
    if done.backup.is_none() {
        done.backup = backup(store, host, info)?;
    }
    store.replace_values(&info.id, &replacements)?;
    for (at, _) in &replacements {
        done.rewritten += 1;
        touched.note(at);
    }
    Ok(())
}

/// Whether the answer `new` for the stored value `at` may be written: a `ref`
/// in it must name an entry of one of the plugin's own collections that
/// exists (refs into other plugins' collections are not for the plugin's
/// upgrade to vouch for). When one is missing the old value is kept and the
/// plugin's log says so.
fn refs_hold(
    store: &Store,
    host: &PluginHost,
    info: &Info,
    at: &StoredValue,
    new: &FieldValue,
) -> bool {
    let Some((def, _)) = find_field(info, at.item_type.as_deref(), &at.key) else {
        return true;
    };
    match check_refs(&def.kind, new, None, RefScope::Own(info), store) {
        Ok(()) => true,
        Err(error) => {
            host.logs().log(
                &info.id,
                Level::Warn,
                &format!(
                    "upgrade of `{}` was not applied: {error}; the old value is kept",
                    at.key
                ),
            );
            false
        }
    }
}

/// What the writes of an upgrade changed, to tell the scheduler afterwards.
#[derive(Default)]
struct Touched {
    /// Item types with a rewritten field.
    types: BTreeSet<String>,
    /// Whether a setting was rewritten.
    settings: bool,
}

impl Touched {
    /// Notes that the value at `at` was rewritten.
    fn note(&mut self, at: &StoredValue) {
        match &at.place {
            ValuePlace::Setting => self.settings = true,
            ValuePlace::Field { .. } => self.types.extend(at.item_type.clone()),
        }
    }

    /// Reports the changes to the host, which recomputes.
    fn announce(self, host: &PluginHost, plugin: &str, now_ms: u64) {
        if !self.types.is_empty() {
            host.on_change(&Change::item(self.types), now_ms);
        }
        if self.settings {
            host.on_change(&Change::settings(plugin), now_ms);
        }
    }
}

/// Asks `plugin` to upgrade the values of `chunk`. `None` if it was not asked
/// (it is off or paused).
fn ask_chunk(
    host: &PluginHost,
    plugin: &str,
    now_ms: u64,
    chunk: &[Stale],
) -> Result<Option<Vec<Option<FieldValue>>>, ApiError> {
    let asked: Vec<Stored> = chunk
        .iter()
        .map(|s| Stored {
            owner: s.owner.clone(),
            key: s.value.key.clone(),
            value: s.value.value.clone(),
        })
        .collect();
    match host.registry().upgrade(plugin, now_ms, &asked)? {
        Reply::Done(answers) => Ok(Some(answers)),
        Reply::Skipped => Ok(None),
        Reply::Failed(error) => Err(ApiError::internal(format!(
            "upgrading the stored values of `{plugin}` failed: {error}"
        ))),
    }
}

/// [`upgrade_plugin`] for callers that cannot act on a failure (a plugin
/// being installed or switched on): the error goes to the plugin's log.
pub(super) fn upgrade_or_log(
    store: &mut Store,
    host: &PluginHost,
    clock: &dyn Clock,
    plugin: &str,
) {
    if let Err(error) = upgrade_plugin(store, host, clock, plugin) {
        host.logs().log(plugin, Level::Error, &error.message);
    }
}

/// Upgrades every registered plugin (at start, the built-in ones). A plugin
/// whose upgrade fails is reported in its log and the others still run.
pub fn upgrade_registered(store: &mut Store, host: &PluginHost, clock: &dyn Clock) {
    for status in host.registry().list() {
        upgrade_or_log(store, host, clock, &status.id);
    }
}

/// The built-in plugins whose stored values the database records as upgraded
/// in a way this build's plugins would not (D127): the check a second process
/// makes before it writes while the app, which does the upgrading, runs.
///
/// It shares [`upgrade_plugin_capped`]'s condition for "this version has
/// nothing left to do", for every registered plugin that is on: if the plugin
/// declares an upgrade (the `upgrade` command or hook), `upgraded:<id>` must be
/// recorded as the plugin's version; if it declares none, it must be absent or
/// that version (a marker of another version means another build upgraded it).
/// Plugins that are off are not asked, as in the upgrade itself. Nothing is
/// written.
///
/// An empty list means the app that has the database open runs the same
/// built-in plugins as `host`, **as far as the markers show**. The ids come in
/// registration order.
///
/// # Limits
///
/// The check reads `upgraded:<id>` markers, which only a plugin that declares
/// an upgrade ever writes, and none of today's built-ins does. So:
///
/// - A running app whose built-ins are another version, but declare no
///   upgrade, left no marker and goes undetected.
/// - A built-in that once had an upgrade and dropped it leaves its old marker,
///   which differs from the version for good: the check would refuse forever.
/// - An upgrade that stopped at the wall-clock cap, or was skipped, leaves no
///   marker, so it is not seen either.
///
/// # Errors
///
/// [`ApiError`] if an app setting cannot be read.
pub fn built_in_upgrades_differ(store: &Store, host: &PluginHost) -> Result<Vec<String>, ApiError> {
    let mut differing = Vec::new();
    for status in host.registry().list() {
        if !status.enabled {
            continue;
        }
        let info = host.registry().info(&status.id)?;
        let declares =
            info.commands.iter().any(|c| c.id == UPGRADE_COMMAND) || info.provides(Hook::Upgrade);
        let recorded = store.app_setting(&upgraded_key(&status.id))?;
        let same = match recorded.as_deref() {
            Some(version) => version == info.version,
            None => !declares,
        };
        if !same {
            differing.push(status.id);
        }
    }
    Ok(differing)
}

/// Upgrades the plugins in `ids` (the ones the plugins folder added after
/// start, D97), as [`upgrade_registered`] does for all of them.
pub fn upgrade_plugins(store: &mut Store, host: &PluginHost, clock: &dyn Clock, ids: &[String]) {
    for id in ids {
        upgrade_or_log(store, host, clock, id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use diurna_store::NewItem;

    /// The cursor compares positions in the order the value step visits
    /// values, which is the store's order.
    #[test]
    fn positions_ascend_in_the_order_of_the_stores_values() {
        let mut store = Store::open_in_memory().unwrap();
        let day = |s: &str| diurna_core::Date::parse(s).unwrap();
        let text = FieldValue::Text("x".into());
        for n in 0..4 {
            let id = store
                .create_item(&NewItem::one_off("p/t", "T", day("2026-10-12"), 600, 30))
                .unwrap();
            for (date, phase, key) in [
                (None, Phase::Plan, "b"),
                (None, Phase::Plan, "a"),
                (None, Phase::Actual, "a"),
                (Some(day("2026-10-12")), Phase::Plan, "a"),
                (Some(day("2026-10-12")), Phase::Actual, "A"),
            ] {
                store.set_field(&id, date, "p", key, phase, &text).unwrap();
            }
            store.set_setting("p", &format!("s{n}"), &text).unwrap();
        }
        let values = store.plugin_values("p").unwrap();
        assert!(values.len() >= 4 * 4 + 4, "{values:#?}");
        let positions: Vec<Position> = values.iter().map(position).collect();
        assert!(
            positions.windows(2).all(|w| w[0] < w[1]),
            "not strictly ascending: {positions:?}"
        );
    }
}
