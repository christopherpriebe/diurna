//! The built-in plugin `core-sleep` ("Sleep"): the nightly sleep schedule,
//! the warning for anything that cuts into it, and the week's sleep average.
//!
//! It is written against the same contract as any third-party plugin (see
//! "Sleep (`core-sleep`)" in `docs/plugin-architecture.md`) and reproduces
//! the prototype's `sleepConflict` and `renderWeekStats`. Read it top-down as
//! an example plugin: constants, the manifest ([`Sleep::describe`]), the three
//! hooks, then the small helpers they share. The design decisions behind the
//! planner and the rule are D26 in `docs/decisions.md`.
//!
//! # What it provides
//!
//! - **Item type** `core-sleep/night` ([`NIGHT_TYPE_ID`]) on the background
//!   layer, 480 minutes by default, with the actual-phase fields `quality`
//!   (poor, ok, good) and `wakeups` (a count).
//! - **Settings**:
//!   - [`BEDTIME`], a time of day; 23:00 by default.
//!   - [`TARGET`], a duration in whole minutes: how long a night should be;
//!     8 h by default (and when zero).
//!   - [`WEEKEND_BEDTIME`], a time of day, optional (no default); replaces
//!     the bedtime for nights that start on a Friday or a Saturday.
//!
//!   A bedtime (either one) before [`NIGHT_CUTOFF`] (12:00) is read as after
//!   midnight at the end of the night's date, so 00:30 plans `1470..1950` and a bedtime of 0 means
//!   midnight (1440).
//! - **Planner.** One [`Mode::Standing`] proposal for every night from last
//!   night (it is still going on this morning) through the horizon, keyed
//!   `sleep:<YYYY-MM-DD>` after the night's start date. The planned span is in
//!   the frame of that date, bedtime to bedtime plus target, so it normally
//!   reaches past 1440 (`1380..1860`). A date whose planned night is
//!   overlapped by a real `core-sleep/night` item gets no proposal. The real
//!   item may be logged, moved or made by the user, whatever its source and
//!   whichever date it is filed under: a night dated the 13th that starts at
//!   00:30 covers the 12th, not the 13th. The host turns a standing proposal
//!   into a real item when the user logs or moves it.
//! - **Parser.** A `parse` hook with no keywords, so the host asks it only
//!   when the quick-add line starts with the slash name of the night type
//!   (`/sleep`, D65). When the core read no time (`core.planned` is unset)
//!   the plugin answers one reading at the user's bedtime for the night of
//!   `core.date`, as long as the target (or as long as the length typed with
//!   the command, `/sleep 6h`), with the score 0.9 (above the core's 0.5, so
//!   Enter adds it). When a time was typed it adds nothing, and the core's
//!   reading stands.
//! - **Rule.** For every item of any plugin except a night, a
//!   [`Severity::Conflict`] warning when its `occupied` span overlaps the
//!   planned span of a night, real or standing, or the logged span of a
//!   night that has an actual (planned 23:00 to 08:00 and logged 02:00 to
//!   10:00, it blocks the morning until 10:00 and no longer the evening). The
//!   overlaps with all nights are added up (a minute covered by two nights counts once), and the
//!   message is always `Cuts into planned sleep by 25m, overhead included.`:
//!   the prototype and the architecture doc use that one sentence whether or
//!   not overhead contributed, because the `occupied` span is what is
//!   compared.
//! - **Stat** "Sleep, avg": the mean logged length (actual span) of the nights
//!   in the view (the range on screen: a day, a week or a month) against the
//!   target, `6h 58m / 7h 30m`, or `— / 8h` when no night is logged. A night
//!   belongs to the day it starts on, like the sidebar. The label is the
//!   prototype's for the current week; for any other range it ends with where
//!   that is (`Sleep, avg, in the week of 19 Oct`, see [`View::phrase`]).
//!
//! # History
//!
//! The plugin asks for its own nights from [`DAYS_BACK`] = 7 days back to
//! [`DAYS_AHEAD`] = 14 days ahead; the second is also the planning horizon. The
//! host adds the nights of the view for `summarize`.
//!
//! # Examples
//!
//! ```
//! use diurna_builtin::sleep::Sleep;
//! use diurna_sdk::prelude::*;
//!
//! let today = Date::new(2026, 10, 12)?;
//! let ctx = Context::new(today, 600, Date::new(2026, 10, 14)?, vec![], vec![]);
//! let nights = Sleep::plan(&ctx).unwrap();
//! // Last night, which is still going on, and the three nights from today.
//! assert_eq!(nights.len(), 4);
//! assert_eq!(nights[0].key, "sleep:2026-10-11");
//! assert_eq!(nights[1].key, "sleep:2026-10-12");
//! assert_eq!(nights[1].planned, Span::new(1380, 1860));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use diurna_core::builtin::{self, SLEEP_NIGHT_LOCAL_ID};
use diurna_core::quick::typed_duration;
use diurna_core::MAX_END_MIN;
use diurna_sdk::prelude::*;

/// Id of the plugin.
pub const PLUGIN_ID: &str = builtin::SLEEP_PLUGIN_ID;

/// Full id of the item type of a night.
pub const NIGHT_TYPE_ID: &str = builtin::SLEEP_NIGHT_TYPE_ID;

/// Setting: bedtime, a time of day.
pub const BEDTIME: &str = "bedtime";
/// Setting: the length a night should have, a duration in whole minutes.
pub const TARGET: &str = "target";
/// Setting (optional, a time of day): bedtime for nights starting on a Friday
/// or Saturday. Written with a dash, as in the architecture doc.
pub const WEEKEND_BEDTIME: &str = "weekend-bedtime";

