//! Sanity checks on plugin output. A plugin is untrusted: whatever it
//! returns is checked here before the host stores, caches or draws it.
//!
//! The runtimes call these checks on every hook result; one function per
//! kind of output: [`proposals`] (then [`normalise_proposals`]), [`timing`]
//! (a batch of [`attachments`]), [`warnings`], [`stats`], [`problems`],
//! [`readings`] and [`prepared`] (a command's edits, validated as a whole) and
//! [`upgraded`]. Each reports the first problem as
//! [`CallError::InvalidOutput`], which counts as a failed call; [`upgraded`]
//! instead drops the answers it cannot accept and says which.
//!
//! Besides the shape checks documented on each function (ids, keys, field
//! declarations, ...), every output is bounded:
//!
//! | Limit | Constant | Value | Applies to |
//! | --- | --- | --- | --- |
//! | Entries per list and call | [`MAX_ENTRIES`] | 1000 | proposals, attachments, warnings, stats |
//! | Bytes per string | [`MAX_STRING_BYTES`] | 4096 | titles, keys, reasons, labels, messages, text values |
//! | Readings per `parse` call | [`MAX_READINGS`] | 16 | readings |
//! | Edits per command | [`MAX_EDITS`] | 200 | the edits of a prepared command |
//! | Detail lines per command | [`MAX_DETAILS`] | 50 | a prepared command |
//! | Encoded size of a command's edits | [`MAX_EDITS_BYTES`] | 256 KiB | a prepared command |
//! | Segments per field value | [`MAX_SEGMENTS`] | 64 | segments fields of proposals |
//! | Minutes per segment | [`MAX_SEGMENT_MINUTES`](diurna_sdk::MAX_SEGMENT_MINUTES) | 1440 (a day) | segments fields of proposals |
//! | Earliest span start or end | [`SPAN_MIN`] | -2880 (two days before the item's midnight) | proposals, attachments |
//! | Latest span start or end | [`SPAN_MAX`] | 4320 (three days after the item's midnight) | proposals, attachments |
//!
//! Spans are in minutes from the midnight of the item's date; they are also
//! rejected if inverted (`end` before `start`). The planned span of a proposal
//! (and of a `create-item` edit, and of a reading) must also be one the store
//! accepts: `0..=`[`MAX_START_MIN`] for the start, at most [`MAX_DUR_MIN`] long
//! and ending by [`MAX_END_MIN`], so no ghost is drawn that cannot be accepted.
//!
//! # Examples
//!
//! ```
//! use diurna_host::{validate, CallError};
//! use diurna_sdk::{Attachment, Span};
//!
//! assert!(validate::attachments(&[Attachment::new("travel", Span::new(-30, 0))]).is_ok());
//!
//! // Wrong way round.
//! let inverted = [Attachment::new("travel", Span::new(0, -30))];
//! assert!(matches!(
//!     validate::attachments(&inverted),
//!     Err(CallError::InvalidOutput(_))
//! ));
//! ```

use std::collections::{HashMap, HashSet};

pub use diurna_core::{MAX_DUR_MIN, MAX_END_MIN, MAX_START_MIN};
use diurna_sdk::{
    in_span_window, Attachment, Context, Date, Field, FieldDef, FieldKind, FieldRef, FieldValue,
    Info, Item, ItemType, Owner, Phase, Problem, Proposal, Span, Stat, Stored, Subject, Warning,
    MAX_FIELD_STRING_BYTES,
};
pub use diurna_sdk::{
    MAX_DETAILS, MAX_EDITS, MAX_EDITS_BYTES, MAX_ENTRIES, MAX_READINGS, MAX_SEGMENTS, SPAN_MAX,
    SPAN_MIN,
};

mod commands;

pub use commands::{prepared, readings};

use crate::field_write::refs_in;
use crate::CallError;

/// Longest string, in bytes, accepted anywhere in plugin output.
pub const MAX_STRING_BYTES: usize = MAX_FIELD_STRING_BYTES;

/// Longest piece of plugin-supplied text quoted in an error message, in
/// characters.
const PREVIEW_CHARS: usize = 40;

/// An invalid-output error with `message`.
fn invalid(message: String) -> CallError {
    CallError::InvalidOutput(message)
}

/// The start of plugin-supplied `text`, short enough to quote in an error.
fn preview(text: &str) -> String {
    text.chars().take(PREVIEW_CHARS).collect()
}

/// Fails if a list has more than [`MAX_ENTRIES`] entries; `what` names the
/// list in the message.
fn check_count(what: &str, len: usize) -> Result<(), CallError> {
    if len > MAX_ENTRIES {
        Err(invalid(format!(
            "too many {what} ({len}, at most {MAX_ENTRIES})"
        )))
    } else {
        Ok(())
    }
}

