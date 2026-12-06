//! The application's own preferences and data: the theme, where the database
//! is, and backups (the one the user asks for and the daily one, D85, and how
//! many daily ones are kept, D116, and whether it is made at all, D119).
//!
//! These are not calendar data. The theme is kept in the store's app
//! settings (so it travels with a backup) and is read once at start-up to
//! seed the window ([`crate::window`]); it is not part of the undo history.

use std::fs;
use std::path::{Path, PathBuf};

use diurna_core::builtin::CORE_PLUGIN_ID;
use diurna_core::Date;
use diurna_host::{Level, LogSink};
use diurna_store::Store;

use super::clock::Clock;
use super::dto::DataInfoDto;
use super::error::ApiError;
use crate::app_log::AppLog;
use crate::plugin_host::PluginHost;

/// The app setting that holds the theme mode.
const THEME_KEY: &str = "theme";

/// The theme modes the UI knows (the values `get_theme` and `set_theme` accept).
pub const THEMES: [&str; 3] = ["light", "dark", "system"];

/// The theme used until one is chosen, and for a stored value that is not one
/// of [`THEMES`].
pub const DEFAULT_THEME: &str = "system";

/// The chosen theme: `"light"`, `"dark"` or `"system"` (the default, also
/// what an unreadable stored value counts as).
///
/// # Errors
///
/// `internal` on a database failure.
pub fn get_theme(store: &Store) -> Result<String, ApiError> {
    let stored = store.app_setting(THEME_KEY)?;
    Ok(stored
        .filter(|mode| THEMES.contains(&mode.as_str()))
        .unwrap_or_else(|| DEFAULT_THEME.to_owned()))
}

/// Saves the theme mode. Not an undo step.
///
/// # Errors
///
/// `invalid` unless `mode` is `"light"`, `"dark"` or `"system"`; `internal`
/// on a database failure.
pub fn set_theme(store: &mut Store, mode: &str) -> Result<(), ApiError> {
    if !THEMES.contains(&mode) {
        return Err(ApiError::invalid(format!(
            "unknown theme {mode:?}, expected light, dark or system"
        )));
    }
    Ok(store.set_app_setting(THEME_KEY, mode)?)
}

/// Where the database is and where a backup made now would go by default:
/// `backups/diurna-YYYY-MM-DD-HHMM.sqlite` next to the database file, named
/// by the clock's local time. A name that is already taken (a second backup
/// in the same minute) gets `-2`, `-3`, ... so the path offered is always free.
///
/// # Errors
///
/// `internal` if the clock's time is out of range or the path is not valid
/// UTF-8.
pub fn data_info(db_path: &Path, clock: &dyn Clock) -> Result<DataInfoDto, ApiError> {
    let dir = db_path.parent().unwrap_or(Path::new("")).join("backups");
    Ok(DataInfoDto {
        db_path: utf8(db_path)?,
        default_backup_path: free_backup_path(&dir, clock)?,
    })
}

/// The path of a backup made now in `dir`, which need not exist:
/// `diurna-YYYY-MM-DD-HHMM.sqlite` by the clock's local time, with `-2`,
/// `-3`, ... added until the name is free (nothing, not even a dangling
/// symlink, is there). It is the name [`data_info`] offers in `backups/`, and
/// the one `diurna backup DIR` writes in a folder of the user's choice (D122).
///
/// # Errors
///
/// `internal` if the clock's time is out of range or the path is not valid
/// UTF-8.
pub fn free_backup_path(dir: &Path, clock: &dyn Clock) -> Result<String, ApiError> {
    let now = clock.local_time(clock.now_ms())?;
    let minute = now.second_of_day / 60;
    let stem = format!("diurna-{}-{:02}{:02}", now.date, minute / 60, minute % 60);
    let free = std::iter::once(format!("{stem}.sqlite"))
        .chain((2..).map(|n| format!("{stem}-{n}.sqlite")))
        .map(|name| dir.join(name))
        .find(|path| path.symlink_metadata().is_err())
        .ok_or_else(|| ApiError::internal("no free backup name"))?;
    utf8(&free)
}