/// How many days before today the plugin asks to see nights.
pub const DAYS_BACK: u32 = 7;
/// How many days after today the plugin asks to see nights; also how far
/// ahead it plans.
pub const DAYS_AHEAD: u32 = 14;

/// Name of the plugin, label of its item type and title of its proposals.
const NAME: &str = "Sleep";
/// Label of the weekly average in the stats.
const STAT_LABEL: &str = "Sleep, avg";

/// Bedtime when the setting is unset: 23:00, in minutes since midnight.
const DEFAULT_BEDTIME: Minutes = 23 * 60;
/// Night length when the target is unset: 8 hours, in minutes.
const DEFAULT_TARGET: Minutes = 8 * 60;
/// Longest target the setting accepts: 24 hours, in seconds.
const MAX_TARGET_SECONDS: u32 = 24 * 60 * 60;
/// Score of the `/sleep` reading at the user's bedtime. The core's readings
/// score 0.5, so this one is offered first.
const BEDTIME_READING_SCORE: f32 = 0.9;
/// Most nights one `plan` call proposes, whatever the horizon says.
const MAX_NIGHTS: i64 = 366;

// The Ink UI ignores manifest colours for the core types and draws them with
// its own theme. This value (the prototype's `--sleep`) is a fallback for
// other views that only have the manifest.

/// Manifest colour of a night.
const COLOR_NIGHT: &str = "#5A48C4";

/// The sleep plugin, see the [module docs](self).
pub struct Sleep;

impl Plugin for Sleep {
    const HOOKS: &'static [Hook] = &[Hook::Plan, Hook::Check, Hook::Summarize, Hook::Parse];

    fn describe() -> Info {
        Info::new(PLUGIN_ID, NAME, env!("CARGO_PKG_VERSION"))
            .item_type(
                ItemType::new(SLEEP_NIGHT_LOCAL_ID, NAME, COLOR_NIGHT)
                    .layer(Layer::Background)
                    .default_minutes(DEFAULT_TARGET as u32)
                    .field(
                        "quality",
                        Kind::choice(["poor", "ok", "good"]),
                        Phase::Actual,
                    )
                    .field("wakeups", Kind::number().min(0.0).step(1.0), Phase::Actual),
            )
            .setting(
                FieldDef::setting(BEDTIME, Kind::time()).default(FieldValue::Time(DEFAULT_BEDTIME)),
            )
            .setting(
                FieldDef::setting(TARGET, Kind::duration().minutes().max(MAX_TARGET_SECONDS))
                    .default(FieldValue::Duration(DEFAULT_TARGET as u32 * 60)),
            )
            .setting(FieldDef::setting(WEEKEND_BEDTIME, Kind::time()))
            .history([NIGHT_TYPE_ID], DAYS_BACK, DAYS_AHEAD)
    }

    fn plan(ctx: &Context) -> Result<Vec<Proposal>, String> {
        let target = target(&ctx.settings);
        let real_nights: Vec<&Item> = nights(ctx).collect();
        // From last night, which is still going on this morning, through the
        // horizon; one slot of the guard is taken by last night.
        let last = ctx.today.days_until(ctx.horizon_end).min(MAX_NIGHTS - 2);
        let mut proposals = Vec::new();
        for offset in -1..=last {
            let date = ctx.today.add_days(offset).map_err(|e| e.to_string())?;
            let bedtime = bedtime_on(&ctx.settings, date);
            let planned = night_span(bedtime, target);
            if is_covered(planned, date, &real_nights) {
                continue;
            }
            proposals.push(
                Proposal::new(
                    format!("sleep:{date}"),
                    NIGHT_TYPE_ID,
                    NAME,
                    date,
                    planned,
                    bedtime_summary(bedtime, target),
                )
                .mode(Mode::Standing),
            );
        }
        Ok(proposals)
    }

    fn check(ctx: &Context) -> Vec<Warning> {
        let all_nights: Vec<&Item> = nights(ctx).collect();
        ctx.items
            .iter()
            .filter(|item| item.type_id != NIGHT_TYPE_ID)
            .filter_map(|item| {
                let overlap = overlap_with_nights(item, &all_nights);
                (overlap > 0).then(|| {
                    Warning::item(
                        &item.id,
                        Severity::Conflict,
                        format!(
                            "Cuts into planned sleep by {}, overhead included.",
                            fmt_dur(overlap)
                        ),
                    )
                })
            })
            .collect()
    }

    fn parse(input: &ParseInput) -> Vec<Reading> {
        // A typed time is the core's reading as it stands.
        if input.core.planned.is_some() {
            return Vec::new();
        }
        let date = input.core.date;
        let bedtime = bedtime_on(&input.settings, date);
        // A length typed with the command (`/sleep 6h`) replaces the target.
        let typed = typed_duration(&input.text).filter(|minutes| *minutes > 0);
        let length = typed.unwrap_or_else(|| target(&input.settings));
        // A typed length is not "the target": say so only for the setting's value.
        let summary = if typed.is_some() {
            format!("Bedtime {}, {}", fmt_time(bedtime), fmt_dur(length))
        } else {
            bedtime_summary(bedtime, length)
        };
        vec![Reading {
            score: BEDTIME_READING_SCORE,
            type_id: NIGHT_TYPE_ID.to_owned(),
            title: title_of(&input.core.words),
            date,
            planned: Some(night_span(bedtime, length)),
            plan: Vec::new(),
            summary,
        }]
    }