/// Fails if `value` is longer than [`MAX_STRING_BYTES`]; `what` names it in
/// the message.
fn check_string(what: &str, value: &str) -> Result<(), CallError> {
    if value.len() > MAX_STRING_BYTES {
        Err(invalid(format!(
            "{what} is longer than {MAX_STRING_BYTES} bytes"
        )))
    } else {
        Ok(())
    }
}

/// Fails if `span` is inverted or outside the [`SPAN_MIN`]..=[`SPAN_MAX`]
/// window; `what` names its owner in the message.
fn check_span(what: &str, span: &Span) -> Result<(), CallError> {
    if !span.is_valid() {
        return Err(invalid(format!(
            "{what} has an inverted span ({} to {})",
            span.start, span.end
        )));
    }
    if !in_span_window(span) {
        return Err(invalid(format!(
            "{what} has a span ({} to {}) outside the range {SPAN_MIN} to {SPAN_MAX}",
            span.start, span.end
        )));
    }
    Ok(())
}

/// Fails if `span`, the planned span of a proposal or reading, is one the
/// store would refuse (see [`Span::is_plannable`]): that would draw a ghost
/// whose Accept fails. It is also checked by [`check_span`] first.
fn check_planned_span(what: &str, span: &Span) -> Result<(), CallError> {
    check_span(what, span)?;
    if !span.is_plannable() {
        return Err(invalid(format!(
            "{what} has a planned span ({} to {}) the calendar cannot store: it must start from \
             0 to {MAX_START_MIN}, be at most {MAX_DUR_MIN} minutes long and end by {MAX_END_MIN}",
            span.start, span.end
        )));
    }
    Ok(())
}

/// Checks the proposals returned by one `plan` call of the plugin described
/// by `info`:
///
/// - at most [`MAX_ENTRIES`] of them, keys non-empty and unique within the
///   call;
/// - `type_id` is one of the plugin's own item types;
/// - the planned span is not inverted, within the span limits and one the
///   store accepts (`0 <= start <= 2879`, at most a day long, ending by 2880);
/// - every plan field is declared for the plan phase (phase `plan` or
///   `both`) by the item type or by one of the plugin's own extensions that
///   applies to it (D39: a planner fills the fields of its own extension,
///   such as a warm-up, on its proposals), appears once, and its value fits
///   the declared kind ([`FieldDef::check`](diurna_sdk::FieldDef::check): finite numbers
///   within bounds, a declared choice option, ...);
/// - strings stay within [`MAX_STRING_BYTES`].
///
/// # Errors
///
/// [`CallError::InvalidOutput`] describing the first problem.
pub fn proposals(info: &Info, proposals: &[Proposal]) -> Result<(), CallError> {
    check_count("proposals", proposals.len())?;
    let mut keys = HashSet::new();
    for proposal in proposals {
        if proposal.key.is_empty() {
            return Err(invalid("proposal with an empty key".into()));
        }
        check_string("proposal key", &proposal.key)?;
        if !keys.insert(proposal.key.as_str()) {
            return Err(invalid(format!(
                "duplicate proposal key `{}`",
                proposal.key
            )));
        }
        check_proposal(info, proposal)?;
    }
    Ok(())
}

/// Checks one proposal (whose key [`proposals`] already checked): its type,
/// strings, span and plan fields.
fn check_proposal(info: &Info, proposal: &Proposal) -> Result<(), CallError> {
    let what = format!("proposal `{}`", proposal.key);
    let Some(item_type) = info.item_types.iter().find(|t| t.id == proposal.type_id) else {
        return Err(invalid(format!(
            "{what} has type `{}`, which is not an item type of plugin `{}`",
            proposal.type_id, info.id
        )));
    };
    check_string(&format!("{what} title"), &proposal.title)?;
    check_string(&format!("{what} reason"), &proposal.reason)?;
    check_planned_span(&what, &proposal.planned)?;
    check_plan_fields(info, item_type, &what, &proposal.plan)
}

