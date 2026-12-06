//! Undo history, kept in the database itself.
//!
//! The design is the classic SQLite one ("Automatic Undo/Redo Using SQLite"):
//! triggers on every user table append, for each row change, the SQL that
//! reverses it to `undo_log`. Because the triggers see every row change,
//! including cascades and the effects of other triggers, no mutation can
//! forget to be undoable and no inverse has to be written by hand.
//!
//! - A **step** is one user-visible mutation. Each public mutating method
//!   opens a step with [`Store::begin_step`] inside its transaction; the
//!   triggers only log while a step is open (`undo_state.open_step` is not
//!   null). Writes made without a step, such as a test seeding rows through
//!   [`Store::conn`], are not logged and cannot be undone.
//! - The step and its log rows are written in the mutation's own transaction,
//!   so a mutation that fails and rolls back leaves no step, and a step that
//!   logged nothing (a no-op such as clearing an absent note) is removed on
//!   commit instead of showing up as an undoable action.
//! - [`Store::undo`] replays the newest step's statements newest first, in
//!   one transaction, with foreign key checks deferred to its end (the
//!   statements restore parent and child rows in whatever order they were
//!   logged). Nothing is logged during the replay, since no step is open.
//!   If the rows were changed outside the store since the step was recorded,
//!   so that a statement hits a constraint, the replay is rolled back, the
//!   step is discarded and [`StoreError::UndoFailed`] is returned, so that one
//!   stale step cannot block the older ones. Any other failure leaves the
//!   step in place for a retry.
//! - `search_fts` and its row map `search_fts_rows` have no undo triggers:
//!   the search triggers fire when the inverse statements run and bring both
//!   back in step.
//! - History is capped at [`UNDO_HISTORY_LIMIT`] steps; older ones are
//!   trimmed when a step commits. There is no redo.
//! - A value rewrite ([`Store::replace_values`]) is an **undo barrier**: it
//!   writes outside any step, and the inverse SQL of earlier steps would put
//!   the old shape back. The barrier is a cut, not a marker: the rewrite
//!   deletes every step recorded so far, in its own transaction, so `undo`
//!   reaches it as it reaches the start of an empty history. A non-empty
//!   [`Store::apply_edits_unlogged`] batch is a barrier in the same way.
//!
//! Rows are identified in the log by their natural keys, never by `rowid`, so
//! `VACUUM` cannot invalidate the log. Values are written with `quote()`.

use std::cell::Cell;
use std::ops::Deref;

use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior};

use crate::{Store, StoreError};

mod generator;
#[cfg(test)]
mod tests;

pub(crate) use generator::undo_triggers_sql;

/// How many steps are kept. When a step commits, older ones beyond this many
/// are dropped.
pub const UNDO_HISTORY_LIMIT: usize = 100;

/// A transaction that records an undo step. Dereferences to the underlying
/// [`Transaction`] (and so to the [`Connection`]).
///
/// Dropping it without [`commit`](UndoTx::commit) rolls back the changes and
/// the step with them.
#[derive(Debug)]
pub(crate) struct UndoTx<'a> {
    tx: Transaction<'a>,
    step: i64,
    /// The store's record of the step it committed last, set by `commit`.
    committed: &'a Cell<Option<i64>>,
}

impl<'a> Deref for UndoTx<'a> {
    type Target = Transaction<'a>;

    fn deref(&self) -> &Self::Target {
        &self.tx
    }
}

impl UndoTx<'_> {
    /// Renames the step, for mutations whose outcome decides the wording.
    pub(crate) fn set_label(&self, label: &str) -> Result<(), StoreError> {
        self.tx.execute(
            "UPDATE undo_steps SET label = ?2 WHERE step = ?1",
            rusqlite::params![self.step, label],
        )?;
        Ok(())
    }

    /// Closes the step and commits. A step that logged nothing is removed,
    /// and history beyond [`UNDO_HISTORY_LIMIT`] steps is trimmed. Records a
    /// step that stayed on the store ([`Store::committed_step`]).
    pub(crate) fn commit(self) -> Result<(), StoreError> {
        let tx = self.tx;
        tx.execute("UPDATE undo_state SET open_step = NULL", [])?;
        let dropped = tx.execute(
            "DELETE FROM undo_steps
             WHERE step = ?1 AND NOT EXISTS (SELECT 1 FROM undo_log WHERE step = ?1)",
            [self.step],
        )?;
        // The newest LIMIT steps stay: delete everything at or below the one
        // just past them (a no-op while the subquery is NULL).
        tx.execute(
            "DELETE FROM undo_steps WHERE step <=
                 (SELECT step FROM undo_steps ORDER BY step DESC LIMIT 1 OFFSET ?1)",
            [UNDO_HISTORY_LIMIT as i64],
        )?;
        tx.commit()?;
        // A step that logged nothing is gone, and does not erase the record of
        // an earlier one: a change can commit several steps, the last that
        // stayed is the one to name.
        if dropped == 0 {
            self.committed.set(Some(self.step));
        }
        Ok(())
    }
}

