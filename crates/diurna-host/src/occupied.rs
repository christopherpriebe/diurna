//! Occupied time: the plan plus everything extensions attach to an item.
//!
//! See "The five plugin concepts" in `docs/plugin-architecture.md`. After
//! [`apply_occupied`], every item's `occupied` span covers its planned span and
//! all the time the registered extensions attached to it, so planners and
//! rules can treat a run's commute as busy without knowing which plugin added
//! it.
//!
//! # Rules
//!
//! - **Who is asked.** Every extension of every registered plugin, in
//!   registration order. An extension is asked about the items whose type id
//!   is in its `applies_to`, or about all items if it lists `"*"`. Each
//!   extension gets one [`Registry::timing_batch`] over its items, i.e. one
//!   health event per extension and pass.
//! - **Input is order-independent.** Extensions are given the items with
//!   `occupied` equal to `planned`, whatever other extensions attach, so the
//!   result does not depend on registration order and plugins never see each
//!   other's attachments. Everything else on the item (fields, actual,
//!   source) is passed as is.
//! - **Frame.** Attachments are spans in the item's own date frame, minutes
//!   from midnight of `item.date`, exactly like `planned`: a 30-minute
//!   commute before an event planned 09:00 to 10:00 is `510..540`. The host
//!   shifts nothing; the extension computes the numbers from the item it is
//!   given.
//! - **Hull.** `occupied` is the smallest span containing `planned` and every
//!   non-empty attachment. Empty attachments are ignored. A gap between the
//!   plan and an attachment counts as occupied.
//! - **The actual counts.** Once an occurrence has a logged actual, that time
//!   was really spent, so it is busy too (see [`occupied_with_actual`]). The
//!   actual is added after the extensions have run, so they still see
//!   `occupied == planned` and never see it. What happens depends on where it
//!   lies against the *plan*:
//!   - **Joined** (it overlaps or touches the plan): `occupied` also covers
//!     the actual, so a night planned 23:00 to 08:00 and logged 02:00 to 10:00
//!     occupies 23:00 to 10:00. The attachments stay where they are.
//!   - **Replaced** (it lies apart from the plan): the occurrence was done at
//!     another time, so the planned time is free again. The attachments move
//!     with it the way a stale item's do (the `timing_cache` module): those
//!     before the plan by the start delta (actual start minus plan start),
//!     those after it by the end delta, any that overlapped the plan are
//!     dropped. `occupied` is the hull of the actual and the moved
//!     attachments, and [`Occupancy::attachments`] reports the moved ones.
//!
//!   `occupied` is one span, so it can not hold both pieces, and a hull would
//!   block the free time between them.
//! - **Failures.** A failing or paused extension is stale (see
//!   [`Outcome::stale`](crate::Outcome::stale)); the other extensions still
//!   apply. Every stale extension is reported in [`Occupancy::stale`].
//!   - Its *cached* attachments for each item are used, so time other
//!     plugins reserve does not jump when one plugin breaks. Items the
//!     extension never computed get none.
//!   - **Stale attachments follow their item.** The cache remembers the plan
//!     each entry was computed for. If the item has moved or been resized
//!     since, attachments before the old plan follow the new start, those
//!     after it follow the new end, and any that overlapped the old plan are
//!     dropped. So a stale 20-minute commute still ends where the moved event
//!     starts. The rules are in the `timing_cache` module.
//! - **Once per pass.** This function is the expensive step of building
//!   contexts, so [`ContextBuilder::pass`](crate::ContextBuilder::pass) runs
//!   it once for all contexts of a recompute.

use std::collections::HashMap;

use diurna_sdk::{Date, ExtensionDef, Field, Item, Span};

use crate::item_id::{self, ItemRef};
use crate::timing_cache::follow_span;
use crate::{HostError, Registry};

/// The settings of each plugin (by id) with its declared defaults merged in,
/// as `timing` is called with them (see
/// [`effective_settings`](crate::effective_settings)). A plugin without an
/// entry gets none.
pub type PluginSettings = HashMap<String, Vec<Field>>;

