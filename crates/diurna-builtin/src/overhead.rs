//! The built-in plugin `core-overhead` ("Overhead"): the steps around an item
//! that are not the item itself, such as packing a bag and commuting before
//! the gym and showering and commuting after it.
//!
//! It is written against the same contract as any third-party plugin (see
//! "Overhead (`core-overhead`)" in `docs/plugin-architecture.md`) and
//! reproduces the prototype's `pre` and `post` arrays. Read it top-down as an
//! example of an extension: constants, the manifest ([`Overhead::describe`]),
//! its hooks ([`Overhead::timing`], [`Plugin::validate`]),
//! then the presets helpers.
//!
//! # What it provides
//!
//! - **Extension** `core-overhead/steps` ([`STEPS_ID`]), applying to every
//!   item type (`*`), with the plan-phase fields [`BEFORE`] ("Before") and
//!   [`AFTER`] ("After"), both of kind `segments`. The host stores the values
//!   under this plugin's namespace and shows them in the item form.
//! - **Timing.** One [`Attachment`] per segment, labelled with the segment's
//!   label. The segments of `before` are chained backwards from the planned
//!   start, so the first one listed starts earliest and the last one listed
//!   ends where the item starts (the prototype lists them in chronological
//!   order). The segments of `after` are chained forwards from the planned
//!   end, the first one listed starting where the item ends. The host turns
//!   the attachments into the item's `occupied` span (the hull of plan and
//!   attachments) and the frontend draws them striped.
//!   - The spans are in the frame of the item's own date, so they can be
//!     negative (a commute before an item at 00:10) or run past 1440.
//!   - A segment of 0 minutes would be an empty span, which the host ignores
//!     anyway; it is skipped here, so it does not appear as an attachment.
//!   - The host rejects all of an extension's attachments for an item if one
//!     lies outside [`SPAN_MIN`](diurna_sdk::SPAN_MIN)..=[`SPAN_MAX`](diurna_sdk::SPAN_MAX)
//!     (two days before to three days after the item's midnight), so each
//!     chain stops at the first segment that would leave that window and the
//!     rest are dropped. At most [`MAX_SEGMENTS`] segments per side are read
//!     (the ones nearest the item for `before`). An item itself outside the
//!     window gets nothing. Item forms keep segments to a day each
//!     ([`MAX_SEGMENT_MINUTES`](diurna_sdk::MAX_SEGMENT_MINUTES)).
//!   - A label longer than the host's string limit
//!     ([`MAX_FIELD_STRING_BYTES`]) is cut at a character boundary, since the
//!     host would reject the attachments of that item (and with them the
//!     whole batch) otherwise.
//!   - An item with no `core-overhead` data, or an unknown extension id,
//!     gets no attachments.
//! - **Setting** `presets` ([`PRESETS`]): named chains of segments to apply to
//!   an item or to save from one (the prototype's `state.presets`). It is a
//!   `rows` setting with the columns `name` (text, required, unique),
//!   `before` and `after` (segments); [`presets_of`], [`presets_from_rows`]
//!   and [`presets_to_rows`] read and write it, and the app uses them to apply
//!   and save presets. The plugin itself never reads the setting: `timing`
//!   only needs the item's own segments.
//! - **Validation.** The [`Plugin::validate`] hook refuses a preset without a
//!   name, a name with spaces around it, the name `todos` (quick-add's
//!   `+todos` opens a block for todos, so it cannot also select a preset), and
//!   two names that differ only in case (D38): the preset bar and `+name`
//!   in quick-add match names without regard to case. The host's own row
//!   checks (required `name`, exact duplicates, segment limits) run first.
//! # Examples
//!
//! ```
//! use diurna_builtin::overhead::Overhead;
//! use diurna_sdk::prelude::*;
//!
//! let day = Date::new(2026, 10, 12)?;
//! let mut gym = Item::new("gym", "core/event", "Gym", day, Span::new(1080, 1140));
//! gym.data.push(PluginData {
//!     plugin: "core-overhead".into(),
//!     plan: vec![
//!         Field::new("before", FieldValue::Segments(vec![Segment::new("Commute", 20)])),
//!         Field::new("after", FieldValue::Segments(vec![Segment::new("Shower", 20)])),
//!     ],
//!     actual: vec![],
//! });
//! let attached = Overhead::timing("core-overhead/steps", &gym, &[]);
//! assert_eq!(
//!     attached,
//!     [
//!         Attachment::new("Commute", Span::new(1060, 1080)),
//!         Attachment::new("Shower", Span::new(1140, 1160)),
//!     ]
//! );
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use std::collections::HashSet;

