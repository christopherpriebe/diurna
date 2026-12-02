//! Validation of what the `parse` and `prepare` hooks return: [`readings`]
//! for quick-add and [`prepared`] for a command (D55).
//!
//! A command's edits are checked as a whole, before anything is applied, and
//! the first problem refuses the whole command. Every edit stays in the
//! plugin's own namespace and is checked the way the matching write of the
//! app is:
//!
//! | Edit | Must be | Checked like |
//! | --- | --- | --- |
//! | `set-field`, `clear-field` | an item of the invocation or its context, not a standing proposal, with a field the plugin declares for the item's type (its own type's, or an extension that applies to it) in that phase | [`validate_field_write`](crate::validate_field_write), [`validate_field_clear`](crate::validate_field_clear) |
//! | `set-setting`, `clear-setting` | one of the plugin's own settings | [`validate_setting_write`](crate::validate_setting_write), [`validate_setting_clear`](crate::validate_setting_clear) |
//! | `put-entry`, `delete-entry` | in a collection the plugin owns (reads are not enough) | [`check_entry_fields`](crate::check_entry_fields) |
//! | `create-item` | a proposal of one of the plugin's item types | a `plan` proposal ([`proposals`](super::proposals)) |
//! | `log-actual` | an item of the invocation or its context of one of the plugin's item types, with a span of positive length inside the span limits | |
//!
//! What can only be known against the store (that a `ref` names an entry that
//! exists, the plugin's `validate` hook, `unique` and the entry limit, that an
//! item still exists) is checked by the app when it applies the edits (the
//! app's `commands` module), and refuses the whole command too. The app looks
//! the target and the validated write up again there; it relies on this pass
//! for the namespace and the shape.

use diurna_sdk::{
    ActualEdit, CollectionDef, Edit, EntryPut, Info, Invocation, Item, Prepared, Reading,
    MAX_DETAILS, MAX_EDITS, MAX_EDITS_BYTES, MAX_READINGS,
};

use super::{
    check_plan_fields, check_planned_span, check_proposal, check_span, check_string, invalid,
    normalise_plan, preview, MAX_STRING_BYTES,
};
use crate::item_id::{self, ItemRef};
use crate::{
    check_entry_fields, validate_field_clear, validate_field_write, validate_setting_clear,
    validate_setting_write, CallError,
};

/// Checks the readings one `parse` call of the plugin described by `info`
/// returned and puts their plan fields into declared form:
///
/// - at most [`MAX_READINGS`];
/// - the score is a number from 0 to 1;
/// - `type_id` is one of the plugin's own item types, and the title is not
///   blank;
/// - strings stay within [`MAX_STRING_BYTES`];
/// - a planned span is one the calendar can store (not inverted, inside the
///   span limits, and plannable: see the module docs of `validate`);
/// - plan fields are declared for the plan phase by the type or one of the
///   plugin's extensions that applies to it, set once and fit their kind.
///
/// # Errors
///
/// [`CallError::InvalidOutput`] describing the first problem.
///
/// # Examples
///
/// ```
/// use diurna_host::{validate, CallError};
/// use diurna_sdk::prelude::*;
///
/// let info = Info::new("gym", "Gym", "0.1.0")
///     .item_type(ItemType::new("workout", "Workout", "#2f9e44"));
/// let day = Date::new(2026, 10, 13)?;
/// let reading = |score: f32| Reading {
///     score,
///     type_id: "gym/workout".into(),
///     title: "Legs".into(),
///     date: day,
///     planned: None,
///     plan: vec![],
///     summary: "Legs".into(),
/// };
/// assert!(validate::readings(&info, &mut [reading(0.9)]).is_ok());
/// assert!(matches!(
///     validate::readings(&info, &mut [reading(1.5)]),
///     Err(CallError::InvalidOutput(_))
/// ));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn readings(info: &Info, readings: &mut [Reading]) -> Result<(), CallError> {
    if readings.len() > MAX_READINGS {
        return Err(invalid(format!(
            "too many readings ({}, at most {MAX_READINGS})",
            readings.len()
        )));
    }
    for (n, reading) in readings.iter_mut().enumerate() {
        let what = format!("reading {} (`{}`)", n + 1, preview(&reading.title));
        if !(0.0..=1.0).contains(&reading.score) {
            return Err(invalid(format!(
                "{what} has the score {}, which is not from 0 to 1",
                reading.score
            )));
        }
        let Some(item_type) = info.item_types.iter().find(|t| t.id == reading.type_id) else {
            return Err(invalid(format!(
                "{what} has type `{}`, which is not an item type of plugin `{}`",
                preview(&reading.type_id),
                info.id
            )));
        };
        if reading.title.trim().is_empty() {
            return Err(invalid(format!("{what} has a blank title")));
        }
        check_string(&format!("{what} title"), &reading.title)?;
        check_string(&format!("{what} summary"), &reading.summary)?;
        if let Some(span) = &reading.planned {
            check_planned_span(&what, span)?;
        }
        check_plan_fields(info, item_type, &what, &reading.plan)?;
        normalise_plan(info, &reading.type_id, &mut reading.plan);
    }
    Ok(())
}