/// One piece of attached time and where it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedAttachment {
    /// The plugin that attached it.
    pub plugin: String,
    /// The extension id (`<plugin>/<local>`).
    pub extension: String,
    /// What the time is for.
    pub label: String,
    /// The time, in the item's date frame.
    pub span: Span,
}

/// One piece of attached time as the frontend draws it: where it came from,
/// and whether it is out of date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OccupancyAttachment {
    /// The plugin that attached it.
    pub plugin: String,
    /// The extension id (`<plugin>/<local>`).
    pub extension: String,
    /// What the time is for.
    pub label: String,
    /// The time, in the item's date frame.
    pub span: Span,
    /// True if the extension failed (or its plugin is paused) and this comes
    /// from its cache.
    pub stale: bool,
}

/// The occupied time of one item of the visible window: what the frontend
/// needs to draw overhead from the extension contract, without recomputing
/// field values. See [`RecomputeResult::occupancy`](crate::RecomputeResult).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemOccupancy {
    /// The item id as plugins see it (see [`item_id`](crate::item_id)): the
    /// stored id, `<id>@<date>` for a series occurrence, or
    /// `proposal:<plugin>:<key>` for a standing proposal.
    pub item_id: String,
    /// The item's date; spans are in its frame.
    pub date: Date,
    /// The logged actual of the item when the pass was made, which
    /// [`occupied`](Self::occupied) also covers (see [`occupied_with_actual`]).
    /// An actual apart from the plan moved the attachments with it.
    pub actual: Option<Span>,
    /// The plan the attachments are placed against: the item's planned span
    /// when the pass was made. Cached attachments of a failing extension have
    /// already followed the item to this plan (see the timing cache), so
    /// attachments and plan always agree. A frontend that shows the entry
    /// after the item moved again compares this with the item's current plan.
    pub planned: Span,
    /// The hull of the plan and every attachment, with the actual added by
    /// [`occupied_with_actual`].
    pub occupied: Span,
    /// The attachments behind `occupied`, in the order extensions are asked.
    pub attachments: Vec<OccupancyAttachment>,
}

impl ItemOccupancy {
    /// Takes the attachments of `plugin` away and recomputes
    /// [`occupied`](Self::occupied) from the plan and the attachments that
    /// remain, as a pass without that plugin would have left it.
    pub fn without_attachments_of(&mut self, plugin: &str) {
        self.attachments.retain(|a| a.plugin != plugin);
        self.occupied = occupied_with_actual(
            self.planned,
            self.attachments.iter().map(|a| a.span),
            self.actual,
        );
    }

    /// Whether this is the entry of a standing proposal of `plugin`.
    pub fn is_proposal_of(&self, plugin: &str) -> bool {
        matches!(
            item_id::parse(&self.item_id),
            ItemRef::Proposal { plugin: owner, .. } if owner == plugin
        )
    }
}

/// An extension whose attachments came from the cache because its call
/// failed or the plugin is paused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaleTiming {
    /// The plugin.
    pub plugin: String,
    /// The extension id.
    pub extension: String,
    /// Why the output is stale.
    pub error: Option<String>,
}

/// What [`apply_occupied`] found out besides setting `occupied`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Occupancy {
    /// The attachments of each item, aligned with the items passed in, in the
    /// order extensions are asked (the frontend draws these striped).
    pub attachments: Vec<Vec<AppliedAttachment>>,
    /// Extensions whose output is not fresh.
    pub stale: Vec<StaleTiming>,
}

