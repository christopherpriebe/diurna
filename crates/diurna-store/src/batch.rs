//! Creating several items as one undo step ([`Store::create_items_with_plans`]),
//! which is what copying a day or a week needs: one step to undo, however many
//! items it made, and several items and todos as one step
//! ([`Store::create_entries`]), which is what the command line's `--lines`
//! needs (D121).

use diurna_sdk::Field;

use crate::fields::NewPlanItem;
use crate::todos::{check_estimate, clean_text, insert_task};
use crate::{NewItem, NewTask, Store, StoreError};

/// An item to create with the plan values of the plugins that own them, for
/// [`Store::create_items_with_plans`].
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedItem {
    /// The item. A copy of a day's item is a one-off, so `recur` is `None`.
    pub item: NewItem,
    /// Per owning plugin id, its plan fields.
    pub plans: Vec<(String, Vec<Field>)>,
}

impl PlannedItem {
    /// The plan values as the borrowed pairs the checks take.
    fn borrowed_plans(&self) -> Vec<(&str, &[Field])> {
        self.plans
            .iter()
            .map(|(plugin, plan)| (plugin.as_str(), plan.as_slice()))
            .collect()
    }
}

/// One thing to create with [`Store::create_entries`]: an item with its plan
/// values, or a todo.
#[derive(Debug, Clone, PartialEq)]
pub enum NewEntry {
    /// An item and the plan values of the plugins that own them.
    Item(PlannedItem),
    /// A todo (its parent and link, if any, are checked when it is written).
    Task(NewTask),
}

impl NewEntry {
    /// Runs the checks that need no database: for an item, the ones
    /// [`Store::create_item_with_plans`] makes before it opens a step; for a
    /// todo, that its text is not blank and its estimate is 1 to 1440. A todo's
    /// parent and link are checked against the database when it is written.
    ///
    /// # Errors
    ///
    /// As [`Store::create_item_with_plans`] for an item;
    /// [`StoreError::EmptyTodo`] or [`StoreError::InvalidEstimate`] for a todo.
    pub fn check(&self) -> Result<(), StoreError> {
        self.checked().map(|_| ())
    }

    /// The checks of [`NewEntry::check`], keeping what the write needs: the
    /// one place they are made, shared with [`Store::create_entries`].
    fn checked(&self) -> Result<Checked<'_>, StoreError> {
        match self {
            NewEntry::Item(planned) => Ok(Checked::Item(NewPlanItem::checked_plans(
                &planned.item,
                &planned.borrowed_plans(),
                None,
            )?)),
            NewEntry::Task(task) => {
                clean_text(&task.fields.text)?;
                check_estimate(task.fields.estimate_min)?;
                Ok(Checked::Task(task))
            }
        }
    }
}

impl Store {
    /// Creates every entry of `entries`, items with their plan values and
    /// todos, in order, in one transaction that records one undo step called
    /// `label`: undoing it removes all of them at once. Returns the new ids in
    /// the order given. An empty list changes nothing and records no step.
    ///
    /// Every entry is checked ([`NewEntry::check`]) before anything is
    /// written, so a refused one leaves nothing behind; a todo's parent and
    /// link are checked as it is written and also leave nothing behind.
    ///
    /// # Errors
    ///
    /// As [`Store::create_item_with_plans`] for an item and [`Store::add_task`]
    /// for a todo. Nothing is stored on error.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::Date;
    /// use diurna_store::{NewEntry, NewItem, NewTask, PlannedItem, Store, TaskFields};
    ///
    /// let mut store = Store::open_in_memory()?;
    /// let day = Date::parse("2026-10-12")?;
    /// let item = NewEntry::Item(PlannedItem {
    ///     item: NewItem::one_off("core/event", "Gym", day, 540, 30),
    ///     plans: Vec::new(),
    /// });
    /// let todo = NewEntry::Task(NewTask {
    ///     fields: TaskFields { text: "Pack bag".into(), due: None, priority: None, estimate_min: None },
    ///     parent_id: None,
    ///     link: None,
    /// });
    /// let ids = store.create_entries(&[item, todo], "Add items and todos")?;
    /// assert_eq!(ids.len(), 2);
    ///
    /// store.undo()?;
    /// assert!(store.occurrences(day, day)?.is_empty());
    /// assert!(store.list_todos()?.is_empty());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn create_entries(
        &mut self,
        entries: &[NewEntry],
        label: &str,
    ) -> Result<Vec<String>, StoreError> {
        if entries.is_empty() {
            return Ok(Vec::new());
        }
        let checked = entries
            .iter()
            .map(NewEntry::checked)
            .collect::<Result<Vec<_>, _>>()?;
        let tx = self.begin_step(label)?;
        let ids = checked
            .iter()
            .map(|entry| match entry {
                Checked::Item(new) => new.insert(&tx),
                Checked::Task(task) => insert_task(&tx, task),
            })
            .collect::<Result<Vec<_>, _>>()?;
        tx.commit()?;
        Ok(ids)
    }

    /// Creates every item of `items`, each with its plan values, in one
    /// transaction that records one undo step called `label` (such as
    /// `Copy week`): undoing it removes all of them at once. Returns the new
    /// ids in the order given. An empty list changes nothing and records no
    /// step.
    ///
    /// Every item and value is checked as [`Store::create_item_with_plans`]
    /// checks it before anything is written, so a refused one leaves nothing
    /// behind.
    ///
    /// # Errors
    ///
    /// As [`Store::create_item_with_plans`]. Nothing is stored on error.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::Date;
    /// use diurna_store::{NewItem, PlannedItem, Store};
    ///
    /// let mut store = Store::open_in_memory()?;
    /// let day = Date::parse("2026-10-12")?;
    /// let item = |title: &str| PlannedItem {
    ///     item: NewItem::one_off("core/event", title, day, 540, 30),
    ///     plans: Vec::new(),
    /// };
    /// let ids = store.create_items_with_plans(&[item("A"), item("B")], "Copy day")?;
    /// assert_eq!(ids.len(), 2);
    /// assert_eq!(store.occurrences(day, day)?.len(), 2);
    ///
    /// store.undo()?;
    /// assert!(store.occurrences(day, day)?.is_empty());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn create_items_with_plans(
        &mut self,
        items: &[PlannedItem],
        label: &str,
    ) -> Result<Vec<String>, StoreError> {
        let borrowed: Vec<Vec<(&str, &[Field])>> = items
            .iter()
            .map(|i| {
                i.plans
                    .iter()
                    .map(|(plugin, plan)| (plugin.as_str(), plan.as_slice()))
                    .collect()
            })
            .collect();
        let checked = items
            .iter()
            .zip(&borrowed)
            .map(|(i, plans)| NewPlanItem::checked_plans(&i.item, plans, None))
            .collect::<Result<Vec<_>, _>>()?;
        if checked.is_empty() {
            return Ok(Vec::new());
        }
        let tx = self.begin_step(label)?;
        let ids = checked
            .iter()
            .map(|new| new.insert(&tx))
            .collect::<Result<Vec<_>, _>>()?;
        tx.commit()?;
        Ok(ids)
    }
}

/// An entry that passed its checks, ready to write.
enum Checked<'a> {
    Item(NewPlanItem<'a>),
    Task(&'a NewTask),
}