use diurna_core::quick;
use diurna_sdk::prelude::*;
use diurna_sdk::{in_span_window, MAX_FIELD_STRING_BYTES, MAX_SEGMENTS};

/// Id of the plugin.
pub const PLUGIN_ID: &str = "core-overhead";

/// Full id of the extension.
pub const STEPS_ID: &str = "core-overhead/steps";

/// Plan field: the segments before the item.
pub const BEFORE: &str = "before";
/// Plan field: the segments after the item.
pub const AFTER: &str = "after";

/// Setting: the presets, a rows value described in the [module docs](self).
pub const PRESETS: &str = "presets";
/// Column of [`PRESETS`]: the name of a preset.
pub const PRESET_NAME: &str = "name";

/// Name of the plugin.
const NAME: &str = "Overhead";

/// The overhead plugin, see the [module docs](self).
pub struct Overhead;

impl Plugin for Overhead {
    const HOOKS: &'static [Hook] = &[Hook::Timing, Hook::Validate];

    fn describe() -> Info {
        Info::new(PLUGIN_ID, NAME, env!("CARGO_PKG_VERSION"))
            .extension(
                ExtensionDef::new("steps")
                    .applies_to([diurna_sdk::ALL_TYPES])
                    .field_def(FieldDef::new(BEFORE, Kind::segments(), Phase::Plan).label("Before"))
                    .field_def(FieldDef::new(AFTER, Kind::segments(), Phase::Plan).label("After")),
            )
            .setting(presets_def())
    }

    fn timing(extension_id: &str, item: &Item, _: &[Field]) -> Vec<Attachment> {
        if extension_id != STEPS_ID {
            return Vec::new();
        }
        let mut attachments = attachments_before(item);
        attachments.extend(attachments_after(item));
        attachments
    }

    fn validate(owner: &Owner, field: &Field) -> Vec<Problem> {
        match (owner, &field.value) {
            (Owner::Setting, FieldValue::Rows(rows)) if field.key == PRESETS => {
                preset_name_problems(rows)
            }
            _ => Vec::new(),
        }
    }
}

/// The attachments for the item's `before` segments: chained backwards from
/// the planned start, the segment nearest the item first, then put back in
/// chronological order. Stops at the first segment that would leave the
/// window the host accepts.
fn attachments_before(item: &Item) -> Vec<Attachment> {
    let mut attachments = Vec::new();
    let mut cursor = item.planned.start;
    for segment in segments_of(item, BEFORE).iter().rev().take(MAX_SEGMENTS) {
        let span = Span::new(cursor.saturating_sub(to_minutes(segment)), cursor);
        if !in_span_window(&span) {
            break;
        }
        if span.start < span.end {
            attachments.push(Attachment::new(clip_label(&segment.label), span));
        }
        cursor = span.start;
    }
    attachments.reverse();
    attachments
}

/// The attachments for the item's `after` segments: chained forwards from the
/// planned end. Stops at the first segment that would leave the window the
/// host accepts.
fn attachments_after(item: &Item) -> Vec<Attachment> {
    let mut attachments = Vec::new();
    let mut cursor = item.planned.end;
    for segment in segments_of(item, AFTER).iter().take(MAX_SEGMENTS) {
        let span = Span::new(cursor, cursor.saturating_add(to_minutes(segment)));
        if !in_span_window(&span) {
            break;
        }
        if span.start < span.end {
            attachments.push(Attachment::new(clip_label(&segment.label), span));
        }
        cursor = span.end;
    }
    attachments
}

/// The label cut to at most [`MAX_FIELD_STRING_BYTES`] bytes, at a character
/// boundary. Stored labels are checked on entry, but a value written by a
/// path that skips the check must not make the host reject the attachments.
fn clip_label(label: &str) -> &str {
    &label[..label.floor_char_boundary(MAX_FIELD_STRING_BYTES)]
}

/// The length of `segment` in minutes, clamped to what [`Minutes`] holds.
fn to_minutes(segment: &Segment) -> Minutes {
    Minutes::try_from(segment.minutes).unwrap_or(Minutes::MAX)
}

