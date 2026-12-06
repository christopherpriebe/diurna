//! The commands that only read: `day`, `week`, `search` and `data-dir`, and
//! `backup`, which reads the database and writes a copy of it into `backups/`.

use std::path::PathBuf;

use diurna_api as api;
use diurna_api::dto::OccurrenceDto;
use diurna_core::{Date, MINUTES_PER_DAY};
use diurna_store::Store;
use serde_json::json;

use crate::data;
use crate::error::CliError;
use crate::render;

use super::{date_of, json_report, text_report, today, Context, Report};

/// The occurrences from `from` to `to`, in order. `api::occurrences` also
/// returns the items of the day before `from`; those that start before `from`
/// are dropped, except with `keep_tails` the ones that run past midnight into
/// `from` (the end of a night), which the day view shows.
fn occurrences_between(
    store: &Store,
    from: Date,
    to: Date,
    keep_tails: bool,
) -> Result<Vec<OccurrenceDto>, CliError> {
    let mut found = api::occurrences(store, &from.to_string(), &to.to_string())?;
    found.retain(|o| o.date >= from || (keep_tails && o.planned.end > MINUTES_PER_DAY));
    found.sort_by_key(|o| (o.date, o.planned.start));
    Ok(found)
}

pub(super) fn day(ctx: &Context<'_>, word: Option<&str>) -> Result<Report, CliError> {
    let date = date_of(word, today(ctx)?)?;
    let store = data::open_read(ctx.dir)?;
    let found = occurrences_between(&store, date, date, true)?;
    if ctx.json {
        return json_report(&json!({"date": date, "occurrences": found}));
    }
    Ok(text_report(render::day_block(date, &found), Vec::new()))
}

pub(super) fn week(ctx: &Context<'_>, word: Option<&str>) -> Result<Report, CliError> {
    let date = date_of(word, today(ctx)?)?;
    let back = i64::from(date.weekday().number_from_monday()) - 1;
    let range = |days: i64, from: Date| {
        from.add_days(days)
            .map_err(|e| CliError::Usage(format!("the week of {date} is out of range: {e}")))
    };
    let monday = range(-back, date)?;
    let sunday = range(6, monday)?;
    let store = data::open_read(ctx.dir)?;
    let found = occurrences_between(&store, monday, sunday, false)?;
    if ctx.json {
        return json_report(&json!({"from": monday, "to": sunday, "occurrences": found}));
    }
    let mut stdout = String::new();
    for offset in 0..7 {
        let day = range(offset, monday)?;
        if offset > 0 {
            stdout.push('\n');
        }
        let of_day: Vec<OccurrenceDto> = found.iter().filter(|o| o.date == day).cloned().collect();
        stdout.push_str(&render::day_block(day, &of_day));
    }
    Ok(text_report(stdout, Vec::new()))
}

/// Searches items and todos for `query`, as the app's search palette does.
/// Reads only, so it works while the app runs.
pub(super) fn search(ctx: &Context<'_>, query: &str) -> Result<Report, CliError> {
    let store = data::open_read(ctx.dir)?;
    let hits = api::search(&store, ctx.clock.as_ref(), query)?;
    if ctx.json {
        return json_report(&json!({"query": query.trim(), "hits": hits}));
    }
    Ok(text_report(render::search_hits(&hits), Vec::new()))
}

pub(super) fn data_dir(ctx: &Context<'_>) -> Result<Report, CliError> {
    let database = data::database_path(ctx.dir);
    if ctx.json {
        let value = json!({
            "data_dir": ctx.dir.display().to_string(),
            "database": database.display().to_string(),
            "exists": data::database_exists(ctx.dir),
        });
        return json_report(&value);
    }
    Ok(text_report(format!("{}\n", ctx.dir.display()), Vec::new()))
}

/// `backup [PATH]`: a copy of the database written by `api::backup_db` from a
/// read-only connection. `VACUUM INTO` only reads the source, so no lock is
/// needed and the app may be running (D119).
///
/// Without a path the file is the one the app's "Back up now" offers
/// (`api::data_info`'s default path, `backups/diurna-YYYY-MM-DD-HHMM.sqlite`).
/// With one it is where [`backup_target`] says (D122).
pub(super) fn backup(ctx: &Context<'_>, path: Option<&str>) -> Result<Report, CliError> {
    let store = data::open_read(ctx.dir)?;
    let target = match path {
        None => {
            api::data_info(&data::database_path(ctx.dir), ctx.clock.as_ref())?.default_backup_path
        }
        Some(path) => backup_target(path, ctx.clock.as_ref())?,
    };
    let path = api::backup_db(&store, &target)?;
    if ctx.json {
        return json_report(&json!({ "path": path }));
    }
    Ok(text_report(format!("{path}\n"), Vec::new()))
}

/// The absolute path `backup PATH` writes (D122). `path` is taken from the
/// current directory, as a shell would. An existing folder gets the default
/// file name in it (`api::free_backup_path`); anything else is the file
/// itself, which must not exist (not even as a dangling link) and whose
/// folder must (it is not created: a typo would otherwise leave a new tree).
/// A path that ends in a separator names a folder, so it must be one that
/// exists.
fn backup_target(path: &str, clock: &dyn api::Clock) -> Result<String, CliError> {
    let cwd = std::env::current_dir()
        .map_err(|e| CliError::Io(format!("cannot read the current directory: {e}")))?;
    // `components` drops `.` steps, so `backup .` does not print `/here/./x`.
    let joined: PathBuf = cwd.join(path).components().collect();
    if joined.is_dir() {
        return Ok(api::free_backup_path(&joined, clock)?);
    }
    // `components` also dropped a trailing separator, which says "a folder":
    // `backup ~/Dropbx/` must fail, not write a file called `Dropbx`.
    if path
        .chars()
        .next_back()
        .is_some_and(std::path::is_separator)
    {
        return Err(api::ApiError::invalid(format!("no folder {}", joined.display())).into());
    }
    if joined.symlink_metadata().is_ok() {
        return Err(api::ApiError::invalid(format!("{} already exists", joined.display())).into());
    }
    if let Some(parent) = joined.parent().filter(|p| !p.is_dir()) {
        return Err(api::ApiError::invalid(format!("no folder {}", parent.display())).into());
    }
    joined
        .to_str()
        .map(str::to_owned)
        .ok_or_else(|| CliError::Io(format!("{} is not valid UTF-8", joined.display())))
}