/// Checks the plan fields of an item of `item_type` that something of the
/// plugin described by `info` (a proposal, a reading, a command's new item)
/// is about to create: each is declared for the plan phase, set once, and
/// fits its kind. `what` names the owner in the message.
fn check_plan_fields(
    info: &Info,
    item_type: &ItemType,
    what: &str,
    plan: &[Field],
) -> Result<(), CallError> {
    let mut seen = HashSet::new();
    for field in plan {
        check_string(&format!("{what} field key"), &field.key)?;
        let Some(def) = plan_field_def(info, item_type, &field.key) else {
            return Err(invalid(format!(
                "{what} sets field `{}`, which is not a plan field of `{}`",
                field.key, item_type.id
            )));
        };
        if !seen.insert(field.key.as_str()) {
            return Err(invalid(format!("{what} sets field `{}` twice", field.key)));
        }
        def.check(&field.value)
            .map_err(|e| invalid(format!("{what} field `{}`: {e}", field.key)))?;
    }
    Ok(())
}

/// Checks that the references in the plan fields of `proposals` (returned by
/// a `plan` call over `ctx`) point at entries of the context's collection
/// snapshots: the collection must be one the plugin was given, and its entry
/// must be in it. A snapshot that is not `complete` cannot show an entry
/// missing, so refs into it pass (D54). Call it after [`proposals`].
///
/// # Errors
///
/// [`CallError::InvalidOutput`] naming the first missing entry.
pub fn proposal_refs(info: &Info, ctx: &Context, proposals: &[Proposal]) -> Result<(), CallError> {
    let snapshots = SnapshotKeys::of(ctx);
    for proposal in proposals {
        let Some(item_type) = info.item_types.iter().find(|t| t.id == proposal.type_id) else {
            continue;
        };
        for field in &proposal.plan {
            let Some(def) = plan_field_def(info, item_type, &field.key) else {
                continue;
            };
            for r in refs_in(&def.kind, &field.value) {
                let what = || format!("proposal `{}` field `{}`", proposal.key, field.key);
                let Some(snapshot) = snapshots.get(r.collection) else {
                    return Err(invalid(format!(
                        "{} refers to the collection `{}`, which was not in the context",
                        what(),
                        r.collection
                    )));
                };
                if snapshot.complete && !snapshot.keys.contains(r.key) {
                    return Err(invalid(format!(
                        "{} refers to `{}`, which {} has no entry for",
                        what(),
                        preview(r.key),
                        r.collection
                    )));
                }
            }
        }
    }
    Ok(())
}

/// The keys of one collection snapshot of a context, and whether it holds
/// every entry of the collection.
struct SnapshotKeys<'a> {
    complete: bool,
    keys: HashSet<&'a str>,
}

impl<'a> SnapshotKeys<'a> {
    /// The snapshots of `ctx` by collection id, built once per call.
    fn of(ctx: &'a Context) -> HashMap<&'a str, SnapshotKeys<'a>> {
        ctx.collections
            .iter()
            .map(|c| {
                let snapshot = SnapshotKeys {
                    complete: c.complete,
                    keys: c.entries.iter().map(|e| e.key.as_str()).collect(),
                };
                (c.id.as_str(), snapshot)
            })
            .collect()
    }
}

/// The declaration of the plan-phase field `key` of `item_type`: one of the
/// type's own fields or a field of one of the plugin's extensions that applies
/// to the type.
fn plan_field_def<'a>(info: &'a Info, item_type: &'a ItemType, key: &str) -> Option<&'a FieldDef> {
    let extension_fields = info
        .extensions
        .iter()
        .filter(|e| e.applies_to_type(&item_type.id))
        .flat_map(|e| &e.fields);
    item_type
        .fields
        .iter()
        .chain(extension_fields)
        .find(|d| d.key == key && matches!(d.phase, Phase::Plan | Phase::Both))
}

/// Checks attachments: at most [`MAX_ENTRIES`], labels within
/// [`MAX_STRING_BYTES`], spans not inverted and within the span limits.
///
/// # Errors
///
/// [`CallError::InvalidOutput`] describing the first problem.
pub fn attachments(attachments: &[Attachment]) -> Result<(), CallError> {
    check_count("attachments", attachments.len())?;
    for a in attachments {
        check_string("attachment label", &a.label)?;
        check_span(&format!("attachment `{}`", a.label), &a.span)?;
    }
    Ok(())
}

/// Checks the attachments of a batched `timing` call: one list per item
/// (`expected` of them), each passing [`attachments`].
///
/// # Errors
///
/// [`CallError::InvalidOutput`] describing the first problem.
pub fn timing(expected: usize, batch: &[Vec<Attachment>]) -> Result<(), CallError> {
    if batch.len() != expected {
        return Err(invalid(format!(
            "timing answered for {} items, asked about {expected}",
            batch.len()
        )));
    }
    batch.iter().try_for_each(|list| attachments(list))
}