/// Checks what one `prepare` call of the plugin described by `info` returned
/// for the invocation `inv`, as a whole (see the module docs for the rules of
/// each edit), and puts the values of the edits into declared form. Also:
///
/// - the summary is not blank; strings stay within [`MAX_STRING_BYTES`];
/// - at most [`MAX_DETAILS`] detail lines and [`MAX_EDITS`] edits, whose
///   encoded size is at most [`MAX_EDITS_BYTES`].
///
/// # Errors
///
/// [`CallError::InvalidOutput`] naming the first edit that is not acceptable
/// (counted from 1) and why. The command is then refused as a whole.
///
/// # Examples
///
/// ```
/// use diurna_host::{validate, CallError};
/// use diurna_sdk::prelude::*;
///
/// let info = Info::new("gym", "Gym", "0.1.0")
///     .setting(FieldDef::setting("weekly", Kind::number().range(0.0, 7.0)));
/// let day = Date::new(2026, 10, 13)?;
/// let inv = Invocation {
///     command: "reset".into(),
///     item: None,
///     day: None,
///     ctx: Context::new(day, 600, day, vec![], vec![]),
/// };
///
/// let mut ok = Prepared::new("Reset").edit(Edit::ClearSetting("weekly".into()));
/// assert!(validate::prepared(&info, &inv, &mut ok).is_ok());
///
/// // Somebody else's setting is outside the plugin's namespace.
/// let mut bad = Prepared::new("Reset").edit(Edit::ClearSetting("other".into()));
/// assert!(matches!(
///     validate::prepared(&info, &inv, &mut bad),
///     Err(CallError::InvalidOutput(_))
/// ));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn prepared(info: &Info, inv: &Invocation, prepared: &mut Prepared) -> Result<(), CallError> {
    if prepared.summary.trim().is_empty() {
        return Err(invalid("the command has a blank summary".to_owned()));
    }
    check_string("command summary", &prepared.summary)?;
    if prepared.details.len() > MAX_DETAILS {
        return Err(invalid(format!(
            "too many detail lines ({}, at most {MAX_DETAILS})",
            prepared.details.len()
        )));
    }
    for line in &prepared.details {
        check_string("command detail", line)?;
    }
    if prepared.edits.len() > MAX_EDITS {
        return Err(invalid(format!(
            "too many edits ({}, at most {MAX_EDITS})",
            prepared.edits.len()
        )));
    }
    let size = prepared.edits_size();
    if size > MAX_EDITS_BYTES {
        return Err(invalid(format!(
            "the edits are too large ({size} bytes, at most {MAX_EDITS_BYTES})"
        )));
    }
    for (n, edit) in prepared.edits.iter_mut().enumerate() {
        let what = format!("edit {} ({})", n + 1, kind_of(edit));
        check_edit(info, inv, &what, edit)?;
    }
    Ok(())
}

/// The name of an edit in messages.
fn kind_of(edit: &Edit) -> &'static str {
    match edit {
        Edit::SetField(_) => "set-field",
        Edit::ClearField(_) => "clear-field",
        Edit::SetSetting(_) => "set-setting",
        Edit::ClearSetting(_) => "clear-setting",
        Edit::PutEntry(_) => "put-entry",
        Edit::DeleteEntry(_) => "delete-entry",
        Edit::CreateItem(_) => "create-item",
        Edit::LogActual(_) => "log-actual",
    }
}

/// Wraps the reason an edit is refused.
fn refused(what: &str, reason: impl std::fmt::Display) -> CallError {
    invalid(format!("{what}: {reason}"))
}

