//! Duplicating an occurrence onto another day ([`Store::duplicate_occurrence`]).
//!
//! The copy is a new one-off item built from the source's plan: its type,
//! title and time, the occurrence's plan fields and a single note merged from
//! the series and day notes. Everything that records what happened (actuals,
//! the timer, actual-phase fields, linked todos) stays with the source.

use diurna_core::Date;

use crate::day_tables::ItemDay;
use crate::items::{insert_item, new_id, NewItem};
use crate::notes::{effective_note, insert_note};
use crate::occurrences::require_occurrence;
use crate::scoped::copy_plan_fields_of_day;
use crate::{Store, StoreError};

impl Store {
    /// Copies the occurrence of `item_id` on `date` to a new one-off item on
    /// `target` and returns the new item's id (port of the prototype's `dup`).
    ///
    /// The copy has the same type, title, start and duration. It also gets the
    /// source's plan fields as they show on that day (the prototype copies the
    /// overhead segments before and after): series-level values overlaid by the
    /// day's own, stored on the copy's own date, where a one-off keeps its
    /// values. It also gets, as its note, the series note and the
    /// day's note joined by a blank line (see [`Store::effective_note`]). It
    /// does not get the day's actual, a running timer, linked todos, actual-phase
    /// plugin fields, or any recurrence, and it is not a proposal
    /// (`source` is `None`). The source is left unchanged.
    ///
    /// The store has no default for `target`; the prototype uses the day after
    /// `date`, which is left to the caller. `target` may equal `date`.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::ItemNotFound`] for an unknown id,
    /// [`StoreError::NotAnOccurrence`] if the item does not occur on `date`,
    /// and [`StoreError::Sqlite`] on database failure. On error nothing is
    /// changed.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::{Date, Rule};
    /// use diurna_store::{NewItem, Store};
    ///
    /// let mut store = Store::open_in_memory()?;
    /// let day = Date::parse("2026-10-12")?;
    /// let series = store.create_item(&NewItem {
    ///     type_id: "core/event".into(),
    ///     title: "Gym".into(),
    ///     date: Date::parse("2026-10-05")?,
    ///     start_min: 1080,
    ///     dur_min: 60,
    ///     recur: Some(Rule::Weekly),
    ///     until: None,
    ///     source: None,
    /// })?;
    /// store.set_note(&series, Some(day), "Leg day")?;
    ///
    /// let copy = store.duplicate_occurrence(&series, day, day.add_days(1)?)?;
    /// let copy = store.get_item(&copy)?.expect("the copy exists");
    /// assert_eq!(copy.title, "Gym");
    /// assert_eq!(copy.recur, None);
    /// assert_eq!(copy.date.to_string(), "2026-10-13");
    /// assert_eq!(store.get_note(&copy.id, None)?.as_deref(), Some("Leg day"));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn duplicate_occurrence(
        &mut self,
        item_id: &str,
        date: Date,
        target: Date,
    ) -> Result<String, StoreError> {
        let tx = self.begin_step("Duplicate item")?;
        let item = require_occurrence(&tx, item_id, date)?;
        let id = new_id();
        insert_item(
            &tx,
            &id,
            &NewItem {
                type_id: item.type_id.clone(),
                title: item.title.clone(),
                date: target,
                start_min: item.start_min,
                dur_min: item.dur_min,
                recur: None,
                until: None,
                source: None,
            },
        )?;
        copy_plan_fields_of_day(&tx, ItemDay::new(item_id, date), ItemDay::new(&id, target))?;
        let note = effective_note(&tx, item_id, date)?;
        if !note.is_empty() {
            insert_note(&tx, &id, None, &note)?;
        }
        tx.commit()?;
        Ok(id)
    }
}