/// Computes `occupied` for `items` from the attachments of every extension
/// (rules in the module docs), and returns the attachments behind it.
/// `now_ms` is only used for health tracking.
///
/// `occupied` of the items is overwritten, whatever it was.
///
/// # Examples
///
/// A plugin that reserves ten minutes before every item:
///
/// ```
/// use diurna_host::{apply_occupied, LogBuffer, NativeRuntime, Registry};
/// use diurna_sdk::prelude::*;
///
/// struct Prep;
/// impl Plugin for Prep {
///     const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;
///
///     fn describe() -> Info {
///         Info::new("prep", "Prep", "0.1.0")
///             .extension(ExtensionDef::new("before").applies_to(["*"]))
///     }
///     fn timing(_: &str, item: &Item, _: &[diurna_sdk::Field]) -> Vec<Attachment> {
///         vec![Attachment::new(
///             "prep",
///             Span::new(item.planned.start - 10, item.planned.start),
///         )]
///     }
/// }
///
/// let registry = Registry::new();
/// registry.register(NativeRuntime::<Prep>::with_log_buffer(&LogBuffer::default())?)?;
/// let mut items = vec![Item::new(
///     "a",
///     "x/event",
///     "Meeting",
///     Date::new(2026, 10, 12)?,
///     Span::new(540, 600),
/// )];
///
/// let occupancy = apply_occupied(&registry, 0, &mut items, &Default::default())?;
/// assert_eq!(items[0].occupied, Span::new(530, 600));
/// assert_eq!(occupancy.attachments[0][0].label, "prep");
/// assert!(occupancy.stale.is_empty());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// A [`HostError`] other than a plugin disappearing while the pass runs (that
/// plugin is skipped); in practice none.
pub fn apply_occupied(
    registry: &Registry,
    now_ms: u64,
    items: &mut [Item],
    settings: &PluginSettings,
) -> Result<Occupancy, HostError> {
    occupy(registry, now_ms, items, settings, true)
}

/// [`apply_occupied`], with `record` saying whether the timing calls are
/// health events (see [`Registry::timing_batch_unrecorded`]).
pub(crate) fn occupy(
    registry: &Registry,
    now_ms: u64,
    items: &mut [Item],
    settings: &PluginSettings,
    record: bool,
) -> Result<Occupancy, HostError> {
    for item in items.iter_mut() {
        item.occupied = item.planned;
    }
    let mut occupancy = Occupancy {
        attachments: vec![Vec::new(); items.len()],
        stale: Vec::new(),
    };
    for status in registry.list() {
        let Some(info) = skip_unregistered(registry.info(&status.id))? else {
            continue;
        };
        let settings = settings.get(&info.id).map_or(&[][..], Vec::as_slice);
        for def in &info.extensions {
            let extension = Extension {
                plugin: &info.id,
                def,
                settings,
            };
            apply_extension(registry, now_ms, record, extension, items, &mut occupancy)?;
        }
    }
    for (item, attached) in items.iter_mut().zip(&mut occupancy.attachments) {
        if let Some(actual) = item
            .actual
            .filter(|&a| actual_replaces_plan(item.planned, Some(a)))
        {
            follow_actual(item.planned, actual, attached);
        }
        item.occupied =
            occupied_with_actual(item.planned, attached.iter().map(|a| a.span), item.actual);
    }
    Ok(occupancy)
}

/// `None` for a plugin that was unregistered while the pass ran, so that it
/// is skipped rather than failing the pass.
fn skip_unregistered<T>(result: Result<T, HostError>) -> Result<Option<T>, HostError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(HostError::UnknownPlugin(_)) => Ok(None),
        Err(other) => Err(other),
    }
}

/// An extension to ask: whose it is, its declaration and its plugin's settings.
#[derive(Clone, Copy)]
struct Extension<'a> {
    plugin: &'a str,
    def: &'a ExtensionDef,
    settings: &'a [Field],
}