    fn summarize(ctx: &Context, view: &View) -> Vec<Stat> {
        let logged: Vec<Minutes> = nights(ctx)
            .filter(|night| view.contains(night.date))
            .filter_map(|night| night.actual.map(|span| span.duration()))
            .collect();
        let target = fmt_dur(target(&ctx.settings));
        let value = match mean_rounded(&logged) {
            Some(average) => format!("{} / {target}", fmt_dur(average)),
            None => format!("— / {target}"),
        };
        // The prototype's label for the current week; other ranges say which.
        let label = if view.kind == ViewKind::Week && view.contains(ctx.today) {
            STAT_LABEL.to_owned()
        } else {
            format!("{STAT_LABEL}, {}", view.phrase(ctx.today))
        };
        vec![Stat::new(label, value)]
    }
}

/// The span of a night that starts at `bedtime` and lasts `length` minutes,
/// shortened so it ends by [`MAX_END_MIN`] (the end of the next day) like any
/// planned span: a bedtime after midnight with a very long target would
/// otherwise make the host refuse the whole plan.
fn night_span(bedtime: Minutes, length: Minutes) -> Span {
    Span::from_duration(
        bedtime,
        length.min(MAX_END_MIN.saturating_sub(bedtime)).max(0),
    )
}

/// The one-line description of a night at `bedtime` that lasts `target`
/// minutes, for proposals and for the quick-add reading.
fn bedtime_summary(bedtime: Minutes, target: Minutes) -> String {
    format!("Bedtime {}, {} target", fmt_time(bedtime), fmt_dur(target))
}

/// The title of a night typed as `/sleep <words>`: the words with the first
/// letter capitalised, or the plugin's name when there are none.
fn title_of(words: &[String]) -> String {
    let text = words.join(" ");
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => NAME.to_owned(),
    }
}

// Settings

/// A duration setting in whole minutes, if it is set.
fn minutes_setting(settings: &[Field], key: &str) -> Option<Minutes> {
    settings.iter().find_map(|field| match field.value {
        FieldValue::Duration(seconds) if field.key == key => Minutes::try_from(seconds / 60).ok(),
        _ => None,
    })
}

/// A time-of-day setting in minutes since midnight, if it is set.
fn time_setting(settings: &[Field], key: &str) -> Option<Minutes> {
    settings.iter().find_map(|field| match field.value {
        FieldValue::Time(minutes) if field.key == key => Some(minutes),
        _ => None,
    })
}

/// The target night length in minutes, the default if unset or zero.
fn target(settings: &[Field]) -> Minutes {
    minutes_setting(settings, TARGET)
        .filter(|minutes| *minutes > 0)
        .unwrap_or(DEFAULT_TARGET)
}

/// The bedtime of the night starting on `date`, in minutes since midnight
/// (past 1440 for a bedtime after midnight).
fn bedtime_on(settings: &[Field], date: Date) -> Minutes {
    let weekend = matches!(date.weekday(), Weekday::Fri | Weekday::Sat);
    let weekend_bedtime = if weekend {
        time_setting(settings, WEEKEND_BEDTIME)
    } else {
        None
    };
    let bedtime = weekend_bedtime
        .or_else(|| time_setting(settings, BEDTIME))
        .unwrap_or(DEFAULT_BEDTIME);
    // A bedtime in the morning is the one after midnight at the end of the
    // night's date: 00:30 is 1470, not 30.
    night_clock(bedtime)
}

// Nights

/// The nights in the context: the real ones and the standing proposals the
/// host adds for the requested type, which are items like any other.
fn nights(ctx: &Context) -> impl Iterator<Item = &Item> {
    ctx.items
        .iter()
        .filter(|item| item.type_id == NIGHT_TYPE_ID)
}

/// Whether one of `nights` covers the night planned as `planned` in the frame
/// of `date`: it overlaps it, whichever date it is filed under (a night dated
/// the 13th that starts at 00:30 is the night of the 12th).
fn is_covered(planned: Span, date: Date, nights: &[&Item]) -> bool {
    nights
        .iter()
        .any(|night| planned.overlaps(&night.planned_in_frame_of(date)))
}

/// How many minutes of `item` (its `occupied` span) lie in the sleep of
/// `nights`: the planned span of a night, or the logged one once it has an
/// actual (a night that ran late still blocks the morning, one that started
/// late no longer blocks the evening).
fn overlap_with_nights(item: &Item, nights: &[&Item]) -> Minutes {
    // Merged, so that nights overlapping each other (a real one and a
    // proposal for the same night) are not counted twice.
    let spans = merge_spans(
        nights
            .iter()
            .map(|night| night.actual_or_planned_in_frame_of(item.date)),
    );
    spans
        .iter()
        .map(|span| item.occupied.overlap(span))
        .fold(0, Minutes::saturating_add)
}

// Statistics