/// The undo barrier: drops every recorded step, and with them their log rows
/// (`ON DELETE CASCADE`). Called inside the transaction of a write that goes
/// around the undo triggers, so the cut is atomic with the write.
pub(crate) fn cut_history(conn: &Connection) -> Result<(), StoreError> {
    conn.execute("DELETE FROM undo_steps", [])?;
    Ok(())
}

/// A recorded step: what [`Store::undo`] reverted, or what
/// [`Store::next_undo`] says it would.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoneStep {
    /// The step's id, increasing with time.
    pub id: i64,
    /// A short description of the mutation, such as `Edit item` or
    /// `Delete todo`, suitable for a toast ("Undid: Edit item").
    pub label: String,
}

impl Store {
    /// Starts an IMMEDIATE transaction (the write lock is taken up front, so
    /// a multi-statement operation cannot fail half way on a lock upgrade)
    /// that records an undo step called `label` (a short, user-facing
    /// description such as `Edit item`; see [`UndoneStep::label`]).
    ///
    /// The caller does its writes through the returned [`UndoTx`] and ends
    /// with [`UndoTx::commit`]. Returning early with an error drops it, which
    /// rolls everything back, step included.
    pub(crate) fn begin_step(&mut self, label: &str) -> Result<UndoTx<'_>, StoreError> {
        let tx = Transaction::new(&mut self.conn, TransactionBehavior::Immediate)?;
        tx.execute("INSERT INTO undo_steps (label) VALUES (?1)", [label])?;
        let step = tx.last_insert_rowid();
        tx.execute("UPDATE undo_state SET open_step = ?1", [step])?;
        Ok(UndoTx {
            tx,
            step,
            committed: &self.committed_step,
        })
    }

    /// The newest undo step this connection committed and that stayed in the
    /// history since [`Store::forget_committed_step`] was last called (or the
    /// connection opened); `None` if there is none, or each step logged
    /// nothing (the store drops such a step). Reading does not clear it.
    ///
    /// This, not [`Store::next_undo`] read after the change, names the step of
    /// a change for [`Store::undo_if`] when another connection may write the
    /// same file (the command line beside the running app, D127): the newest
    /// step overall can be the other's, this one is always ours. Call
    /// [`Store::forget_committed_step`] before the change and this after.
    pub fn committed_step(&self) -> Option<i64> {
        self.committed_step.get()
    }

    /// Forgets the step [`Store::committed_step`] reports, so that it names
    /// only steps committed from now on.
    pub fn forget_committed_step(&self) {
        self.committed_step.set(None);
    }

    /// Reverts the most recent mutation, as one step, and removes it from the
    /// history. Returns what was undone, or `None` if there is nothing to
    /// undo.
    ///
    /// Every public mutating method of the store is one step, however many
    /// rows it touches: a scoped recurrence edit, a move with its actual and
    /// todos, or the deletion of an item with everything that cascades from
    /// it. The database afterwards equals the one before the mutation, and the
    /// search index follows. Undoing does not itself become a step, and the
    /// history keeps the last [`UNDO_HISTORY_LIMIT`] steps.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] on database failure (nothing is
    /// changed then, and the step stays in the history). Returns
    /// [`StoreError::UndoFailed`] if rows were changed outside the store's
    /// methods since the step was recorded, so that its statements no longer
    /// apply: nothing is changed, but the step is **discarded** from the
    /// history, so the next call reverts the step before it instead of
    /// failing the same way forever.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_store::Store;
    ///
    /// let mut store = Store::open_in_memory()?;
    /// let id = store.add_todo("Buy milk")?;
    /// store.delete_todo(&id)?;
    /// assert!(store.get_todo(&id)?.is_none());
    ///
    /// let undone = store.undo()?.expect("there is a step to undo");
    /// assert_eq!(undone.label, "Delete todo");
    /// assert!(store.get_todo(&id)?.is_some());
    /// # Ok::<(), diurna_store::StoreError>(())
    /// ```
    pub fn undo(&mut self) -> Result<Option<UndoneStep>, StoreError> {
        let Some(step) = newest_step(&self.conn)? else {
            return Ok(None);
        };
        self.undo_newest(step)
    }

    /// Reverts the newest step, but only if it is the step `step`, as
    /// [`Store::undo`] does. This is for a caller that announced one specific
    /// change (a toast's Undo button) and must not revert a later one instead:
    /// the id comes from [`Store::next_undo`], read right after the change.
    ///
    /// The check and the revert share one transaction, so the step cannot be
    /// replaced between them. Undoing the newest step is the only thing undo
    /// ever does (there is no redo, and older steps cannot be skipped to).
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::UndoSuperseded`] if `step` is not the newest step:
    /// a later change was recorded, `step` was undone already, or the history
    /// is empty. Nothing is changed. The other errors are those of
    /// [`Store::undo`], including [`StoreError::UndoFailed`] when `step` is the
    /// newest but cannot be replayed (it is discarded, as there).
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_store::{Store, StoreError};
    ///
    /// let mut store = Store::open_in_memory()?;
    /// let id = store.add_todo("Buy milk")?;
    /// let added = store.next_undo()?.expect("the add is a step");
    /// store.set_todo_text(&id, "Buy oat milk")?;
    ///
    /// // A later change came first: refused, nothing changed.
    /// assert!(matches!(
    ///     store.undo_if(added.id),
    ///     Err(StoreError::UndoSuperseded { .. })
    /// ));
    /// assert_eq!(store.get_todo(&id)?.expect("still there").text, "Buy oat milk");
    /// # Ok::<(), StoreError>(())
    /// ```
    pub fn undo_if(&mut self, step: i64) -> Result<UndoneStep, StoreError> {
        let newest = newest_step(&self.conn)?
            .filter(|newest| newest.id == step)
            .ok_or(StoreError::UndoSuperseded { step })?;
        self.undo_newest(newest)?
            .ok_or(StoreError::UndoSuperseded { step })
    }

    /// Reverts `step`, which was the newest a moment ago; `None` if it no
    /// longer is. Discards it if it cannot be replayed.
    fn undo_newest(&mut self, step: UndoneStep) -> Result<Option<UndoneStep>, StoreError> {
        match self.replay(&step) {
            Ok(replayed) => Ok(replayed.then_some(step)),
            Err(ReplayError::Other(e)) => Err(e),
            Err(ReplayError::Unreplayable(source)) => {
                // The replay's transaction was rolled back; drop the step in
                // a new one so it cannot block the older steps for good.
                self.conn
                    .execute("DELETE FROM undo_steps WHERE step = ?1", [step.id])?;
                Err(StoreError::UndoFailed {
                    label: step.label,
                    source,
                })
            }
        }
    }

    /// Replays `step` in one IMMEDIATE transaction and removes it. Returns
    /// `false` if the step is no longer the newest (it was undone meanwhile).
    fn replay(&mut self, step: &UndoneStep) -> Result<bool, ReplayError> {
        let tx = Transaction::new(&mut self.conn, TransactionBehavior::Immediate)
            .map_err(StoreError::from)?;
        if newest_step(&tx)?.map(|s| s.id) != Some(step.id) {
            return Ok(false);
        }
        // The inverse statements restore rows in log order reversed, which can
        // put a child back before its parent; check foreign keys at commit.
        tx.execute_batch("PRAGMA defer_foreign_keys = ON")
            .map_err(StoreError::from)?;
        let statements = tx
            .prepare("SELECT sql FROM undo_log WHERE step = ?1 ORDER BY seq DESC")
            .and_then(|mut stmt| {
                stmt.query_map([step.id], |r| r.get::<_, String>(0))?
                    .collect::<Result<Vec<_>, _>>()
            })
            .map_err(StoreError::from)?;
        for statement in statements {
            tx.execute_batch(&statement)
                .map_err(ReplayError::classify)?;
        }
        tx.execute("DELETE FROM undo_steps WHERE step = ?1", [step.id])
            .map_err(StoreError::from)?;
        // COMMIT is where a deferred foreign key violation is reported.
        tx.commit().map_err(ReplayError::classify)?;
        Ok(true)
    }

    /// The label of the step [`Store::undo`] would revert, for a menu entry
    /// such as "Undo Edit item"; `None` if the history is empty.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] on database failure.
    pub fn next_undo_label(&self) -> Result<Option<String>, StoreError> {
        Ok(newest_step(&self.conn)?.map(|step| step.label))
    }

    /// The step [`Store::undo`] would revert, as its id and label; `None` if
    /// the history is empty. Read it right after a change to name that change
    /// for [`Store::undo_if`]: labels are generic ("Edit item"), the id is
    /// not.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] on database failure.
    pub fn next_undo(&self) -> Result<Option<UndoneStep>, StoreError> {
        newest_step(&self.conn)
    }
}