/// The item of `inv` (its selected item or one of its context) with this id.
/// A standing proposal shown as an item is not an item to edit.
fn item_of<'a>(inv: &'a Invocation, id: &str, what: &str) -> Result<&'a Item, CallError> {
    check_string(&format!("{what} item id"), id)?;
    if matches!(item_id::parse(id), ItemRef::Proposal { .. }) {
        return Err(refused(
            what,
            format!("`{}` is a proposal, not an item", preview(id)),
        ));
    }
    inv.item
        .iter()
        .chain(&inv.ctx.items)
        .find(|item| item.id == id)
        .ok_or_else(|| {
            refused(
                what,
                format!(
                    "item `{}` is not in the invocation or its context",
                    preview(id)
                ),
            )
        })
}

/// Checks one edit (see the module docs) and puts its value into declared
/// form.
fn check_edit(info: &Info, inv: &Invocation, what: &str, edit: &mut Edit) -> Result<(), CallError> {
    match edit {
        Edit::SetField(set) => {
            let item = item_of(inv, &set.item_id, what)?;
            set.field.value = validate_field_write(
                info,
                &item.type_id,
                &set.field.key,
                set.phase,
                &set.field.value,
            )
            .map_err(|e| refused(what, e))?
            .value
            .into_owned();
        }
        Edit::ClearField(clear) => {
            let item = item_of(inv, &clear.item_id, what)?;
            validate_field_clear(info, &item.type_id, &clear.key, clear.phase)
                .map_err(|e| refused(what, e))?;
        }
        Edit::SetSetting(field) => {
            field.value = validate_setting_write(info, &field.key, &field.value)
                .map_err(|e| refused(what, e))?
                .value
                .into_owned();
        }
        Edit::ClearSetting(key) => {
            validate_setting_clear(info, key).map_err(|e| refused(what, e))?;
        }
        Edit::PutEntry(put) => check_put(info, what, put)?,
        Edit::DeleteEntry(delete) => {
            own_collection(info, &delete.collection, what)?;
            check_entry_key(&delete.key, what)?;
        }
        Edit::CreateItem(proposal) => {
            check_proposal(info, proposal).map_err(|e| match e {
                CallError::InvalidOutput(message) => refused(what, message),
                other => other,
            })?;
            normalise_plan(info, &proposal.type_id, &mut proposal.plan);
        }
        Edit::LogActual(log) => check_log_actual(info, inv, what, log)?,
    }
    Ok(())
}

/// Checks a `put-entry` edit: a collection the plugin owns, a usable key if
/// one is given, and fields that fit the collection ([`check_entry_fields`]).
/// The fields are put into declared form.
fn check_put(info: &Info, what: &str, put: &mut EntryPut) -> Result<(), CallError> {
    let def = own_collection(info, &put.collection, what)?;
    if let Some(key) = &put.key {
        check_entry_key(key, what)?;
    }
    let fields = std::mem::take(&mut put.fields);
    put.fields = check_entry_fields(def, fields).map_err(|problems| {
        let text: Vec<String> = problems
            .iter()
            .map(|p| format!("`{}`: {}", preview(&p.field), p.message))
            .collect();
        refused(what, text.join(" "))
    })?;
    Ok(())
}

/// Checks a `log-actual` edit: an item of one of the plugin's own types and a
/// span of positive length inside the span limits.
fn check_log_actual(
    info: &Info,
    inv: &Invocation,
    what: &str,
    log: &ActualEdit,
) -> Result<(), CallError> {
    let item = item_of(inv, &log.item_id, what)?;
    if !info.item_types.iter().any(|t| t.id == item.type_id) {
        return Err(refused(
            what,
            format!(
                "`{}` is an item of `{}`, not one of plugin `{}`'s types",
                preview(&item.title),
                item.type_id,
                info.id
            ),
        ));
    }
    check_span(what, &log.actual)?;
    if log.actual.end <= log.actual.start {
        return Err(refused(what, "the actual span is empty"));
    }
    Ok(())
}

/// The collection `id` if the plugin owns it.
fn own_collection<'a>(
    info: &'a Info,
    id: &str,
    what: &str,
) -> Result<&'a CollectionDef, CallError> {
    info.collections.iter().find(|c| c.id == id).ok_or_else(|| {
        refused(
            what,
            format!(
                "collection `{}` is not one of plugin `{}`'s own collections",
                preview(id),
                info.id
            ),
        )
    })
}

/// Checks the key of an entry a command names.
fn check_entry_key(key: &str, what: &str) -> Result<(), CallError> {
    if key.is_empty() {
        return Err(refused(what, "the entry key is empty"));
    }
    if key.len() > MAX_STRING_BYTES {
        return Err(refused(
            what,
            format!("the entry key is longer than {MAX_STRING_BYTES} bytes"),
        ));
    }
    Ok(())
}
