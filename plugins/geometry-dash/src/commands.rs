//! The plugin's command: "Make this the current level".
//!
//! Adding a level is not a command: commands take no arguments, so levels are
//! added in the level list editor, or inline from the picker of a run's level.

use diurna_sdk::prelude::*;

use crate::collection;
use crate::levels::Levels;
use crate::model::{Session, PRACTICE_TYPE_ID};
use crate::settings::LEVEL_KEY;

/// Id of the command that makes a session's level the current one.
pub(crate) const SET_CURRENT: &str = "set_current_level";

/// The manifest's commands.
pub(crate) fn defs() -> Vec<CommandDef> {
    vec![CommandDef::new(SET_CURRENT, "Make this the current level")
        .keywords(["level", "current", "practice"])
        .target(CommandTarget::Item)]
}

/// What command `inv.command` does.
pub(crate) fn prepare(inv: &Invocation) -> Result<Prepared, String> {
    match inv.command.as_str() {
        SET_CURRENT => set_current(inv),
        other => Err(format!("unknown command {other:?}")),
    }
}

/// Sets `current_level` to the last level the selected session played, or
/// planned when it played none.
fn set_current(inv: &Invocation) -> Result<Prepared, String> {
    let item = inv
        .item
        .as_ref()
        .filter(|i| i.type_id == PRACTICE_TYPE_ID)
        .ok_or("Select a GD session first.")?;
    let ctx = &inv.ctx;
    let levels = Levels::new(collection::read_entries(ctx));
    let session = Session::of(item, &levels);
    let play = session
        .levels
        .last()
        .ok_or("This session has no level yet.")?;
    let key = &play.key;
    if levels.entry(key).is_none() {
        return Err("That level is no longer in your level list.".to_owned());
    }
    Ok(
        Prepared::new(format!("Make {} the current level", play.name)).edit(Edit::SetSetting(
            Field::new(LEVEL_KEY, FieldValue::Ref(key.clone())),
        )),
    )
}
