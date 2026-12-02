//! The host side of the fixtures: a [`World`] (a calendar at a moment), the
//! in-memory [`CalendarSource`] over it and the contexts the host's own
//! `ContextBuilder` builds from it.

use std::collections::HashSet;

use diurna_host::{
    CalendarEntry, CalendarError, CalendarSource, ContextBuilder, LogBuffer, Moment, NativeRuntime,
    Registry,
};
use diurna_running_plugin::Running;
use diurna_sdk::prelude::*;
use diurna_sdk::Plugin;

use crate::fixtures::d;

/// A calendar at a moment: what the app would hold and know.
pub struct World {
    pub today: Date,
    pub now: i32,
    pub items: Vec<Item>,
    pub settings: Vec<Field>,
}

/// A [`World`] at `today`, `now` minutes from local midnight.
pub fn context(today: &str, now: i32, items: Vec<Item>, settings: Vec<Field>) -> World {
    World {
        today: d(today),
        now,
        items,
        settings,
    }
}

/// An in-memory calendar the host's `ContextBuilder` reads: the items of a
/// [`World`] as stored occurrences, with their plugin fields and the
/// settings of the running plugin.
struct MemCalendar<'a>(&'a World);

impl CalendarSource for MemCalendar<'_> {
    fn occurrences(&self, from: Date, to: Date) -> Result<Vec<CalendarEntry>, CalendarError> {
        // Everything that starts in `[from - 1 day, to]`, like the store.
        let from = from.add_days(-1).map_err(CalendarError::new)?;
        Ok(self
            .0
            .items
            .iter()
            .filter(|i| i.date >= from && i.date <= to)
            .map(|i| CalendarEntry {
                item_id: i.id.clone(),
                date: i.date,
                title: i.title.clone(),
                type_id: i.type_id.clone(),
                planned: i.planned,
                recurring: false,
                actual: i.actual,
                source: i.source.clone(),
            })
            .collect())
    }

    fn fields(&self, requests: &[(&str, Date)]) -> Result<Vec<Vec<PluginData>>, CalendarError> {
        Ok(requests
            .iter()
            .map(|(id, date)| {
                self.0
                    .items
                    .iter()
                    .find(|i| i.id == *id && i.date == *date)
                    .map(|i| i.data.clone())
                    .unwrap_or_default()
            })
            .collect())
    }

    fn settings(&self, plugin: &str) -> Result<Vec<Field>, CalendarError> {
        Ok(if plugin == "running" {
            self.0.settings.clone()
        } else {
            vec![]
        })
    }

    fn dismissed(&self, _: &str) -> Result<HashSet<String>, CalendarError> {
        Ok(HashSet::new())
    }

    fn dismissed_since(&self, _: &str, _: u64, _: usize) -> Result<Vec<String>, CalendarError> {
        Ok(Vec::new())
    }

    fn collection_entries(&self, _: &str, _: usize) -> Result<(Vec<Entry>, bool), CalendarError> {
        Ok((Vec::new(), true))
    }

    fn entry_exists(&self, _: &str, _: &str) -> Result<bool, CalendarError> {
        Ok(false)
    }

    fn accepted_sources(&self, keys: &[&str]) -> Result<HashSet<(String, String)>, CalendarError> {
        Ok(self
            .0
            .items
            .iter()
            .filter_map(|i| Some((i.type_id.clone(), i.source.clone()?)))
            .filter(|(_, source)| keys.contains(&source.as_str()))
            .collect())
    }
}

/// Twenty minutes of travel before and after every event, so events occupy
/// more than they are planned for.
struct Travel;

/// Minutes of travel on each side of an event.
const TRAVEL_MINUTES: i32 = 20;

impl Plugin for Travel {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("core-overhead", "Overhead", "0.1.0")
            .extension(ExtensionDef::new("travel").applies_to(["core/event"]))
    }

    fn timing(extension_id: &str, item: &Item, _: &[diurna_sdk::Field]) -> Vec<Attachment> {
        if extension_id != "core-overhead/travel" {
            return vec![];
        }
        vec![
            Attachment::new(
                "Travel",
                Span::new(item.planned.start - TRAVEL_MINUTES, item.planned.start),
            ),
            Attachment::new(
                "Travel",
                Span::new(item.planned.end, item.planned.end + TRAVEL_MINUTES),
            ),
        ]
    }
}

/// The host's contexts for `world`: a `ContextBuilder` pass over the
/// in-memory calendar with the running and travel plugins registered.
fn host_pass(world: &World, check: Option<(Date, Date)>) -> diurna_host::RecomputePass {
    let registry = Registry::new();
    registry
        .register(NativeRuntime::<Running>::with_log_buffer(&LogBuffer::default()).expect("native"))
        .expect("register running");
    registry
        .register(NativeRuntime::<Travel>::with_log_buffer(&LogBuffer::default()).expect("native"))
        .expect("register travel");
    let calendar = MemCalendar(world);
    let moment = Moment {
        today: world.today,
        now: world.now,
        now_ms: 1_000,
    };
    ContextBuilder::new(&registry, &calendar)
        .pass(moment, &[], &["running"], check)
        .expect("the host builds the pass")
}

/// The running plugin's plan (and summarize) context, as the host builds it.
pub fn host_plan_context(world: &World) -> Context {
    host_pass(world, None)
        .plan_context("running")
        .expect("plan context")
        .context
}

/// The running plugin's check context for the visible window `from..=to`.
pub fn host_check_context(world: &World, from: Date, to: Date) -> Context {
    host_pass(world, Some((from, to)))
        .check_contexts()
        .contexts
        .into_iter()
        .find(|(id, _)| id == "running")
        .expect("a check context for running")
        .1
}
