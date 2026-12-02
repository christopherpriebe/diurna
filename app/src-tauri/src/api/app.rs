//! The application's own preferences and data: the theme, where the database
//! is, and backups.
//!
//! These are not calendar data. The theme is kept in the store's app
//! settings (so it travels with a backup) and is read once at start-up to
//! seed the window ([`crate::window`]); it is not part of the undo history.

use std::fs;
use std::path::Path;

use diurna_store::Store;

use super::clock::Clock;
use super::dto::DataInfoDto;
use super::error::ApiError;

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
    let now = clock.local_time(clock.now_ms())?;
    let minute = now.second_of_day / 60;
    let stem = format!("diurna-{}-{:02}{:02}", now.date, minute / 60, minute % 60);
    let dir = db_path.parent().unwrap_or(Path::new("")).join("backups");
    let free = std::iter::once(format!("{stem}.sqlite"))
        .chain((2..).map(|n| format!("{stem}-{n}.sqlite")))
        .map(|name| dir.join(name))
        .find(|path| path.symlink_metadata().is_err())
        .ok_or_else(|| ApiError::internal("no free backup name"))?;
    Ok(DataInfoDto {
        db_path: utf8(db_path)?,
        default_backup_path: utf8(&free)?,
    })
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
