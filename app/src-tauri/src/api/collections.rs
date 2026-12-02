//! The entries of plugin collections: list, put, delete and move.
//!
//! A plugin declares a collection in its manifest (fields, a `title` field,
//! `unique` fields, a limit); the user fills it from Settings. These
//! functions are the user's side of it: the entries live in the store under
//! the collection's id, and a plugin sees them as snapshots in its contexts
//! (see `diurna_host`). Writes of another plugin's collection are not
//! possible: the owner is the plugin whose id prefixes the collection id.
//!
//! # A put
//!
//! [`put_collection_entry`] checks, in order, and refuses with `invalid`:
//!
//! 1. each field is one the collection declares, once, fits its declaration
//!    (`FieldDef::check`, then put into declared form) and its `ref`s point
//!    at entries that exist (a reference the entry already holds is left
//!    alone, even if its entry is gone since: D54);
//! 2. the `title` field is there and not blank;
//! 3. the plugin's own `validate` hook (owner `collection`) has no problem
//!    with any field;
//! 4. the store, inside its transaction: no other entry has the same value
//!    in a `unique` field, and the collection is not full.
//!
//! The refusal carries the problems with the `field` they are about, so the
//! editor can mark it. Each change is one undo step; the owner and the
//! plugins that read the collection are recomputed. Entries stay when the
//! owning plugin is uninstalled, and come back when it is installed again.
//!
//! A `ref` to an entry that is deleted later is kept and shown as missing
//! (D54): deleting never fails, and undoing the delete heals the ref.

use diurna_host::{
    check_entry_fields, check_refs, Change, CollectionOwner, FieldWriteError, RefScope, Registry,
};
use diurna_sdk::{CollectionDef, Entry, Field, FieldDef, Owner};
use diurna_store::{CollectionRules, Store, StoreError};

use super::clock::Clock;
use super::error::{ApiError, ErrorCode, ProblemDto};
use super::plugins::ask_validator_problems;
use crate::plugin_host::{now_ms, PluginHost};

/// The collection `id` with its owning plugin, or `not_found` if no installed
/// plugin declares it.
pub(super) fn registered(host: &PluginHost, id: &str) -> Result<CollectionOwner, ApiError> {
    host.registry().collection(id).ok_or_else(|| {
        ApiError::new(
            ErrorCode::NotFound,
            format!("no installed plugin has a collection `{id}`"),
        )
    })
}

/// The `not_found` error for a `key` the collection has no entry for.
fn no_entry(collection: &str, key: &str) -> ApiError {
    ApiError::new(
        ErrorCode::NotFound,
        format!("`{collection}` has no entry `{key}`"),
    )
}

/// The entries of a collection in the order the user arranged them.
///
/// # Errors
///
/// `not_found` if no installed plugin declares the collection; `internal` if
/// a stored entry is corrupt.
pub fn list_collection_entries(
    store: &Store,
    host: &PluginHost,
    collection: &str,
) -> Result<Vec<Entry>, ApiError> {
    registered(host, collection)?;
    Ok(store.list_collection_entries(collection)?)
}

/// A problem with the field `field` as a whole.
fn problem(field: &str, message: impl Into<String>) -> ProblemDto {
    ProblemDto {
        row: None,
        column: None,
        field: Some(field.to_owned()),
        message: message.into(),
    }
}

/// Checks `fields` against the collection's declaration (step 1 of the module
/// docs) and the title (step 2), and returns them in declared form. The shape
/// checks are `diurna_host::check_entry_fields`, the same function a command's
/// `put-entry` goes through; then the `ref`s of the fields that passed them.
/// `previous` is the entry being replaced, whose `ref`s are left alone (D54).
/// On failure every problem found, shape and `ref`, is returned together, so
/// the form can mark them all in one round.
fn check_fields(
    store: &Store,
    registry: &Registry,
    def: &CollectionDef,
    previous: Option<&Entry>,
    fields: Vec<Field>,
) -> Result<Vec<Field>, Vec<ProblemDto>> {
    let (passed, mut problems) = match check_entry_fields(def, fields.clone()) {
        Ok(checked) => (checked, Vec::new()),
        Err(found) => {
            let passed = fields
                .into_iter()
                .filter(|f| !found.iter().any(|p| p.field == f.key))
                .collect();
            let problems = found.into_iter().map(|p| problem(&p.field, p.message));
            (passed, problems.collect())
        }
    };
    for field in &passed {
        let Some(declared) = def.fields.iter().find(|d| d.key == field.key) else {
            continue;
        };
        let before = previous
            .and_then(|e| e.fields.iter().find(|f| f.key == field.key))
            .map(|f| &f.value);
        let scope = RefScope::Registered(registry);
        if let Err(e) = check_refs(&declared.kind, &field.value, before, scope, store) {
            problems.push(ref_problem(&field.key, &e));
        }
    }
    if problems.is_empty() {
        Ok(passed)
    } else {
        Err(problems)
    }
}