/// `path` as UTF-8 text, or `internal` if it is not (the UI works in strings).
fn utf8(path: &Path) -> Result<String, ApiError> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| ApiError::internal(format!("{} is not valid UTF-8", path.display())))
}

/// Writes a consistent copy of the database to the new file `path` and
/// returns the path written. Missing parent directories are created.
///
/// # Errors
///
/// `invalid` if `path` is not absolute or the file already exists (nothing is
/// overwritten); `internal` if the directory or file cannot be written.
pub fn backup_db(store: &Store, path: &str) -> Result<String, ApiError> {
    let target = Path::new(path);
    if !target.is_absolute() {
        return Err(ApiError::invalid(format!(
            "{path:?} is not an absolute path"
        )));
    }
    if let Some(dir) = target.parent() {
        fs::create_dir_all(dir)
            .map_err(|e| ApiError::internal(format!("cannot create {}: {e}", dir.display())))?;
    }
    store.backup_to(target)?;
    Ok(path.to_owned())
}

/// How many daily backups ([`daily_backup`]) are kept until the user chooses
/// another number ([`set_backups_kept`]); older ones are deleted when a new
/// one is made.
pub const DAILY_BACKUPS_KEPT: usize = 7;

/// The app setting that holds how many daily backups are kept (D116).
const BACKUPS_KEPT_KEY: &str = "daily_backups_kept";

/// The smallest and largest number of daily backups the setting accepts.
pub const BACKUPS_KEPT_RANGE: std::ops::RangeInclusive<usize> = 1..=60;

/// How many daily backups are kept: the saved number, or
/// [`DAILY_BACKUPS_KEPT`] (7) if none was saved or the stored value is not a
/// whole number within [`BACKUPS_KEPT_RANGE`].
///
/// # Errors
///
/// `internal` on a database failure.
pub fn get_backups_kept(store: &Store) -> Result<usize, ApiError> {
    Ok(store
        .app_setting(BACKUPS_KEPT_KEY)?
        .and_then(|text| text.parse::<usize>().ok())
        .filter(|count| BACKUPS_KEPT_RANGE.contains(count))
        .unwrap_or(DAILY_BACKUPS_KEPT))
}

/// Saves how many daily backups are kept. The next daily backup applies it;
/// nothing is deleted now. Not an undo step.
///
/// # Errors
///
/// `invalid` unless `count` is within [`BACKUPS_KEPT_RANGE`] (1 to 60);
/// `internal` on a database failure.
pub fn set_backups_kept(store: &mut Store, count: usize) -> Result<(), ApiError> {
    if !BACKUPS_KEPT_RANGE.contains(&count) {
        return Err(ApiError::invalid(format!(
            "keep between {} and {} daily backups, not {count}",
            BACKUPS_KEPT_RANGE.start(),
            BACKUPS_KEPT_RANGE.end()
        )));
    }
    Ok(store.set_app_setting(BACKUPS_KEPT_KEY, &count.to_string())?)
}

/// The app setting that switches the daily backup off (D119): `"1"` when it
/// is off. Any other value, or none, leaves it on, so a damaged value never
/// stops the backups.
const DAILY_BACKUP_OFF_KEY: &str = "daily_backup_off";

/// Whether the daily backup ([`daily_backup`]) is made: `true` until
/// [`set_daily_backup_on`] switches it off.
///
/// # Errors
///
/// `internal` on a database failure.
pub fn get_daily_backup_on(store: &Store) -> Result<bool, ApiError> {
    Ok(store.app_setting(DAILY_BACKUP_OFF_KEY)?.as_deref() != Some("1"))
}

/// Switches the daily backup on or off. Off, [`daily_backup`] writes nothing
/// and deletes nothing; the backups already there stay. Not an undo step.
///
/// # Errors
///
/// `internal` on a database failure.
pub fn set_daily_backup_on(store: &mut Store, on: bool) -> Result<(), ApiError> {
    Ok(store.set_app_setting(DAILY_BACKUP_OFF_KEY, if on { "0" } else { "1" })?)
}

/// File name prefix and suffix of a daily backup: `daily-YYYY-MM-DD.sqlite`.
const DAILY_PREFIX: &str = "daily-";
const DAILY_SUFFIX: &str = ".sqlite";

