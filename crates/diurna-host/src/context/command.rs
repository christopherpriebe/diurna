//! The context of a `prepare` call: the plugin's plan context (its history
//! request, settings with defaults, collections) plus the item the command
//! acts on.

use diurna_sdk::{Context, Date, Item};

use super::{
    ContextBuilder, ContextError, HistoryReach, Moment, OfferedProposal, PassItem, PassRequest,
};
use crate::item_id;

/// What a command is invoked on, see [`ContextBuilder::command_context`].
#[derive(Debug, Clone, PartialEq)]
pub struct CommandContext {
    /// The context `prepare` is called with: the same as the plugin's `plan`
    /// context (the standing proposals of other plugins included), so a
    /// command sees what the planner sees.
    pub context: Context,
    /// The occurrence the command acts on, with its merged fields and
    /// `occupied` span, if one was selected. It need not be among the
    /// context's items (the plugin's history request may not cover it).
    pub item: Option<Item>,
}

impl ContextBuilder<'_> {
    /// Builds the context for a command of plugin `plugin_id`: its `plan`
    /// context at `moment` (see the `context` module docs), and, if `selected`
    /// names an occurrence (the stored item id and the date it occurs on), that
    /// item as it would appear in any context, so the plugin can address it in
    /// its edits by `item.id`.
    ///
    /// # Errors
    ///
    /// [`ContextError::Host`] for an unknown plugin,
    /// [`ContextError::Calendar`] if the calendar cannot be read,
    /// [`ContextError::NoSuchItem`] if the occurrence does not exist.
    pub fn command_context(
        &self,
        moment: Moment,
        offered: &[OfferedProposal],
        plugin_id: &str,
        selected: Option<(&str, Date)>,
    ) -> Result<CommandContext, ContextError> {
        let pass = self.pass(moment, offered, &[plugin_id], None)?;
        let context = pass.plan_context(plugin_id)?.context;
        let item = selected
            .map(|(item_id, date)| self.occurrence_item(moment, &context, item_id, date))
            .transpose()?;
        Ok(CommandContext { context, item })
    }

    /// The context of the plugin's `upgrade` command (D56): its `plan` context
    /// at `moment`, except that the history ranges for its own item types
    /// reach back to the earliest stored item of those types, whatever the
    /// request says, so a migration sees all of the user's data. Other types,
    /// settings, collections and proposals are as in the plan context. A
    /// source that cannot tell the earliest date
    /// ([`CalendarSource::earliest_date`](crate::CalendarSource::earliest_date))
    /// leaves the ranges as requested.
    ///
    /// # Errors
    ///
    /// [`ContextError::Host`] for an unknown plugin,
    /// [`ContextError::Calendar`] if the calendar cannot be read.
    pub fn migration_context(
        &self,
        moment: Moment,
        offered: &[OfferedProposal],
        plugin_id: &str,
    ) -> Result<Context, ContextError> {
        let request = PassRequest {
            plan: &[plugin_id],
            ..PassRequest::default()
        };
        let pass = self.pass_with(moment, offered, &request, HistoryReach::ToEarliest)?;
        Ok(pass.plan_context(plugin_id)?.context)
    }

    /// The item of the occurrence of `stored_id` on `date`: the context's own
    /// copy if it holds it, else read and timed like the items of a pass.
    fn occurrence_item(
        &self,
        moment: Moment,
        context: &Context,
        stored_id: &str,
        date: Date,
    ) -> Result<Item, ContextError> {
        let entry = self
            .source
            .occurrences(date, date)?
            .into_iter()
            .find(|e| e.item_id == stored_id && e.date == date)
            .ok_or_else(|| ContextError::NoSuchItem {
                item_id: stored_id.to_owned(),
                date,
            })?;
        let id = item_id::of_entry(&entry);
        if let Some(held) = context.items.iter().find(|i| i.id == id) {
            return Ok(held.clone());
        }
        let data = self
            .source
            .fields(&[(stored_id, date)])?
            .into_iter()
            .next()
            .unwrap_or_default();
        let mut item = Item::new(id, &entry.type_id, &entry.title, date, entry.planned);
        item.actual = entry.actual;
        item.source = entry.source;
        item.data = data;
        let mut items = [PassItem::real(item)];
        let settings = self.timing_settings()?;
        self.apply_timing(moment.now_ms, &mut items, &settings)?;
        let [timed] = items;
        Ok(timed.item)
    }
}