/// Checks warnings returned by `check` for the context `ctx` of the plugin
/// described by `info`:
///
/// - at most [`MAX_ENTRIES`], messages within [`MAX_STRING_BYTES`];
/// - an item warning (`Subject::Item`) names an item of `ctx.items`;
/// - a day warning (`Subject::Day`) names a day inside `window` (the visible
///   window the context was built for, if any) or inside one of the plugin's
///   history ranges (`today - days_back` to `today + days_ahead`);
/// - a plugin warning (`Subject::Plugin`) needs nothing;
/// - a field reference goes only with an item subject, names a field the
///   plugin declares that applies to the item's type (a field of its own item
///   type, or of one of its extensions that applies to the type), and, with a
///   `row`, points inside the rows the item holds for that field.
///
/// # Errors
///
/// [`CallError::InvalidOutput`] describing the first problem.
pub fn warnings(
    info: &Info,
    ctx: &Context,
    window: Option<(Date, Date)>,
    warnings: &[Warning],
) -> Result<(), CallError> {
    check_count("warnings", warnings.len())?;
    warnings
        .iter()
        .try_for_each(|w| check_warning(info, ctx, window, w))
}

/// Checks one warning against the rules listed at [`warnings`].
fn check_warning(
    info: &Info,
    ctx: &Context,
    window: Option<(Date, Date)>,
    w: &Warning,
) -> Result<(), CallError> {
    let what = format!("warning `{}`", preview(&w.message));
    let item = match &w.subject {
        Subject::Item(id) => {
            if id.is_empty() {
                return Err(invalid(format!("{what} has an empty item id")));
            }
            let Some(item) = ctx.items.iter().find(|i| i.id == *id) else {
                return Err(invalid(format!(
                    "warning about unknown item `{}`",
                    preview(id)
                )));
            };
            Some(item)
        }
        Subject::Day(day) => {
            if !day_allowed(info, ctx.today, window, *day) {
                return Err(invalid(format!(
                    "{what} is about {day}, outside the window and the plugin's history ranges"
                )));
            }
            None
        }
        Subject::Plugin => None,
    };
    if let Some(field) = &w.field {
        let Some(item) = item else {
            return Err(invalid(format!(
                "{what} points at a field but is not about an item"
            )));
        };
        check_field_ref(info, item, field, &what)?;
    }
    check_string("warning message", &w.message)
}

/// Whether `day` is in the visible `window` or in a history range of `info`.
fn day_allowed(info: &Info, today: Date, window: Option<(Date, Date)>, day: Date) -> bool {
    window.is_some_and(|(from, to)| from <= day && day <= to)
        || info.history.ranges.iter().any(|range| {
            let offset = today.days_until(day);
            -i64::from(range.days_back) <= offset && offset <= i64::from(range.days_ahead)
        })
}

/// Checks that `field` names a field `info` declares for `item`'s type and,
/// with a row, that the item's value has that row.
fn check_field_ref(
    info: &Info,
    item: &Item,
    field: &FieldRef,
    what: &str,
) -> Result<(), CallError> {
    let Some(def) = declared_field(info, &item.type_id, &field.key) else {
        return Err(invalid(format!(
            "{what} points at field `{}`, which plugin `{}` does not declare for `{}`",
            preview(&field.key),
            info.id,
            item.type_id
        )));
    };
    let Some(row) = field.row else {
        return Ok(());
    };
    if !matches!(def.kind, FieldKind::Rows(_)) {
        return Err(invalid(format!(
            "{what} points at a row of `{}`, which is not a rows field",
            field.key
        )));
    }
    // The value of the phase the field is declared for; of a field in both
    // phases, the actual one if there is one (the later phase wins).
    let own = || item.data.iter().filter(|d| d.plugin == info.id);
    let plan = || own().flat_map(|d| d.plan.iter());
    let actual = || own().flat_map(|d| d.actual.iter());
    let found = match def.phase {
        Phase::Plan => plan().find(|f| f.key == field.key),
        Phase::Actual => actual().find(|f| f.key == field.key),
        Phase::Both => actual()
            .find(|f| f.key == field.key)
            .or_else(|| plan().find(|f| f.key == field.key)),
    };
    match found.map(|f| &f.value) {
        Some(FieldValue::Rows(rows)) if (row as usize) < rows.len() => Ok(()),
        Some(FieldValue::Rows(rows)) => Err(invalid(format!(
            "{what} points at row {row} of `{}`, which has {} rows",
            field.key,
            rows.len()
        ))),
        _ => Err(invalid(format!(
            "{what} points at row {row} of `{}`, which the item has no rows for",
            field.key
        ))),
    }
}