/// The mean of `minutes` rounded to the nearest minute (halves up), or `None`
/// if there are none.
fn mean_rounded(minutes: &[Minutes]) -> Option<Minutes> {
    if minutes.is_empty() {
        return None;
    }
    let total: i64 = minutes.iter().map(|m| i64::from(*m)).sum();
    let count = minutes.len() as i64;
    // The mean of `Minutes` values fits in `Minutes`.
    Some(((total * 2 + count) / (count * 2)) as Minutes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sleep_hooks_match_the_methods_it_implements() {
        diurna_sdk::testing::assert_hooks_match::<Sleep>();
    }

    // Builders. The calendar is October 2026: Mon 12th is the default today.

    fn day(d: u8) -> Date {
        Date::new(2026, 10, d).unwrap()
    }

    fn ctx(today: u8, horizon: u8, items: Vec<Item>, settings: Vec<Field>) -> Context {
        Context::new(day(today), 600, day(horizon), items, settings)
    }

    /// The view passed to `summarize`: the week of Monday the 12th.
    fn view() -> View {
        View::week_of(day(12))
    }

    fn duration(key: &str, minutes: u32) -> Field {
        Field::new(key, FieldValue::Duration(minutes * 60))
    }

    fn time(key: &str, minutes: i32) -> Field {
        Field::new(key, FieldValue::Time(minutes))
    }

    /// A real night dated `d` with the given planned span.
    fn night(id: &str, d: u8, start: i32, end: i32) -> Item {
        Item::new(id, NIGHT_TYPE_ID, NAME, day(d), Span::new(start, end))
    }

    fn event(id: &str, d: u8, start: i32, end: i32) -> Item {
        Item::new(id, "core/event", "Thing", day(d), Span::new(start, end))
    }

    fn logged(mut item: Item, start: i32, end: i32) -> Item {
        item.actual = Some(Span::new(start, end));
        item
    }

    /// `item` with its `occupied` span set (a commute around an event, say).
    fn occupying(mut item: Item, start: i32, end: i32) -> Item {
        item.occupied = Span::new(start, end);
        item
    }

    // Hook runners.

    /// The proposals of `plan` with today the `today`th, no settings.
    fn plan_with(today: u8, horizon: u8, items: Vec<Item>) -> Vec<Proposal> {
        Sleep::plan(&ctx(today, horizon, items, vec![])).unwrap()
    }

    /// The proposals of `plan` for Monday 12th with the given settings.
    fn plan_on_monday(settings: Vec<Field>) -> Vec<Proposal> {
        Sleep::plan(&ctx(12, 12, vec![], settings)).unwrap()
    }

    fn keys(proposals: Vec<Proposal>) -> Vec<String> {
        proposals.into_iter().map(|p| p.key).collect()
    }

    /// The warnings of `check` with today the `today`th and a horizon of
    /// the 14th.
    fn check_with(today: u8, items: Vec<Item>) -> Vec<Warning> {
        Sleep::check(&ctx(today, 14, items, vec![]))
    }

    /// The message of the one warning in `warnings`.
    fn only_message(warnings: &[Warning]) -> &str {
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        &warnings[0].message
    }

    // Manifest

    #[test]
    fn sleep_manifest_validates() {
        let info = Sleep::manifest();
        assert_eq!(info.validate(), Ok(()));
        assert_eq!(info.id, "core-sleep");
        assert_eq!(info.name, "Sleep");
        assert_eq!(info.item_types.len(), 1);
        let night = &info.item_types[0];
        assert_eq!(night.id, "core-sleep/night");
        assert_eq!(night.label, "Sleep");
        assert_eq!(night.color, "#5A48C4");
        assert_eq!(night.layer, Layer::Background);
        assert_eq!(night.default_minutes, 480);
        let fields: Vec<_> = night.fields.iter().map(|f| (&f.key[..], f.phase)).collect();
        assert_eq!(
            fields,
            [("quality", Phase::Actual), ("wakeups", Phase::Actual)]
        );
        assert_eq!(night.fields[0].kind, Kind::choice(["poor", "ok", "good"]));
        assert_eq!(
            night.fields[1].kind,
            Kind::Number(Kind::number().min(0.0).step(1.0))
        );
        let settings: Vec<_> = info
            .settings
            .iter()
            .map(|f| (&f.key[..], &f.kind, f.default.as_ref()))
            .collect();
        assert_eq!(
            settings,
            [
                ("bedtime", &FieldKind::Time, Some(&FieldValue::Time(1380))),
                (
                    "target",
                    &FieldKind::from(Kind::duration().minutes().max(86_400)),
                    Some(&FieldValue::Duration(8 * 3600))
                ),
                ("weekend-bedtime", &FieldKind::Time, None)
            ]
        );
        assert_eq!(
            info.hooks,
            [Hook::Plan, Hook::Check, Hook::Summarize, Hook::Parse]
        );
        assert_eq!(
            info.history,
            HistoryRequest {
                ranges: vec![HistoryRange {
                    type_ids: vec!["core-sleep/night".into()],
                    days_back: 7,
                    days_ahead: 14
                }]
            }
        );
    }

    // Parser

    fn parse_input(planned: Option<Span>, words: &[&str], settings: Vec<Field>) -> ParseInput {
        ParseInput {
            text: "/sleep".into(),
            today: day(12),
            now: 600,
            selected: day(12),
            core: CoreReading {
                date: day(13),
                planned,
                words: words.iter().map(|w| (*w).to_owned()).collect(),
            },
            settings,
        }
    }

    #[test]
    fn sleep_parse_uses_bedtime_when_no_time_typed() {
        // Tuesday the 13th: bedtime 22:30, a 7 h target.
        let settings = vec![time(BEDTIME, 22 * 60 + 30), duration(TARGET, 7 * 60)];
        let readings = Sleep::parse(&parse_input(None, &[], settings));
        assert_eq!(readings.len(), 1);
        let night = &readings[0];
        assert_eq!(night.type_id, "core-sleep/night");
        assert_eq!(night.title, "Sleep");
        assert_eq!(night.date, day(13));
        assert_eq!(night.planned, Some(Span::new(1350, 1350 + 420)));
        assert!(night.score > 0.5, "above the core's reading");
        assert_eq!(night.summary, "Bedtime 10:30pm, 7h target");

        // The weekend bedtime applies on a Friday night, and a bedtime after
        // midnight is in the next day's frame; the words become the title.
        let mut friday = parse_input(
            None,
            &["late", "one"],
            vec![time(BEDTIME, 23 * 60), time(WEEKEND_BEDTIME, 30)],
        );
        friday.core.date = Date::new(2026, 10, 16).unwrap();
        let readings = Sleep::parse(&friday);
        assert_eq!(readings[0].title, "Late one");
        assert_eq!(readings[0].planned, Some(Span::new(1470, 1470 + 480)));

        // Without settings the declared defaults are the plugin's own: 23:00, 8 h.
        let readings = Sleep::parse(&parse_input(None, &[], vec![]));
        assert_eq!(readings[0].planned, Some(Span::new(1380, 1860)));
    }

    #[test]
    fn sleep_parse_keeps_a_typed_length() {
        let mut input = parse_input(None, &["bad"], vec![time(BEDTIME, 22 * 60)]);
        input.text = "/sleep 6h30m bad".into();
        let readings = Sleep::parse(&input);
        assert_eq!(readings[0].planned, Some(Span::new(1320, 1320 + 390)));
        // The length was typed, so the summary does not call it the target.
        assert_eq!(readings[0].summary, "Bedtime 10pm, 6h 30m");
        // A zero length is no length.
        input.text = "/sleep 0m".into();
        assert_eq!(
            Sleep::parse(&input)[0].planned,
            Some(Span::new(1320, 1320 + 480))
        );
    }

    #[test]
    fn sleep_parse_summary_says_target_only_for_the_setting() {
        let mut input = parse_input(
            None,
            &[],
            vec![time(BEDTIME, 23 * 60), duration(TARGET, 7 * 60)],
        );
        // No length typed: the setting's value, called the target.
        input.text = "/sleep".into();
        assert_eq!(Sleep::parse(&input)[0].summary, "Bedtime 11pm, 7h target");
        // A typed length is just the length.
        input.text = "/sleep 6h".into();
        assert_eq!(Sleep::parse(&input)[0].summary, "Bedtime 11pm, 6h");
        // A zero length is no length, so the target stands.
        input.text = "/sleep 0m".into();
        assert_eq!(Sleep::parse(&input)[0].summary, "Bedtime 11pm, 7h target");
    }

    #[test]
    fn sleep_parse_adds_nothing_when_time_typed() {
        let typed = Some(Span::new(1410, 1860));
        assert!(Sleep::parse(&parse_input(typed, &[], vec![])).is_empty());
    }

    // Planner

    #[test]
    fn sleep_plan_proposes_a_standing_night_per_day_through_the_horizon() {
        // Last night (Sun 11th, still running this morning) and Mon 12th to
        // Thu 15th.
        let proposals = plan_with(12, 15, vec![]);
        let keys: Vec<_> = proposals.iter().map(|p| p.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "sleep:2026-10-11",
                "sleep:2026-10-12",
                "sleep:2026-10-13",
                "sleep:2026-10-14",
                "sleep:2026-10-15"
            ]
        );
        for (p, d) in proposals.iter().zip(11..) {
            assert_eq!(p.type_id, "core-sleep/night");
            assert_eq!(p.title, "Sleep");
            assert_eq!(p.date, day(d));
            assert_eq!(p.planned, Span::new(1380, 1860));
            assert_eq!(p.mode, Mode::Standing);
            assert!(p.plan.is_empty());
            assert_eq!(p.reason, "Bedtime 11pm, 8h target");
        }
    }

    #[test]
    fn sleep_plan_starts_with_last_night_and_ends_at_the_horizon() {
        assert_eq!(
            keys(plan_with(12, 12, vec![])),
            ["sleep:2026-10-11", "sleep:2026-10-12"]
        );
        // A horizon before today still proposes last night, which runs into
        // today, and nothing else.
        assert_eq!(keys(plan_with(12, 11, vec![])), ["sleep:2026-10-11"]);
        assert!(plan_with(12, 10, vec![]).is_empty());
    }

    #[test]
    fn sleep_plan_never_proposes_more_than_the_guard() {
        let mut c = ctx(12, 12, vec![], vec![]);
        c.horizon_end = Date::new(2036, 10, 12).unwrap();
        assert_eq!(Sleep::plan(&c).unwrap().len(), 366);
    }

    #[test]
    fn sleep_plan_uses_the_bedtime_and_target_settings() {
        let settings = vec![time(BEDTIME, 23 * 60 + 30), duration(TARGET, 7 * 60 + 30)];
        let p = &plan_on_monday(settings)[1];
        assert_eq!(p.planned, Span::new(1410, 1860));
        assert_eq!(p.reason, "Bedtime 11:30pm, 7h 30m target");
    }

    #[test]
    fn sleep_plan_weekend_bedtime_applies_to_friday_and_saturday_nights() {
        let settings = vec![time(BEDTIME, 23 * 60), time(WEEKEND_BEDTIME, 30)];
        // Wed 14th to Mon 19th: last night, then today (Thu) through Mon.
        let starts: Vec<_> = Sleep::plan(&ctx(15, 19, vec![], settings))
            .unwrap()
            .iter()
            .map(|p| p.planned.start)
            .collect();
        assert_eq!(starts, [1380, 1380, 1470, 1470, 1380, 1380]);
    }

    #[test]
    fn sleep_plan_without_weekend_bedtime_uses_bedtime_on_weekends() {
        let settings = vec![time(BEDTIME, 22 * 60)];
        // Thu 15th (last night), Fri 16th, Sat 17th.
        let starts: Vec<_> = Sleep::plan(&ctx(16, 17, vec![], settings))
            .unwrap()
            .iter()
            .map(|p| p.planned.start)
            .collect();
        assert_eq!(starts, [1320, 1320, 1320]);
    }

    #[test]
    fn sleep_plan_bedtimes_before_noon_are_after_midnight() {
        // 00:30 is half an hour after midnight at the end of the date, 00:00
        // is its midnight.
        let with_bedtime = |bedtime: i32| plan_on_monday(vec![time(BEDTIME, bedtime)]);
        assert_eq!(with_bedtime(30)[1].planned, Span::new(1470, 1950));
        assert_eq!(with_bedtime(30)[1].reason, "Bedtime 12:30am, 8h target");
        assert_eq!(with_bedtime(0)[1].planned, Span::new(1440, 1920));
        assert_eq!(
            with_bedtime(11 * 60 + 59)[1].planned.start,
            1440 + 11 * 60 + 59
        );
        // Noon and later are taken as they are.
        assert_eq!(with_bedtime(12 * 60)[1].planned.start, 720);
        // The same for the weekend bedtime (Sat 17th).
        let weekend = vec![time(WEEKEND_BEDTIME, 60)];
        let sat = Sleep::plan(&ctx(17, 17, vec![], weekend)).unwrap();
        assert_eq!(sat[1].planned.start, 1500);
    }

    #[test]
    fn sleep_plan_and_reading_never_pass_the_end_of_the_next_day() {
        // A bedtime of 01:00 (1500) with a 24 h target would end at 2940, which the
        // calendar cannot hold; the night is cut at 2880 instead of the plan being refused.
        let settings = vec![time(BEDTIME, 60), duration(TARGET, 24 * 60)];
        let planned = plan_on_monday(settings.clone())[1].planned;
        assert_eq!(planned, Span::new(1500, 2880));
        assert!(planned.is_plannable());
        let readings = Sleep::parse(&parse_input(None, &[], settings));
        assert_eq!(readings[0].planned, Some(Span::new(1500, 2880)));
        // Within the limit nothing is cut.
        let fits = plan_on_monday(vec![time(BEDTIME, 23 * 60), duration(TARGET, 24 * 60)]);
        assert_eq!(fits[1].planned, Span::new(1380, 2820));
    }

    #[test]
    fn sleep_plan_zero_target_falls_back_to_the_default() {
        let p = &plan_on_monday(vec![duration(TARGET, 0)])[1];
        assert_eq!(p.planned, Span::new(1380, 1860));
    }

    #[test]
    fn sleep_plan_skips_nights_that_already_have_a_real_item() {
        let mut moved = night("n2", 13, 1400, 1800);
        moved.source = Some("sleep:2026-10-13".into());
        let items = vec![
            night("n1", 12, 1380, 1860),
            moved,
            // Other types on the 14th do not count.
            event("e1", 14, 600, 660),
        ];
        assert_eq!(
            keys(plan_with(12, 15, items)),
            ["sleep:2026-10-11", "sleep:2026-10-14", "sleep:2026-10-15"]
        );
    }

    #[test]
    fn sleep_plan_skips_last_night_when_a_real_night_covers_it() {
        // Logged last night, dated the 11th.
        let items = vec![night("n", 11, 1380, 1860)];
        assert_eq!(
            keys(plan_with(12, 13, items)),
            ["sleep:2026-10-12", "sleep:2026-10-13"]
        );
    }

    #[test]
    fn sleep_plan_a_real_night_covers_the_date_its_span_overlaps() {
        // A night dated the 13th that starts at 00:30 is the night of the
        // 12th: it covers that date's 23:00 proposal, not the 13th's.
        let items = vec![night("n", 13, 30, 510)];
        assert_eq!(
            keys(plan_with(12, 14, items)),
            ["sleep:2026-10-11", "sleep:2026-10-13", "sleep:2026-10-14"]
        );
    }

    #[test]
    fn sleep_plan_a_real_night_elsewhere_in_the_day_covers_nothing() {
        // A night dated the 12th that was moved to the afternoon does not
        // overlap the 23:00 proposal of the 12th; the date still gets its
        // proposal.
        let items = vec![night("nap", 12, 780, 840)];
        assert_eq!(
            keys(plan_with(12, 12, items)),
            ["sleep:2026-10-11", "sleep:2026-10-12"]
        );
    }

    // Rule

    #[test]
    fn sleep_check_uses_the_logged_span_of_a_night_that_has_an_actual() {
        // Planned 23:00 to 08:00, logged 02:00 to 10:00 on the 13th.
        let late = logged(night("n", 12, 1380, 1920), 1560, 2040);
        let items = vec![
            late.clone(),
            // 08:00-09:00 on the 13th: after the plan, inside the real sleep.
            event("morning", 13, 480, 540),
            // 23:30-00:30 on the 12th: inside the plan, before the real sleep.
            event("evening", 12, 1410, 1470),
            // 10:00 on the 13th is clear.
            event("clear", 13, 600, 660),
        ];
        let warnings = check_with(12, items);
        let got: Vec<_> = warnings
            .iter()
            .map(|w| (w.item_id().unwrap_or_default(), &w.message[..]))
            .collect();
        assert_eq!(
            got,
            [(
                "morning",
                "Cuts into planned sleep by 1h, overhead included."
            )]
        );
        // The plan alone would have said the opposite.
        let unlogged = vec![night("n", 12, 1380, 1920), event("morning", 13, 480, 540)];
        assert!(check_with(12, unlogged).is_empty());
    }

    #[test]
    fn sleep_check_flags_an_event_over_the_night() {
        let items = vec![night("n", 12, 1380, 1860), event("e", 12, 1400, 1425)];
        assert_eq!(
            check_with(12, items),
            [Warning::item(
                "e",
                Severity::Conflict,
                "Cuts into planned sleep by 25m, overhead included."
            )]
        );
    }

    #[test]
    fn sleep_check_aligns_the_date_frames_across_midnight() {
        // The night of the 12th ends at 07:00 on the 13th (1860 - 1440 = 420).
        let items = vec![
            night("n", 12, 1380, 1860),
            event("morning", 13, 300, 360),
            event("later", 13, 400, 480),
            event("clear", 13, 420, 480),
            // And the other way round: an event past midnight on its own date.
            event("late", 11, 1400, 1500),
        ];
        let warnings = check_with(11, items);
        let got: Vec<_> = warnings
            .iter()
            .map(|w| (w.item_id().unwrap_or_default(), &w.message[..]))
            .collect();
        assert_eq!(
            got,
            [
                (
                    "morning",
                    "Cuts into planned sleep by 1h, overhead included."
                ),
                (
                    "later",
                    "Cuts into planned sleep by 20m, overhead included."
                ),
            ]
        );
    }

    #[test]
    fn sleep_check_uses_the_occupied_span_overhead_included() {
        // Planned 07:30-08:30 on the 13th does not touch the night, but a
        // 45 minute commute before it, occupying from 06:45, does.
        let commute = occupying(event("e", 13, 450, 510), 405, 510);
        let got = check_with(12, vec![night("n", 12, 1380, 1860), commute]);
        assert_eq!(
            only_message(&got),
            "Cuts into planned sleep by 15m, overhead included."
        );
    }

    #[test]
    fn sleep_check_adds_up_overlaps_with_several_nights() {
        // A long item from the 12th evening to the 14th morning.
        let long = occupying(event("long", 12, 1400, 1500), 1400, 1440 + 1440 + 400);
        let items = vec![
            night("n12", 12, 1380, 1860),
            night("n13", 13, 1380, 1860),
            night("n14", 14, 1380, 1860),
            long,
        ];
        // 1400..1860 (460) on the first night and 2820..3280 (460) on the
        // second; the item ends at 3280, before the third night starts at
        // 2880 + 1380.
        assert_eq!(
            only_message(&check_with(12, items)),
            "Cuts into planned sleep by 15h 20m, overhead included."
        );
    }

    #[test]
    fn sleep_check_ignores_nights_and_items_clear_of_them() {
        let items = vec![
            night("n1", 12, 1380, 1860),
            night("n2", 12, 1400, 1800),
            event("noon", 12, 720, 780),
            event("evening", 12, 1320, 1380),
            event("far", 20, 1400, 1500),
        ];
        assert!(check_with(12, items).is_empty());
    }

    #[test]
    fn sleep_check_counts_overlapping_nights_once() {
        // A real night and a proposal for the same night (as can briefly be
        // the case); the event's 25 minutes are counted once.
        let items = vec![
            night("real", 12, 1400, 1860),
            night("proposal:core-sleep:sleep:2026-10-12", 12, 1380, 1860),
            event("e", 12, 1400, 1425),
        ];
        assert_eq!(
            only_message(&check_with(12, items)),
            "Cuts into planned sleep by 25m, overhead included."
        );
    }

    #[test]
    fn sleep_check_without_nights_has_no_warnings() {
        let items = vec![event("late", 12, 1400, 1500)];
        assert!(check_with(12, items).is_empty());
    }

    #[test]
    fn sleep_check_judges_items_of_every_plugin() {
        let mut run = event("run", 13, 330, 390);
        run.type_id = "running/run".into();
        let got = check_with(12, vec![night("n", 12, 1380, 1860), run]);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].item_id(), Some("run"));
    }

    #[test]
    fn sleep_check_formats_hours_and_minutes() {
        let items = vec![night("n", 12, 1380, 1860), event("e", 12, 1290, 1450)];
        assert_eq!(
            only_message(&check_with(12, items)),
            "Cuts into planned sleep by 1h 10m, overhead included."
        );
    }

    // Stat

    #[test]
    fn sleep_summarize_averages_the_logged_nights_of_this_week() {
        // Week of Mon 12th. 7h 10m and 6h 45m logged: mean 6h 57.5m, rounds
        // to 6h 58m. The unlogged night, the night of the 11th (last week) and
        // events do not count.
        let items = vec![
            logged(night("a", 12, 1380, 1860), 1380, 1810),
            logged(night("b", 13, 1380, 1860), 1380, 1785),
            night("c", 14, 1380, 1860),
            logged(night("old", 11, 1380, 1860), 1380, 1500),
            logged(event("e", 13, 600, 700), 600, 700),
        ];
        let settings = vec![duration(TARGET, 7 * 60 + 30)];
        assert_eq!(
            Sleep::summarize(&ctx(13, 20, items, settings), &view()),
            [Stat::new("Sleep, avg", "6h 58m / 7h 30m")]
        );
    }

    #[test]
    fn sleep_stats_follow_view() {
        let items = vec![
            logged(night("a", 12, 1380, 1860), 1380, 1800),
            logged(night("b", 19, 1380, 1860), 1380, 1740),
        ];
        let c = ctx(13, 20, items, vec![]);
        let line = |view: &View| Sleep::summarize(&c, view).remove(0).value;
        let label = |view: &View| Sleep::summarize(&c, view).remove(0).label;
        assert_eq!(line(&view()), "7h / 8h");
        assert_eq!(line(&View::week_of(day(19))), "6h / 8h");
        // The prototype's label for the current week; any other range says
        // which it is.
        assert_eq!(label(&view()), "Sleep, avg");
        assert_eq!(
            label(&View::week_of(day(19))),
            "Sleep, avg, in the week of 19 Oct"
        );
        let both = View {
            kind: ViewKind::Month,
            start: day(1),
            end: day(31),
        };
        assert_eq!(line(&both), "6h 30m / 8h");
        let day_view = View {
            kind: ViewKind::Day,
            start: day(19),
            end: day(19),
        };
        assert_eq!(line(&day_view), "6h / 8h");
        assert_eq!(label(&day_view), "Sleep, avg, on Mon 19 Oct");
        assert_eq!(label(&both), "Sleep, avg, this month");
        let today_view = View {
            kind: ViewKind::Day,
            start: day(13),
            end: day(13),
        };
        assert_eq!(label(&today_view), "Sleep, avg, today");
    }

    // A night logged after midnight is filed under the date it starts on (D52).
    // The three tests below pin behaviour that already held (the filing itself
    // is the app's, see `api/nights.rs`); they guard it against regressions.

    #[test]
    fn sleep_night_filed_after_midnight_covers_only_its_own_date() {
        // Dated the 12th, 02:00 to 10:00 on the 13th: it is the night of the
        // 12th, so the 12th gets no proposal and the 13th keeps its own.
        let items = vec![night("n", 12, 1560, 2040)];
        assert_eq!(
            keys(plan_with(13, 14, items)),
            ["sleep:2026-10-13", "sleep:2026-10-14"]
        );
    }

    #[test]
    fn sleep_check_counts_a_night_filed_after_midnight_once() {
        // The real night (02:00 to 10:00 on the 13th) and the proposal of the
        // same night overlap each other; an event at 03:00 on the 13th cuts
        // into them once.
        let items = vec![
            night("real", 12, 1560, 2040),
            night("proposal:core-sleep:sleep:2026-10-12", 12, 1380, 1860),
            event("e", 13, 180, 240),
        ];
        assert_eq!(
            only_message(&check_with(13, items)),
            "Cuts into planned sleep by 1h, overhead included."
        );
    }

    #[test]
    fn sleep_stats_count_a_night_filed_after_midnight_once_under_its_start_date() {
        let items = vec![logged(night("n", 12, 1560, 2040), 1560, 2040)];
        let c = ctx(13, 20, items, vec![]);
        let line = |view: &View| Sleep::summarize(&c, view).remove(0).value;
        // The week holds the night once.
        assert_eq!(line(&view()), "8h / 8h");
        // Its start date is the 12th: a day view of the 13th does not count it.
        let on = |d: u8| View {
            kind: ViewKind::Day,
            start: day(d),
            end: day(d),
        };
        assert_eq!(line(&on(12)), "8h / 8h");
        assert_eq!(line(&on(13)), "— / 8h");
    }

    #[test]
    fn sleep_summarize_with_nothing_logged_shows_a_dash_and_the_target() {
        let items = vec![night("a", 12, 1380, 1860)];
        assert_eq!(
            Sleep::summarize(&ctx(12, 20, items, vec![]), &view()),
            [Stat::new("Sleep, avg", "— / 8h")]
        );
        assert_eq!(
            Sleep::summarize(&ctx(12, 20, vec![], vec![duration(TARGET, 450)]), &view()),
            [Stat::new("Sleep, avg", "— / 7h 30m")]
        );
    }

    #[test]
    fn sdk_night_helper_matches_sleep_filing() {
        // Whatever bedtime the plugin plans, the SDK reads it back as the bedtime
        // of the night's date, both for the night filed under its start date and
        // for one that starts after midnight and is filed under the next date
        // (D26, D52).
        for bedtime in [0, 30, 11 * 60 + 59, 12 * 60, 22 * 60 + 30, 23 * 60] {
            let settings = vec![time(BEDTIME, bedtime), time(WEEKEND_BEDTIME, bedtime)];
            let c = ctx(14, 16, vec![], settings);
            for proposal in Sleep::plan(&c).unwrap() {
                let start = proposal.planned.start;
                let mut filings = vec![night("n", 1, start, start + 480)];
                filings[0].date = proposal.date;
                if start >= MINUTES_PER_DAY {
                    // The core files a start after midnight under the next date.
                    let mut filed = night("m", 1, start - MINUTES_PER_DAY, start - 960);
                    filed.date = proposal.date.add_days(1).unwrap();
                    filings.push(filed);
                }
                for item in filings {
                    let c = ctx(14, 16, vec![item.clone()], vec![]);
                    assert_eq!(
                        c.bedtime_on(NIGHT_TYPE_ID, proposal.date),
                        Some(start),
                        "{bedtime}: {item:?}"
                    );
                }
            }
        }
    }

    // Helpers

    #[test]
    fn sleep_mean_rounds_to_the_nearest_minute_halves_up() {
        assert_eq!(mean_rounded(&[]), None);
        assert_eq!(mean_rounded(&[450]), Some(450));
        assert_eq!(mean_rounded(&[430, 405]), Some(418));
        assert_eq!(mean_rounded(&[1, 2]), Some(2));
        assert_eq!(mean_rounded(&[1, 1, 2]), Some(1));
    }
}