/// Asks extension `def` of `plugin` about the items it applies to, in one
/// batch, and records the attachments (and staleness) in `occupancy`. `items`
/// must still have `occupied == planned`, see the module docs.
fn apply_extension(
    registry: &Registry,
    now_ms: u64,
    record: bool,
    extension: Extension<'_>,
    items: &[Item],
    occupancy: &mut Occupancy,
) -> Result<(), HostError> {
    let Extension {
        plugin,
        def,
        settings,
    } = extension;
    let at: Vec<usize> = (0..items.len())
        .filter(|&i| def.applies_to_type(&items[i].type_id))
        .collect();
    if at.is_empty() {
        return Ok(());
    }
    let batch: Vec<Item> = at.iter().map(|&i| items[i].clone()).collect();
    let timed = if record {
        registry.timing_batch(plugin, now_ms, &def.id, &batch, settings)
    } else {
        registry.timing_batch_unrecorded(plugin, now_ms, &def.id, &batch, settings)
    };
    let Some(outcome) = skip_unregistered(timed)? else {
        return Ok(());
    };
    if outcome.stale {
        occupancy.stale.push(StaleTiming {
            plugin: plugin.to_owned(),
            extension: def.id.clone(),
            error: outcome.error,
        });
    }
    for (&i, attached) in at.iter().zip(outcome.value) {
        occupancy.attachments[i].extend(attached.into_iter().map(|a| AppliedAttachment {
            plugin: plugin.to_owned(),
            extension: def.id.clone(),
            label: a.label,
            span: a.span,
        }));
    }
    Ok(())
}

/// Whether a logged `actual` lies apart from the `planned` span: it is not
/// empty and neither overlaps nor touches it (one minute of gap is apart). The
/// occurrence then took place elsewhere, and the plan is not kept.
pub fn actual_replaces_plan(planned: Span, actual: Option<Span>) -> bool {
    actual.is_some_and(|a| !a.is_empty() && !(a.start <= planned.end && planned.start <= a.end))
}

/// The time an occurrence occupies once its logged `actual` counts: busy
/// whether or not it was planned (a late wake-up keeps the morning busy; see
/// the module docs). `attachments` are the spans as they are placed, which for
/// an actual apart from the plan are the ones moved along with it.
///
/// - No actual (or an empty one): the hull of the plan and the attachments.
/// - An actual that overlaps or touches the plan: the hull of those and the
///   actual, so their union with every attachment kept.
/// - An actual apart from the plan: the hull of the actual and the
///   attachments; the planned time is free.
///
/// # Examples
///
/// ```
/// use diurna_host::occupied_with_actual;
/// use diurna_sdk::Span;
///
/// let plan = Span::new(540, 600);
/// let commute = Span::new(520, 540);
/// // Joined: the actual runs on past the plan, the commute stays.
/// let joined = occupied_with_actual(plan, [commute].into_iter(), Some(Span::new(570, 660)));
/// assert_eq!(joined, Span::new(520, 660));
/// // Apart: the plan is free; the caller passes the commute as moved along with the actual.
/// let moved = Span::new(820, 840);
/// let apart = occupied_with_actual(plan, [moved].into_iter(), Some(Span::new(840, 900)));
/// assert_eq!(apart, Span::new(820, 900));
/// ```
pub fn occupied_with_actual(
    planned: Span,
    attachments: impl Iterator<Item = Span>,
    actual: Option<Span>,
) -> Span {
    match actual.filter(|a| !a.is_empty()) {
        None => hull(planned, attachments),
        Some(a) if actual_replaces_plan(planned, Some(a)) => hull(a, attachments),
        Some(a) => hull(hull(planned, attachments), std::iter::once(a)),
    }
}

/// Moves `attached`, placed against `planned`, to follow an `actual` apart
/// from it; attachments that overlapped the plan or would leave the span range
/// are dropped.
fn follow_actual(planned: Span, actual: Span, attached: &mut Vec<AppliedAttachment>) {
    attached.retain_mut(|a| match follow_span(planned, actual, a.span) {
        Some(span) => {
            a.span = span;
            true
        }
        None => false,
    });
}

/// The smallest span containing `planned` and all non-empty `spans`.
fn hull(planned: Span, spans: impl Iterator<Item = Span>) -> Span {
    spans.filter(|s| !s.is_empty()).fold(planned, |acc, s| {
        Span::new(acc.start.min(s.start), acc.end.max(s.end))
    })
}