/// The problem a refused `ref` of the field `field` makes: a missing entry
/// marks the row and column of its cell, any other refusal the field as a
/// whole.
fn ref_problem(field: &str, error: &FieldWriteError) -> ProblemDto {
    match ProblemDto::from_missing_entry(error) {
        Some(cell) => ProblemDto {
            field: Some(field.to_owned()),
            ..cell
        },
        None => problem(field, error.to_string()),
    }
}

/// Words for a list of problems, for the error's message.
fn describe(problems: &[ProblemDto]) -> String {
    problems
        .iter()
        .map(|p| match &p.field {
            Some(field) => format!("{field}: {}", p.message),
            None => p.message.clone(),
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// Adds an entry to a collection, or replaces the entry `key` (which keeps
/// its place); see the module docs for the checks. Without a `key` a new
/// entry gets a generated one. Returns the stored entry.
///
/// # Errors
///
/// `not_found` for an unknown collection or a `key` it has no entry for;
/// `invalid` (with `problems`) for a field that is not declared or does not
/// fit, a missing title, a `ref` to an entry that is not there, a validator
/// problem, a repeated `unique` value or a full collection.
pub fn put_collection_entry(
    store: &mut Store,
    host: &PluginHost,
    clock: &dyn Clock,
    collection: &str,
    key: Option<&str>,
    fields: Vec<Field>,
) -> Result<Entry, ApiError> {
    let CollectionOwner { plugin, def } = registered(host, collection)?;
    let previous = key
        .map(|key| {
            store
                .get_collection_entry(collection, key)?
                .ok_or_else(|| no_entry(collection, key))
        })
        .transpose()?;
    let fields = check_fields(store, host.registry(), &def, previous.as_ref(), fields)
        .map_err(|problems| ApiError::invalid_with_problems(describe(&problems), problems))?;
    let problems = ask_validator_problems(
        host,
        clock,
        &plugin,
        &Owner::Collection(def.id.clone()),
        &fields,
    )?;
    if !problems.is_empty() {
        return Err(ApiError::invalid_with_problems(
            describe(&problems),
            problems,
        ));
    }
    let rules = CollectionRules::new(def.unique.iter().cloned(), def.max_entries);
    let entry = store
        .put_collection_entry(&plugin, collection, &rules, key, &fields)
        .map_err(|e| entry_error(&def, e))?;
    host.on_change(&Change::collection(collection), now_ms(clock));
    Ok(entry)
}

/// The API error of a refused put, with the `unique` field marked.
pub(super) fn entry_error(def: &CollectionDef, error: StoreError) -> ApiError {
    match &error {
        StoreError::NotUnique { field, .. } => {
            let label = def
                .fields
                .iter()
                .find(|f| f.key == *field)
                .map_or(field.as_str(), |f: &FieldDef| f.label.as_str());
            let p = problem(field, format!("Another entry already has this {label}."));
            ApiError::invalid_with_problems(describe(std::slice::from_ref(&p)), vec![p])
        }
        _ => error.into(),
    }
}

/// Deletes an entry. References to it elsewhere are kept (D54). One undo
/// step.
///
/// # Errors
///
/// `not_found` for an unknown collection or entry.
pub fn delete_collection_entry(
    store: &mut Store,
    host: &PluginHost,
    clock: &dyn Clock,
    collection: &str,
    key: &str,
) -> Result<(), ApiError> {
    registered(host, collection)?;
    if !store.delete_collection_entry(collection, key)? {
        return Err(no_entry(collection, key));
    }
    host.on_change(&Change::collection(collection), now_ms(clock));
    Ok(())
}

/// Moves an entry to place `to` (0 is first; past the end means last). One
/// undo step; moving it to where it is changes nothing.
///
/// # Errors
///
/// `not_found` for an unknown collection or entry.
pub fn move_collection_entry(
    store: &mut Store,
    host: &PluginHost,
    clock: &dyn Clock,
    collection: &str,
    key: &str,
    to: usize,
) -> Result<(), ApiError> {
    registered(host, collection)?;
    store.move_collection_entry(collection, key, to)?;
    host.on_change(&Change::collection(collection), now_ms(clock));
    Ok(())
}