/// The segments in the plan field `key` of the item's `core-overhead` data;
/// none if there is no such field or it holds something else.
fn segments_of<'a>(item: &'a Item, key: &str) -> &'a [Segment] {
    item.data
        .iter()
        .filter(|data| data.plugin == PLUGIN_ID)
        .flat_map(|data| &data.plan)
        .find_map(|field| match &field.value {
            FieldValue::Segments(segments) if field.key == key => Some(segments.as_slice()),
            _ => None,
        })
        .unwrap_or_default()
}

// Presets

/// The declaration of the [`PRESETS`] setting.
fn presets_def() -> FieldDef {
    FieldDef::setting(
        PRESETS,
        Kind::rows()
            .column(
                ColumnDef::new(PRESET_NAME, CellKind::text())
                    .required()
                    .help("Type +name in quick add to use it. Names are not case-sensitive."),
            )
            .column(ColumnDef::new(BEFORE, CellKind::Segments).label("Before"))
            .column(ColumnDef::new(AFTER, CellKind::Segments).label("After"))
            .unique([PRESET_NAME]),
    )
    .help("Named chains of steps to apply to an item.")
}

/// A named chain of overhead segments, the prototype's preset: "gym" is
/// "Pack bag, Commute" before and "Shower, Commute" after.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preset {
    /// Name shown in the preset menu; presets are told apart by it.
    pub name: String,
    /// Segments before the item, in chronological order.
    pub before: Vec<Segment>,
    /// Segments after the item, in chronological order.
    pub after: Vec<Segment>,
}

impl Preset {
    /// Builds a preset.
    pub fn new(name: impl Into<String>, before: Vec<Segment>, after: Vec<Segment>) -> Self {
        Preset {
            name: name.into(),
            before,
            after,
        }
    }
}

/// The key two names are compared by: trimmed, without regard to case.
fn name_key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// Adds `preset` to `presets`, or if one of them has the same name according
/// to `same_name`, replaces it: the last one wins, in the place of the first,
/// like saving a preset under an existing name in the prototype.
fn insert_last_wins(
    presets: &mut Vec<Preset>,
    preset: Preset,
    same_name: impl Fn(&str, &str) -> bool,
) {
    match presets
        .iter_mut()
        .find(|existing| same_name(&existing.name, &preset.name))
    {
        Some(existing) => *existing = preset,
        None => presets.push(preset),
    }
}

/// The segments in the cell `key` of `row`; none if it is empty or holds
/// something else.
fn row_segments(row: &Row, key: &str) -> Vec<Segment> {
    match row.get(key) {
        Some(CellValue::Segments(segments)) => segments.clone(),
        _ => Vec::new(),
    }
}

/// Reads the rows of the `presets` setting. Lenient, for reading what is
/// stored: a row without a (non-blank) name is skipped, a cell of the wrong
/// kind is empty, and when two rows have the same name the last wins, in the
/// place of the first.
///
/// # Examples
///
/// ```
/// use diurna_builtin::overhead::{presets_from_rows, presets_to_rows, Preset};
/// use diurna_sdk::Segment;
///
/// let presets = vec![Preset::new("walk", vec![Segment::new("Walk", 15)], vec![])];
/// assert_eq!(presets_from_rows(&presets_to_rows(&presets)), presets);
/// ```
pub fn presets_from_rows(rows: &[Row]) -> Vec<Preset> {
    let mut unique: Vec<Preset> = Vec::with_capacity(rows.len());
    for row in rows {
        let Some(CellValue::Text(name)) = row.get(PRESET_NAME) else {
            continue;
        };
        if name.trim().is_empty() {
            continue;
        }
        let preset = Preset::new(
            name.clone(),
            row_segments(row, BEFORE),
            row_segments(row, AFTER),
        );
        insert_last_wins(&mut unique, preset, |a, b| a == b);
    }
    unique
}

/// Writes `presets` as the rows of the `presets` setting, cells in column
/// order and empty segment lists left out. The inverse of
/// [`presets_from_rows`]; not checked against the setting's limits.
pub fn presets_to_rows(presets: &[Preset]) -> Vec<Row> {
    presets
        .iter()
        .map(|preset| {
            let mut row = Row::new().cell(PRESET_NAME, CellValue::Text(preset.name.clone()));
            for (key, segments) in [(BEFORE, &preset.before), (AFTER, &preset.after)] {
                if !segments.is_empty() {
                    row = row.cell(key, CellValue::Segments(segments.clone()));
                }
            }
            row
        })
        .collect()
}

