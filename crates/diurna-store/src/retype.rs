//! Changing the type of an existing item (D65): [`Store::set_item_type`].
//!
//! The scope works as in [`Store::edit_occurrence`]: `This` detaches the day,
//! `Future` splits the series, `All` edits the row. Only the item's `type_id`
//! changes (and, when asked, where a one-off sits): plugin fields, actuals,
//! notes and a running timer stay with the item, so converting back finds
//! them again. The one thing that depends on the type is the link to todos:
//! the interface gives todos only to `core/block` items, so leaving that type
//! sends the open linked todos back to the pool. Done todos keep their link as
//! history.

use diurna_core::builtin::BLOCK_TYPE_ID;
use diurna_core::{Date, Minutes};
use rusqlite::{params, Connection};

use crate::items::{apply_edit, apply_type, require_item, ItemEdit};
use crate::scoped::{move_item, scope_target};
use crate::{EditScope, Store, StoreError};

/// What [`Store::set_item_type`] changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeChange {
    /// The new item type id, such as `core-sleep/night`. The store does not know
    /// which types exist; the caller checks that.
    pub type_id: String,
    /// A new date and start (minutes from midnight, past 1440 for a night)
    /// for the converted item, which must be a one-off or the detached copy
    /// made by [`EditScope::This`]. The app uses it to file an item into or
    /// out of the night frame (D52).
    pub place: Option<(Date, Minutes)>,
}

/// What [`Store::set_item_type`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeChanged {
    /// The item that now has the new type: the item itself for a one-off and
    /// for [`EditScope::All`], else the new detached copy or split-off series.
    pub item_id: String,
    /// How many open todos were unlinked from the converted block. Only todos
    /// linked directly to the block count, not their subtasks.
    pub unlinked_todos: usize,
}

impl Store {
    /// Changes the type of the occurrence of `item_id` on `date` to
    /// `change.type_id`, reaching as far as `scope` says, in one undo step
    /// ("Change type"). Returns the item that now has the new type (see
    /// [`TypeChanged::item_id`] and [`Store::edit_occurrence`]) and how many
    /// todos were unlinked.
    ///
    /// - Plugin fields (any namespace), actuals, notes and a running timer
    ///   are kept.
    /// - When the old type is `core/block` and the new one is not, the open
    ///   todos linked to the affected occurrences are unlinked. Done todos
    ///   keep their link.
    /// - `change.place` moves the converted one-off to a new date and start,
    ///   with its actual, dated fields, timer date and todo links, as
    ///   [`Store::move_single`] does.
    /// - Setting the type the item already has, without a `place`, changes
    ///   nothing, detaches nothing and records no step.
    ///
    /// # Errors
    ///
    /// [`StoreError::ItemNotFound`] for an unknown id,
    /// [`StoreError::NotAnOccurrence`] if a series has no occurrence on `date`
    /// (for `This` and `Future`), [`StoreError::IsASeries`] if `place` is
    /// given and the converted item is a series, and
    /// [`StoreError::InvalidInput`] for an empty `type_id` or a start in
    /// `place` that is out of range. On any error nothing is changed.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::Date;
    /// use diurna_store::{EditScope, NewItem, Store, TypeChange};
    ///
    /// let mut store = Store::open_in_memory()?;
    /// let day = Date::parse("2026-10-12")?;
    /// let id = store.create_item(&NewItem::one_off("core/event", "Work", day, 540, 120))?;
    /// let change = TypeChange { type_id: "core/block".into(), place: None };
    /// let done = store.set_item_type(&id, day, EditScope::All, &change)?;
    /// assert_eq!((done.item_id.as_str(), done.unlinked_todos), (id.as_str(), 0));
    /// assert_eq!(store.get_item(&id)?.map(|i| i.type_id), Some("core/block".into()));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn set_item_type(
        &mut self,
        item_id: &str,
        date: Date,
        scope: EditScope,
        change: &TypeChange,
    ) -> Result<TypeChanged, StoreError> {
        let current = self
            .get_item(item_id)?
            .ok_or_else(|| StoreError::ItemNotFound(item_id.to_owned()))?;
        if current.type_id == change.type_id && change.place.is_none() {
            return Ok(TypeChanged {
                item_id: current.id,
                unlinked_todos: 0,
            });
        }
        let tx = self.begin_step("Change type")?;
        let item = require_item(&tx, item_id)?;
        let target = scope_target(&tx, &item, date, scope)?;
        apply_type(&tx, &target, &change.type_id)?;
        let unlinked_todos = if item.type_id == BLOCK_TYPE_ID && change.type_id != BLOCK_TYPE_ID {
            unlink_open_todos(&tx, &target)?
        } else {
            0
        };
        if let Some((new_date, start_min)) = change.place {
            let placed = require_item(&tx, &target)?;
            if placed.is_series() {
                return Err(StoreError::IsASeries(placed.id));
            }
            move_item(&tx, &placed, new_date)?;
            let restart = ItemEdit {
                start_min: Some(start_min),
                ..ItemEdit::default()
            };
            apply_edit(&tx, &target, &restart)?;
        }
        tx.commit()?;
        Ok(TypeChanged {
            item_id: target,
            unlinked_todos,
        })
    }
}

/// Sends the open todos linked to the block `block_id` back to the pool and
/// returns how many there were.
fn unlink_open_todos(conn: &Connection, block_id: &str) -> Result<usize, StoreError> {
    Ok(conn.execute(
        "UPDATE todos SET block_id = NULL, block_date = NULL
         WHERE block_id = ?1 AND done = 0",
        params![block_id],
    )?)
}