/// The field `key` that `info` declares for items of `type_id`, in any phase:
/// one of the plugin's own type's fields or of an extension that applies to
/// the type.
fn declared_field<'a>(info: &'a Info, type_id: &str, key: &str) -> Option<&'a FieldDef> {
    let own = info.item_types.iter().filter(|t| t.id == type_id);
    let extensions = info
        .extensions
        .iter()
        .filter(|e| e.applies_to_type(type_id));
    own.flat_map(|t| &t.fields)
        .chain(extensions.flat_map(|e| &e.fields))
        .find(|d| d.key == key)
}

/// Puts the plan fields of `proposals` into their declared form
/// ([`FieldDef::normalise`](diurna_sdk::FieldDef::normalise): choices in
/// declared order, row cells in column order), so what is stored on accept
/// compares equal to what the user would write. Call it after [`proposals`]
/// accepted them; fields that are not declared are left alone.
pub fn normalise_proposals(info: &Info, proposals: &mut [Proposal]) {
    for proposal in proposals {
        normalise_plan(info, &proposal.type_id, &mut proposal.plan);
    }
}

/// Puts the plan fields of an item of type `type_id` into declared form;
/// fields that are not declared, or a type that is not the plugin's, are left
/// alone.
fn normalise_plan(info: &Info, type_id: &str, plan: &mut [Field]) {
    let Some(item_type) = info.item_types.iter().find(|t| t.id == type_id) else {
        return;
    };
    for field in plan {
        if let Some(def) = plan_field_def(info, item_type, &field.key) {
            def.normalise(&mut field.value);
        }
    }
}

/// Checks the problems a `validate` call returned: at most [`MAX_ENTRIES`],
/// messages and column keys within [`MAX_STRING_BYTES`].
///
/// # Errors
///
/// [`CallError::InvalidOutput`] describing the first problem.
pub fn problems(problems: &[Problem]) -> Result<(), CallError> {
    check_count("problems", problems.len())?;
    for p in problems {
        check_string("problem message", &p.message)?;
        if let Some(column) = &p.column {
            check_string("problem column", column)?;
        }
    }
    Ok(())
}

/// Checks the answer of an `upgrade` call for `values`. There must be one
/// entry per value (anything else is invalid output). A new value that is not
/// of the kind the plugin declares for its field today, or fails
/// [`FieldDef::check`](diurna_sdk::FieldDef::check), or is for a field the
/// plugin does not declare, is replaced by `None`, so the old value stays and
/// the other answers still count. Returns a message for each value so
/// dropped, for the plugin's log.
///
/// # Errors
///
/// [`CallError::InvalidOutput`] if `out` has another length than `values`.
pub fn upgraded(
    info: &Info,
    values: &[Stored],
    out: &mut [Option<FieldValue>],
) -> Result<Vec<String>, CallError> {
    if out.len() != values.len() {
        return Err(invalid(format!(
            "upgrade answered for {} values, asked about {}",
            out.len(),
            values.len()
        )));
    }
    let mut dropped = Vec::new();
    for (stored, answer) in values.iter().zip(out.iter_mut()) {
        let Some(new) = answer.as_ref() else { continue };
        let problem = match owner_field(info, &stored.owner, &stored.key) {
            None => Some("it is not declared".to_owned()),
            Some(def) if !def.kind.holds(new) => Some("it is not of the declared kind".to_owned()),
            Some(def) => def.check(new).err().map(|e| e.to_string()),
        };
        if let Some(problem) = problem {
            dropped.push(format!(
                "upgrade of `{}` was not applied: {problem}; the old value is kept",
                preview(&stored.key)
            ));
            *answer = None;
        }
    }
    Ok(dropped)
}

/// The declaration of field `key` of `owner`.
pub(crate) fn owner_field<'a>(info: &'a Info, owner: &Owner, key: &str) -> Option<&'a FieldDef> {
    let fields: &[FieldDef] = match owner {
        Owner::ItemType(id) => &info.item_types.iter().find(|t| t.id == *id)?.fields,
        Owner::Extension(id) => &info.extensions.iter().find(|e| e.id == *id)?.fields,
        Owner::Setting => &info.settings,
        Owner::Collection(id) => &info.collections.iter().find(|c| c.id == *id)?.fields,
    };
    fields.iter().find(|f| f.key == key)
}

/// Checks stats: at most [`MAX_ENTRIES`], labels and values within
/// [`MAX_STRING_BYTES`].
///
/// # Errors
///
/// [`CallError::InvalidOutput`] describing the first problem.
pub fn stats(stats: &[Stat]) -> Result<(), CallError> {
    check_count("stats", stats.len())?;
    for s in stats {
        check_string("stat label", &s.label)?;
        check_string("stat value", &s.value)?;
    }
    Ok(())
}