/// Why [`Store::replay`] failed.
enum ReplayError {
    /// The step's statements do not apply to the current rows.
    Unreplayable(rusqlite::Error),
    /// Anything else, such as a full disk, an I/O error or an interrupt; the
    /// step stays in the history so that undo can be retried.
    Other(StoreError),
}

impl ReplayError {
    /// Sorts a SQLite error raised while replaying (or committing the
    /// replay). Only a constraint violation (a primary key, unique, check or
    /// foreign key clash with the current rows) means the step no longer
    /// applies. The write lock is held throughout, so every other error is an
    /// environmental failure, not the step's fault, and must not cost the user
    /// their undo step.
    fn classify(e: rusqlite::Error) -> Self {
        if e.sqlite_error_code() == Some(rusqlite::ErrorCode::ConstraintViolation) {
            ReplayError::Unreplayable(e)
        } else {
            ReplayError::Other(e.into())
        }
    }
}

impl From<StoreError> for ReplayError {
    fn from(e: StoreError) -> Self {
        ReplayError::Other(e)
    }
}

/// The newest recorded step, if any.
fn newest_step(conn: &Connection) -> Result<Option<UndoneStep>, StoreError> {
    Ok(conn
        .query_row(
            "SELECT step, label FROM undo_steps ORDER BY step DESC LIMIT 1",
            [],
            |r| {
                Ok(UndoneStep {
                    id: r.get(0)?,
                    label: r.get(1)?,
                })
            },
        )
        .optional()?)
}