/// The presets in a stored value of the `presets` setting: its rows. Any
/// other value is no presets.
///
/// # Examples
///
/// ```
/// use diurna_builtin::overhead::{presets_of, presets_to_rows, Preset};
/// use diurna_sdk::FieldValue;
///
/// let stored = FieldValue::Rows(presets_to_rows(&[Preset::new("gym", vec![], vec![])]));
/// assert_eq!(presets_of(&stored)[0].name, "gym");
/// assert!(presets_of(&FieldValue::Number(1.0)).is_empty());
/// ```
pub fn presets_of(value: &FieldValue) -> Vec<Preset> {
    match value {
        FieldValue::Rows(rows) => presets_from_rows(rows),
        _ => Vec::new(),
    }
}

/// The problems with the names of the preset `rows`: blank, surrounded by
/// spaces, the reserved `todos` (quick-add's `+todos`), or equal to an earlier
/// name without regard to case.
fn preset_name_problems(rows: &[Row]) -> Vec<Problem> {
    let mut seen = HashSet::new();
    let mut problems = Vec::new();
    for (index, row) in (0u32..).zip(rows) {
        let Some(CellValue::Text(name)) = row.get(PRESET_NAME) else {
            continue;
        };
        let message = if name.trim().is_empty() {
            "Give the preset a name.".to_owned()
        } else if name.trim() != name {
            "Remove the spaces around the name.".to_owned()
        } else if name_key(name) == quick::OPEN_WORD {
            format!(
                "+{} is reserved: it opens a block for todos. Pick another name.",
                quick::OPEN_WORD
            )
        } else if !seen.insert(name_key(name)) {
            format!("There is already a preset called {name:?} (names ignore case).")
        } else {
            continue;
        };
        problems.push(Problem::cell(index, PRESET_NAME, message));
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;
    use diurna_sdk::{SPAN_MAX, SPAN_MIN};

    #[test]
    fn overhead_hooks_match_the_methods_it_implements() {
        diurna_sdk::testing::assert_hooks_match::<Overhead>();
    }

    fn day() -> Date {
        Date::new(2026, 10, 12).unwrap()
    }

    fn segs(list: &[(&str, u32)]) -> FieldValue {
        FieldValue::Segments(list.iter().map(|(l, m)| Segment::new(*l, *m)).collect())
    }

    /// An event from `start` to `end` with the given overhead plan fields.
    fn item(start: i32, end: i32, before: &[(&str, u32)], after: &[(&str, u32)]) -> Item {
        let mut item = Item::new("i", "core/event", "Gym", day(), Span::new(start, end));
        item.data.push(PluginData {
            plugin: PLUGIN_ID.into(),
            plan: vec![
                Field::new(BEFORE, segs(before)),
                Field::new(AFTER, segs(after)),
            ],
            actual: vec![],
        });
        item
    }

    fn spans(attachments: &[Attachment]) -> Vec<(&str, i32, i32)> {
        attachments
            .iter()
            .map(|a| (a.label.as_str(), a.span.start, a.span.end))
            .collect()
    }

    // Manifest

    #[test]
    fn overhead_manifest_validates() {
        let info = Overhead::manifest();
        assert_eq!(info.validate(), Ok(()));
        assert_eq!(info.id, "core-overhead");
        assert_eq!(info.name, "Overhead");
        assert!(info.item_types.is_empty());
        assert_eq!(info.extensions.len(), 1);
        let steps = &info.extensions[0];
        assert_eq!(steps.id, "core-overhead/steps");
        assert_eq!(steps.applies_to, [diurna_sdk::ALL_TYPES]);
        let fields: Vec<_> = steps
            .fields
            .iter()
            .map(|f| (&f.key[..], &f.label[..], &f.kind, f.phase))
            .collect();
        assert_eq!(
            fields,
            [
                ("before", "Before", &Kind::segments(), Phase::Plan),
                ("after", "After", &Kind::segments(), Phase::Plan)
            ]
        );
        assert_eq!(info.settings.len(), 1);
        assert_eq!(info.settings[0].key, "presets");
        let FieldKind::Rows(spec) = &info.settings[0].kind else {
            panic!("presets is a rows setting");
        };
        let columns: Vec<_> = spec
            .columns
            .iter()
            .map(|c| (&c.key[..], &c.kind, c.required))
            .collect();
        assert_eq!(
            columns,
            [
                ("name", &CellKind::text(), true),
                ("before", &CellKind::Segments, false),
                ("after", &CellKind::Segments, false),
            ]
        );
        assert_eq!(spec.unique, ["name"]);
        assert_eq!(info.settings[0].default, None);
        assert_eq!(
            info.hooks,
            [Hook::Timing, Hook::Validate],
            "the hooks it provides"
        );
    }

    // Timing

    #[test]
    fn overhead_timing_chains_the_gym_example() {
        let gym = item(
            18 * 60,
            19 * 60,
            &[("Pack bag", 10), ("Commute", 20)],
            &[("Shower", 20), ("Commute", 20)],
        );
        let got = Overhead::timing(STEPS_ID, &gym, &[]);
        assert_eq!(
            spans(&got),
            [
                ("Pack bag", 17 * 60 + 30, 17 * 60 + 40),
                ("Commute", 17 * 60 + 40, 18 * 60),
                ("Shower", 19 * 60, 19 * 60 + 20),
                ("Commute", 19 * 60 + 20, 19 * 60 + 40),
            ]
        );
    }

    #[test]
    fn overhead_timing_without_data_has_no_attachments() {
        let bare = Item::new("i", "core/event", "E", day(), Span::new(600, 660));
        assert!(Overhead::timing(STEPS_ID, &bare, &[]).is_empty());
        // Data of another plugin with the same keys is not ours.
        let mut other = bare.clone();
        other.data.push(PluginData {
            plugin: "someone-else".into(),
            plan: vec![Field::new(BEFORE, segs(&[("Walk", 10)]))],
            actual: vec![],
        });
        assert!(Overhead::timing(STEPS_ID, &other, &[]).is_empty());
        // Only one side set.
        let one = item(600, 660, &[], &[("Walk", 5)]);
        assert_eq!(
            spans(&Overhead::timing(STEPS_ID, &one, &[])),
            [("Walk", 660, 665)]
        );
    }

    #[test]
    fn overhead_timing_unknown_extension_is_empty() {
        let gym = item(600, 660, &[("A", 10)], &[("B", 10)]);
        assert!(Overhead::timing("core-overhead/other", &gym, &[]).is_empty());
        assert!(Overhead::timing("steps", &gym, &[]).is_empty());
    }

    #[test]
    fn overhead_timing_skips_zero_minute_segments() {
        let it = item(
            600,
            660,
            &[("A", 10), ("Nothing", 0), ("B", 5)],
            &[("C", 0)],
        );
        assert_eq!(
            spans(&Overhead::timing(STEPS_ID, &it, &[])),
            [("A", 585, 595), ("B", 595, 600)]
        );
    }

    #[test]
    fn overhead_timing_crosses_midnight_in_the_items_frame() {
        // 23:30 to 00:30 (1410..1470), 30 minutes after: 1470..1500.
        let late = item(1410, 1470, &[("Prep", 20)], &[("Wind down", 30)]);
        assert_eq!(
            spans(&Overhead::timing(STEPS_ID, &late, &[])),
            [("Prep", 1390, 1410), ("Wind down", 1470, 1500)]
        );
        // Before an item at 00:10: negative.
        let early = item(10, 70, &[("Commute", 30)], &[]);
        assert_eq!(
            spans(&Overhead::timing(STEPS_ID, &early, &[])),
            [("Commute", -20, 10)]
        );
    }

    #[test]
    fn overhead_timing_ignores_actual_fields_and_other_value_kinds() {
        let mut it = item(600, 660, &[], &[]);
        it.data[0].plan = vec![Field::new(BEFORE, FieldValue::Text("10 min".into()))];
        it.data[0].actual = vec![Field::new(AFTER, segs(&[("Late", 10)]))];
        assert!(Overhead::timing(STEPS_ID, &it, &[]).is_empty());
    }

    #[test]
    fn overhead_timing_stays_within_host_limits() {
        let within = |attachments: &[Attachment]| {
            attachments
                .iter()
                .all(|a| in_span_window(&a.span) && a.span.end > a.span.start)
        };
        // Huge segments (a stored value can be anything): nothing past the
        // window, and the huge one is dropped together with all that follows.
        let huge = item(
            600,
            660,
            &[("Huge", u32::MAX), ("Fine", 10)],
            &[("Fine", 10), ("Huge", u32::MAX), ("After huge", 5)],
        );
        let got = Overhead::timing(STEPS_ID, &huge, &[]);
        assert!(within(&got), "{got:?}");
        assert_eq!(spans(&got), [("Fine", 590, 600), ("Fine", 660, 670)]);

        // Many segments walk out of the window and stop there, nearest first
        // for the ones before the item. Listed in chronological order still.
        let many: Vec<(&str, u32)> = vec![("Step", 1000); 64];
        let long = item(600, 660, &many, &many);
        let got = Overhead::timing(STEPS_ID, &long, &[]);
        assert!(within(&got), "{got:?}");
        let before: Vec<_> = got.iter().filter(|a| a.span.end <= 600).collect();
        let after: Vec<_> = got.iter().filter(|a| a.span.start >= 660).collect();
        assert_eq!(before.len() + after.len(), got.len());
        // 600 - 4 * 1000 = -3400 < -2880: three fit before; 660 + 4 * 1000
        // = 4660 > 4320: three fit after.
        assert_eq!(before.len(), 3);
        assert_eq!(after.len(), 3);
        assert_eq!(before[0].span, Span::new(-2400, -1400));
        assert_eq!(before[2].span, Span::new(-400, 600));

        // An item that is itself out of range gets nothing.
        let far = item(SPAN_MAX + 10, SPAN_MAX + 70, &[("A", 5)], &[("B", 5)]);
        assert!(Overhead::timing(STEPS_ID, &far, &[]).is_empty());
        let extreme = item(i32::MIN, i32::MAX, &[("A", 5)], &[("B", 5)]);
        assert!(Overhead::timing(STEPS_ID, &extreme, &[]).is_empty());
    }

    #[test]
    fn overhead_timing_keeps_chains_ending_exactly_on_the_window() {
        // 600 - 3480 = -2880 = SPAN_MIN; 660 + 3660 = 4320 = SPAN_MAX.
        let it = item(600, 660, &[("Back", 3480)], &[("Forth", 3660)]);
        assert_eq!(
            spans(&Overhead::timing(STEPS_ID, &it, &[])),
            [("Back", SPAN_MIN, 600), ("Forth", 660, SPAN_MAX)]
        );
        // One minute more on either side drops the segment.
        let it = item(600, 660, &[("Back", 3481)], &[("Forth", 3661)]);
        assert!(Overhead::timing(STEPS_ID, &it, &[]).is_empty());
    }

    #[test]
    fn overhead_timing_clips_long_labels_at_a_character_boundary() {
        // 'e' with an accent is two bytes, so the cut falls inside one.
        let label = format!("a{}", "\u{e9}".repeat(MAX_FIELD_STRING_BYTES));
        let it = item(600, 660, &[(&label, 5)], &[("Short", 5)]);
        let got = Overhead::timing(STEPS_ID, &it, &[]);
        assert_eq!(got.len(), 2);
        assert!(got[0].label.len() <= MAX_FIELD_STRING_BYTES);
        assert!(label.starts_with(&got[0].label));
        assert_eq!(got[0].label.len(), MAX_FIELD_STRING_BYTES - 1);
        assert_eq!(got[1].label, "Short");
    }

    #[test]
    fn overhead_timing_reads_at_most_the_segment_limit() {
        let many: Vec<(&str, u32)> = vec![("S", 1); MAX_SEGMENTS + 10];
        let it = item(1000, 1060, &many, &many);
        assert_eq!(Overhead::timing(STEPS_ID, &it, &[]).len(), 2 * MAX_SEGMENTS);
    }

    // Presets

    fn gym() -> Preset {
        Preset::new(
            "gym",
            vec![Segment::new("Pack bag", 10), Segment::new("Commute", 20)],
            vec![Segment::new("Shower", 20), Segment::new("Commute", 20)],
        )
    }

    fn rows_of(names: &[&str]) -> Vec<Row> {
        names
            .iter()
            .map(|n| Row::new().cell("name", CellValue::Text((*n).into())))
            .collect()
    }

    fn problems(rows: Vec<Row>) -> Vec<(Option<u32>, Option<String>, String)> {
        Overhead::validate(
            &Owner::Setting,
            &Field::new(PRESETS, FieldValue::Rows(rows)),
        )
        .into_iter()
        .map(|p| (p.row, p.column, p.message))
        .collect()
    }

    #[test]
    fn overhead_presets_round_trip_through_rows() {
        let presets = vec![
            gym(),
            Preset::new("commute", vec![Segment::new("Commute", 25)], vec![]),
            Preset::new("empty", vec![], vec![]),
        ];
        let rows = presets_to_rows(&presets);
        assert_eq!(presets_from_rows(&rows), presets);
        // Empty sides are left out; the rows pass the setting's own checks.
        assert_eq!(
            rows[2],
            Row::new().cell("name", CellValue::Text("empty".into()))
        );
        assert_eq!(presets_def().check(&FieldValue::Rows(rows)), Ok(()));
    }

    #[test]
    fn overhead_presets_of_reads_rows() {
        let rows = FieldValue::Rows(presets_to_rows(&[gym()]));
        assert_eq!(presets_of(&rows), [gym()]);
        assert!(presets_of(&FieldValue::Text("not json".into())).is_empty());
        assert!(presets_of(&FieldValue::Number(1.0)).is_empty());
    }

    #[test]
    fn overhead_presets_from_rows_is_lenient() {
        let rows = vec![
            Row::new().cell("before", CellValue::Segments(vec![Segment::new("A", 1)])),
            Row::new().cell("name", CellValue::Text("  ".into())),
            Row::new()
                .cell("name", CellValue::Text("a".into()))
                .cell("before", CellValue::Text("oops".into())),
            Row::new()
                .cell("name", CellValue::Text("a".into()))
                .cell("after", CellValue::Segments(vec![Segment::new("B", 2)])),
        ];
        // The nameless rows are skipped, the wrong cell is empty, and the
        // later "a" replaces the earlier.
        assert_eq!(
            presets_from_rows(&rows),
            [Preset::new("a", vec![], vec![Segment::new("B", 2)])]
        );
    }

    // Validation

    #[test]
    fn overhead_validate_accepts_distinct_names() {
        assert_eq!(problems(rows_of(&["gym", "commute", "gym bag"])), []);
        assert_eq!(problems(vec![]), []);
    }

    #[test]
    fn overhead_validate_refuses_blank_and_padded_names() {
        let got = problems(rows_of(&["gym", " ", " walk"]));
        let at: Vec<_> = got.iter().map(|p| (p.0, p.1.as_deref())).collect();
        assert_eq!(at, [(Some(1), Some("name")), (Some(2), Some("name"))]);
        assert_eq!(got[0].2, "Give the preset a name.");
        assert_eq!(got[1].2, "Remove the spaces around the name.");
    }

    #[test]
    fn overhead_validator_refuses_todos_preset() {
        for name in ["todos", "Todos", "TODOS"] {
            let got = problems(rows_of(&["gym", name]));
            assert_eq!(got.len(), 1, "{name}");
            assert_eq!((got[0].0, got[0].1.as_deref()), (Some(1), Some("name")));
            assert!(got[0].2.contains("reserved"), "{got:?}");
        }
        // Only the exact word: other names that contain it are fine.
        assert_eq!(problems(rows_of(&["todos2", "my todos"])), []);
    }

    #[test]
    fn overhead_validate_refuses_names_that_differ_only_in_case() {
        let got = problems(rows_of(&["gym", "walk", "GYM"]));
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].0, got[0].1.as_deref()), (Some(2), Some("name")));
        assert!(got[0].2.contains("already"), "{got:?}");
    }

    #[test]
    fn overhead_validate_judges_only_the_presets_setting() {
        let field = Field::new(PRESETS, FieldValue::Rows(rows_of(&["a", "A"])));
        assert!(Overhead::validate(&Owner::Extension(STEPS_ID.into()), &field).is_empty());
        let other = Field::new("other", field.value.clone());
        assert!(Overhead::validate(&Owner::Setting, &other).is_empty());
        // A text is not judged; the host's kind check refuses it.
        let text = Field::new(PRESETS, FieldValue::Text("x".into()));
        assert!(Overhead::validate(&Owner::Setting, &text).is_empty());
    }
}