/// The file name of the daily backup for `date`.
fn daily_name(date: Date) -> String {
    format!("{DAILY_PREFIX}{date}{DAILY_SUFFIX}")
}

/// Whether `name` is exactly `daily-YYYY-MM-DD.sqlite` with a real date (the
/// only names [`daily_backup`] ever deletes).
fn is_daily_name(name: &str) -> bool {
    name.strip_prefix(DAILY_PREFIX)
        .and_then(|rest| rest.strip_suffix(DAILY_SUFFIX))
        .is_some_and(|date| date.len() == 10 && Date::parse(date).is_ok())
}

/// The date in a daily backup's name, if `name` is one.
fn daily_date(name: &str) -> Option<Date> {
    is_daily_name(name)
        .then(|| name.strip_prefix(DAILY_PREFIX)?.get(..10))
        .flatten()
        .and_then(|text| Date::parse(text).ok())
}

/// Deletes all but the newest `keep` files in `dir` whose
/// names are daily backups dated `today` or earlier, newest by date in the
/// name. A backup dated after `today` (the clock was set back, or a file was
/// put there) is left alone and does not count: it would otherwise take the
/// place of a real recent backup, which would be deleted instead. Other files
/// are left alone. Every deletion is tried; the first failure is returned.
fn prune_daily(dir: &Path, today: Date, keep: usize) -> std::io::Result<()> {
    let mut names: Vec<(Date, String)> = fs::read_dir(dir)?
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter_map(|name| Some((daily_date(&name)?, name)))
        .filter(|(date, _)| *date <= today)
        .collect();
    names.sort_unstable();
    let excess = names.len().saturating_sub(keep);
    let mut first_failure = None;
    for (_, name) in &names[..excess] {
        if let Err(e) = fs::remove_file(dir.join(name)) {
            first_failure.get_or_insert(e);
        }
    }
    first_failure.map_or(Ok(()), Err)
}

/// Makes today's backup, `backups/daily-YYYY-MM-DD.sqlite` in the data
/// folder, unless the file exists already, and then deletes the daily backups
/// beyond the newest [`get_backups_kept`] (7 unless the user chose another
/// number; D85, D116; ones dated in the future are not counted and not
/// deleted). Today is the clock's local
/// date. Returns the file written, or `None` when there was nothing to do: the
/// host has no data folder (as in most tests), the user switched the daily
/// backup off ([`set_daily_backup_on`]; then nothing is pruned either), or
/// today's backup is there.
///
/// The copy is a `VACUUM INTO` (see [`Store::backup_to`]) and runs under
/// whatever lock the caller holds on the store. A failure to delete old
/// backups does not fail the backup that was made: it goes to the `core`
/// plugin's log as a warning.
///
/// # Errors
///
/// `internal` if the clock is out of range, the folder cannot be created or
/// the copy cannot be written (a partial file is removed).
pub fn daily_backup(
    store: &Store,
    host: &PluginHost,
    clock: &dyn Clock,
) -> Result<Option<PathBuf>, ApiError> {
    let Some(data_dir) = host.data_dir() else {
        return Ok(None);
    };
    // Off (D119): no copy and no pruning. A failed read counts as on.
    if !get_daily_backup_on(store).unwrap_or(true) {
        return Ok(None);
    }
    let dir = data_dir.join("backups");
    let today = clock.today()?;
    let path = dir.join(daily_name(today));
    if path.symlink_metadata().is_ok() {
        return Ok(None);
    }
    fs::create_dir_all(&dir)
        .map_err(|e| ApiError::internal(format!("cannot create {}: {e}", dir.display())))?;
    store.backup_to(&path)?;
    let keep = get_backups_kept(store).unwrap_or(DAILY_BACKUPS_KEPT);
    if let Err(e) = prune_daily(&dir, today, keep) {
        host.logs().log(
            CORE_PLUGIN_ID,
            Level::Warn,
            &format!(
                "made the daily backup {}, but could not delete an old one: {e}",
                path.display()
            ),
        );
    }
    Ok(Some(path))
}

