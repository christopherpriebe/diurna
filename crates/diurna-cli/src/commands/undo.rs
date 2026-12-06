//! `undo`: reverts one step of the undo history.

use diurna_api as api;
use serde_json::json;

use crate::data;
use crate::error::CliError;

use super::{json_report, text_report, Context, Report};

pub(super) fn undo(ctx: &Context<'_>, step: i64) -> Result<Report, CliError> {
    let mut writable = data::open_write(ctx.dir, false)?;
    let undone = api::undo_step(&mut writable.store, step)?;
    if ctx.json {
        // `id` as before; `undo_step` is the name every write result gives it.
        return json_report(&json!({
            "id": undone.id,
            "undo_step": undone.id,
            "label": undone.label,
        }));
    }
    Ok(text_report(
        format!("Undid: {}\n", undone.label),
        Vec::new(),
    ))
}