/// [`daily_backup`] for callers that cannot act on a failure (start-up, the
/// recompute at a day change): the error goes to the `core` plugin's log and
/// to the app log file (D86).
pub fn daily_backup_or_log(store: &Store, host: &PluginHost, clock: &dyn Clock) {
    if let Err(e) = daily_backup(store, host, clock) {
        let message = format!("daily backup failed: {}", e.message);
        host.logs().log(CORE_PLUGIN_ID, Level::Error, &message);
        // A failure means the host has a data folder; see `daily_backup`.
        if let Some(dir) = host.data_dir() {
            AppLog::new(dir).error(&message);
        }
    }
}

/// The most lines [`read_log_tail`] returns, whatever is asked for (D120).
pub const LOG_TAIL_MAX: usize = 500;

/// The last `max_lines` lines of the app log (`logs/diurna.log`, D86), oldest
/// first, for Settings. `max_lines` is capped at [`LOG_TAIL_MAX`]. If the
/// current file has fewer lines, the rest come from the end of the rotated
/// `diurna.log.1`, so a rotation does not empty the view. Blank lines are
/// skipped and bytes that are not UTF-8 are replaced. No file, or a host with
/// no data folder, gives no lines.
///
/// # Errors
///
/// `internal` if a log file exists but cannot be read.
pub fn read_log_tail(host: &PluginHost, max_lines: usize) -> Result<Vec<String>, ApiError> {
    let max = max_lines.min(LOG_TAIL_MAX);
    let Some(data_dir) = host.data_dir() else {
        return Ok(Vec::new());
    };
    let current = AppLog::new(data_dir).path().to_path_buf();
    let mut rotated = current.clone().into_os_string();
    rotated.push(".1");
    let mut lines = read_log_lines(&current)?;
    if lines.len() < max {
        let mut older = read_log_lines(Path::new(&rotated))?;
        older.append(&mut lines);
        lines = older;
    }
    let skip = lines.len().saturating_sub(max);
    Ok(lines.split_off(skip))
}

/// The non-blank lines of the log file `path`; none if it does not exist.
fn read_log_lines(path: &Path) -> Result<Vec<String>, ApiError> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(ApiError::internal(format!(
                "cannot read {}: {e}",
                path.display()
            )))
        }
    };
    Ok(String::from_utf8_lossy(&bytes)
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(str::to_owned)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(dir: &Path, name: &str) {
        fs::write(dir.join(name), b"").unwrap();
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn prune_ignores_backups_dated_after_today_when_choosing_what_to_keep() {
        let dir = tempfile::tempdir().unwrap();
        // Seven real days up to today, and two dated later (a clock that was
        // set forward and back again).
        for day in 5..=11 {
            touch(dir.path(), &format!("daily-2026-10-{day:02}.sqlite"));
        }
        touch(dir.path(), "daily-2026-10-20.sqlite");
        touch(dir.path(), "daily-2027-01-01.sqlite");
        touch(dir.path(), "daily-2026-10-01.sqlite");

        prune_daily(
            dir.path(),
            Date::parse("2026-10-11").unwrap(),
            DAILY_BACKUPS_KEPT,
        )
        .unwrap();

        // Only the day older than the newest seven up to today goes; the
        // future ones are neither counted nor deleted.
        let left = names(dir.path());
        assert!(
            !left.contains(&"daily-2026-10-01.sqlite".to_owned()),
            "{left:?}"
        );
        assert_eq!(left.len(), 9, "{left:?}");
        assert!(left.contains(&"daily-2026-10-05.sqlite".to_owned()));
        assert!(left.contains(&"daily-2026-10-20.sqlite".to_owned()));
        assert!(left.contains(&"daily-2027-01-01.sqlite".to_owned()));
    }

    #[test]
    fn prune_keeps_everything_when_few_days_are_dated_up_to_today() {
        let dir = tempfile::tempdir().unwrap();
        for day in 1..=3 {
            touch(dir.path(), &format!("daily-2026-10-{day:02}.sqlite"));
        }
        for day in 12..=20 {
            touch(dir.path(), &format!("daily-2026-10-{day:02}.sqlite"));
        }
        prune_daily(
            dir.path(),
            Date::parse("2026-10-11").unwrap(),
            DAILY_BACKUPS_KEPT,
        )
        .unwrap();
        assert_eq!(names(dir.path()).len(), 12);
    }
}
