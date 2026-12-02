//! Field kinds and their declarations: the WIT `manifest` types that say what
//! a field or a column of a rows field holds ([`FieldKind`], [`CellKind`] and
//! their specs), and [`FieldDef`], the declaration of one field.
//!
//! The builders accept anything and never fail; [`Info::validate`] checks the
//! result.
//!
//! [`Info::validate`]: crate::Info::validate

use serde::{Deserialize, Serialize};

use super::{default_label, owned_strings, Phase};
use crate::types::{CellValue, FieldValue, Row};

/// Unit, bounds and step of a number field. WIT: `manifest.number-spec`.
///
/// Start from [`FieldKind::number`] and chain the setters; the result converts
/// into a [`FieldKind`] (or a [`CellKind`]) wherever one is expected.
///
/// ```
/// use diurna_sdk::prelude::*;
///
/// let spec = Kind::number().unit("km").min(0.0);
/// assert_eq!(spec.unit.as_deref(), Some("km"));
/// assert_eq!((spec.min, spec.max), (Some(0.0), None));
///
/// // A scale from 1 to 10.
/// let effort = Kind::number().range(1.0, 10.0).step(1.0);
/// assert_eq!(effort.step, Some(1.0));
/// ```
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NumberSpec {
    /// Display unit, e.g. `"km"`.
    #[serde(default)]
    pub unit: Option<String>,
    /// Smallest allowed value.
    #[serde(default)]
    pub min: Option<f64>,
    /// Largest allowed value.
    #[serde(default)]
    pub max: Option<f64>,
    /// Valid values are `min` (or 0) plus a whole number of steps, within
    /// 1e-9. An explicit step of 1 with bounds at most 10 steps apart renders
    /// as a scale.
    #[serde(default)]
    pub step: Option<f64>,
}

impl NumberSpec {
    /// Sets the display unit.
    #[must_use]
    pub fn unit(mut self, unit: impl Into<String>) -> Self {
        self.unit = Some(unit.into());
        self
    }

    /// Sets the smallest and largest allowed value (both inclusive).
    /// [`Info::validate`](crate::Info::validate) rejects `min > max` and
    /// non-finite bounds.
    #[must_use]
    pub fn range(mut self, min: f64, max: f64) -> Self {
        self.min = Some(min);
        self.max = Some(max);
        self
    }

    /// Sets the smallest allowed value, leaving the upper end open.
    #[must_use]
    pub fn min(mut self, min: f64) -> Self {
        self.min = Some(min);
        self
    }

    /// Sets the largest allowed value, leaving the lower end open.
    #[must_use]
    pub fn max(mut self, max: f64) -> Self {
        self.max = Some(max);
        self
    }

    /// Sets the step; it must be finite and above zero.
    #[must_use]
    pub fn step(mut self, step: f64) -> Self {
        self.step = Some(step);
        self
    }
}

/// How a duration is shown. WIT: `manifest.duration-precision`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DurationPrecision {
    /// Seconds matter: "5:40". The default.
    #[default]
    Seconds,
    /// Whole minutes: "1h 20m" or "45m".
    Minutes,
}

/// Unit, bounds and precision of a duration field. The values are seconds.
/// WIT: `manifest.duration-spec`.
///
/// ```
/// use diurna_sdk::prelude::*;
///
/// // A pace shown as "5:40 /km", between 2:00 and 20:00.
/// let pace = Kind::duration().unit("/km").range(120, 1200);
/// assert_eq!(pace.precision, DurationPrecision::Seconds);
/// assert_eq!(Kind::duration().minutes().precision, DurationPrecision::Minutes);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DurationSpec {
    /// Suffix shown after the value, e.g. `"/km"`.
    #[serde(default)]
    pub unit: Option<String>,
    /// Shortest allowed duration, in seconds.
    #[serde(default)]
    pub min: Option<u32>,
    /// Longest allowed duration, in seconds.
    #[serde(default)]
    pub max: Option<u32>,
    /// How the value is shown and edited.
    #[serde(default)]
    pub precision: DurationPrecision,
}

impl DurationSpec {
    /// Sets the suffix shown after the value.
    #[must_use]
    pub fn unit(mut self, unit: impl Into<String>) -> Self {
        self.unit = Some(unit.into());
        self
    }

    /// Sets the shortest and longest allowed duration, in seconds.
    #[must_use]
    pub fn range(mut self, min: u32, max: u32) -> Self {
        self.min = Some(min);
        self.max = Some(max);
        self
    }

    /// Sets the shortest allowed duration, in seconds.
    #[must_use]
    pub fn min(mut self, min: u32) -> Self {
        self.min = Some(min);
        self
    }

    /// Sets the longest allowed duration, in seconds.
    #[must_use]
    pub fn max(mut self, max: u32) -> Self {
        self.max = Some(max);
        self
    }

    /// Sets the precision.
    #[must_use]
    pub fn precision(mut self, precision: DurationPrecision) -> Self {
        self.precision = precision;
        self
    }

    /// Shows the value in whole minutes ([`DurationPrecision::Minutes`]).
    #[must_use]
    pub fn minutes(self) -> Self {
        self.precision(DurationPrecision::Minutes)
    }
}

/// Presentation of a text field. WIT: `manifest.text-spec`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextSpec {
    /// Whether the editor offers several lines.
    #[serde(default)]
    pub multiline: bool,
}

impl TextSpec {
    /// Makes the editor multi-line.
    #[must_use]
    pub fn multiline(mut self) -> Self {
        self.multiline = true;
        self
    }
}

/// What one column of a [`RowsSpec`] holds. WIT: `manifest.cell-kind`.
///
/// The same cases as [`FieldKind`] without `rows`: rows are flat. The matching
/// value type is [`CellValue`].
///
/// ```
/// use diurna_sdk::prelude::*;
///
/// assert_eq!(CellKind::text(), CellKind::Text(TextSpec::default()));
/// assert_eq!(CellKind::from(Kind::number().step(1.0)), CellKind::Number(NumberSpec::default().step(1.0)));
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CellKind {
    /// A number with optional unit, bounds and step.
    Number(NumberSpec),
    /// Free text.
    Text(TextSpec),
    /// A duration (stored in seconds).
    Duration(DurationSpec),
    /// One of a fixed list of options.
    Choice(Vec<String>),
    /// Several of a fixed list of options.
    Choices(Vec<String>),
    /// A yes/no flag.
    Flag,
    /// A calendar day.
    Day,
    /// A time of day in minutes from midnight.
    Time,
    /// Labelled pieces of time.
    Segments,
    /// A reference to an entry of the named collection.
    Ref(String),
}

impl CellKind {
    /// A single-line text column.
    pub fn text() -> CellKind {
        CellKind::Text(TextSpec::default())
    }

    /// A choice among the given options.
    pub fn choice(options: impl IntoIterator<Item = impl AsRef<str>>) -> CellKind {
        CellKind::Choice(owned_strings(options))
    }

    /// Several of the given options.
    pub fn choices(options: impl IntoIterator<Item = impl AsRef<str>>) -> CellKind {
        CellKind::Choices(owned_strings(options))
    }

    /// A reference to an entry of the collection `collection_id`.
    pub fn reference(collection_id: impl Into<String>) -> CellKind {
        CellKind::Ref(collection_id.into())
    }
}

impl From<NumberSpec> for CellKind {
    fn from(spec: NumberSpec) -> Self {
        CellKind::Number(spec)
    }
}

impl From<DurationSpec> for CellKind {
    fn from(spec: DurationSpec) -> Self {
        CellKind::Duration(spec)
    }
}

impl From<TextSpec> for CellKind {
    fn from(spec: TextSpec) -> Self {
        CellKind::Text(spec)
    }
}

/// One column of a [`RowsSpec`]. WIT: `manifest.column-def`.
///
/// ```
/// use diurna_sdk::prelude::*;
///
/// let status = ColumnDef::new("status", CellKind::choice(["sent", "project"]))
///     .required()
///     .default(CellValue::Choice("sent".into()));
/// assert!(status.required);
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ColumnDef {
    /// Key of the cell in each row; unique within the columns.
    pub key: String,
    /// Header shown in the editor.
    pub label: String,
    /// What the column holds.
    pub kind: CellKind,
    /// Whether every row must have a cell here.
    #[serde(default)]
    pub required: bool,
    /// Help text under the header.
    #[serde(default)]
    pub help: Option<String>,
    /// Placeholder of an empty cell.
    #[serde(default)]
    pub placeholder: Option<String>,
    /// Prefill for new rows in the editor only.
    #[serde(default)]
    pub default: Option<CellValue>,
}

impl ColumnDef {
    /// Declares an optional column, labelled after its key (see
    /// [`FieldDef::new`]).
    pub fn new(key: impl Into<String>, kind: impl Into<CellKind>) -> Self {
        let key = key.into();
        ColumnDef {
            label: default_label(&key),
            key,
            kind: kind.into(),
            required: false,
            help: None,
            placeholder: None,
            default: None,
        }
    }

    /// Replaces the label.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// Makes the column required.
    #[must_use]
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// Sets the help text.
    #[must_use]
    pub fn help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    /// Sets the placeholder.
    #[must_use]
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// Sets the prefill of new rows in the editor.
    #[must_use]
    pub fn default(mut self, value: CellValue) -> Self {
        self.default = Some(value);
        self
    }
}

/// Columns and limits of a rows field. WIT: `manifest.rows-spec`.
///
/// ```
/// use diurna_sdk::prelude::*;
///
/// let climbs = Kind::rows()
///     .column(ColumnDef::new("grade", CellKind::text()).required())
///     .column(ColumnDef::new("count", Kind::number().range(1.0, 99.0).step(1.0)))
///     .max_rows(50);
/// assert_eq!(climbs.columns.len(), 2);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RowsSpec {
    /// The columns, 1 to [`MAX_COLUMNS`](crate::MAX_COLUMNS) of them.
    #[serde(default)]
    pub columns: Vec<ColumnDef>,
    /// Most rows a value may have; the SDK limit [`MAX_ROWS`](crate::MAX_ROWS)
    /// always applies.
    #[serde(default)]
    pub max_rows: Option<u32>,
    /// Column keys whose values must differ between rows.
    #[serde(default)]
    pub unique: Vec<String>,
}

impl RowsSpec {
    /// A spec without columns; add them with [`column`](RowsSpec::column).
    pub fn new() -> Self {
        RowsSpec::default()
    }

    /// Adds a column.
    #[must_use]
    pub fn column(mut self, column: ColumnDef) -> Self {
        self.columns.push(column);
        self
    }

    /// Limits the number of rows.
    #[must_use]
    pub fn max_rows(mut self, max_rows: u32) -> Self {
        self.max_rows = Some(max_rows);
        self
    }

    /// Requires the values of these columns to differ between rows. Calls
    /// accumulate.
    #[must_use]
    pub fn unique(mut self, keys: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        self.unique.extend(owned_strings(keys));
        self
    }

    /// Puts the cells of each row in column order: declared cells first, in
    /// the order of [`columns`](RowsSpec::columns), then cells of undeclared
    /// columns in the order they had. The sort is stable, so a repeated key
    /// keeps its relative order too. A row is "cells in column order" (see
    /// [`Row`]) so that stored values and diffs are stable.
    ///
    /// The host calls this on every rows value it writes, and the app's
    /// editor does the same before it saves; a plugin does not need to.
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let spec = Kind::rows()
    ///     .column(ColumnDef::new("a", CellKind::text()))
    ///     .column(ColumnDef::new("b", CellKind::text()));
    /// let mut rows = vec![Row::new()
    ///     .cell("old", CellValue::Flag(true))
    ///     .cell("b", CellValue::Text("2".into()))
    ///     .cell("a", CellValue::Text("1".into()))];
    /// spec.normalise(&mut rows);
    /// let keys: Vec<_> = rows[0].cells.iter().map(|c| c.key.as_str()).collect();
    /// assert_eq!(keys, ["a", "b", "old"]);
    /// ```
    pub fn normalise(&self, rows: &mut [Row]) {
        for row in rows {
            row.cells.sort_by_key(|cell| {
                self.columns
                    .iter()
                    .position(|c| c.key == cell.key)
                    .unwrap_or(usize::MAX)
            });
        }
    }
}

/// What a field holds. WIT: `manifest.field-kind`.
///
/// Also available as [`Kind`], which reads better in manifests. The lowercase
/// constructors build the kinds that take arguments: `Kind::number().unit("km")`,
/// `Kind::duration().unit("/km")`, `Kind::choice(["a", "b"])`, `Kind::text()`
/// and `Kind::rows()`; the unit variants like `Kind::Day` work too. The
/// matching value type is [`FieldValue`].
///
/// ```
/// use diurna_sdk::prelude::*;
///
/// assert_eq!(Kind::from(Kind::text()), Kind::Text(TextSpec::default()));
/// assert_eq!(Kind::choice(["a", "b"]), Kind::Choice(vec!["a".into(), "b".into()]));
/// assert_eq!(Kind::from(Kind::number().unit("km")), Kind::Number(NumberSpec::default().unit("km")));
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    /// A number with optional unit, bounds and step.
    Number(NumberSpec),
    /// Free text.
    Text(TextSpec),
    /// A duration (stored in seconds).
    Duration(DurationSpec),
    /// One of a fixed list of options.
    Choice(Vec<String>),
    /// Several of a fixed list of options, normalised to the declared order.
    Choices(Vec<String>),
    /// A yes/no flag.
    Flag,
    /// A calendar day.
    Day,
    /// A time of day in minutes from midnight.
    Time,
    /// Labelled pieces of time.
    Segments,
    /// A reference to an entry of the named collection.
    Ref(String),
    /// A list of flat rows.
    Rows(RowsSpec),
}

/// Short name for [`FieldKind`], as used in the architecture doc.
pub type Kind = FieldKind;

impl FieldKind {
    /// Starts a number kind; add `.unit(..)` and `.range(..)` as needed. The
    /// result converts into a [`FieldKind`] wherever one is expected.
    pub fn number() -> NumberSpec {
        NumberSpec::default()
    }

    /// Starts a text kind; add `.multiline()` if needed. The result converts
    /// into a [`FieldKind`] wherever one is expected.
    pub fn text() -> TextSpec {
        TextSpec::default()
    }

    /// Starts a duration kind; add `.unit(..)`, `.range(..)` and
    /// `.minutes()` as needed.
    pub fn duration() -> DurationSpec {
        DurationSpec::default()
    }

    /// A choice among the given options. [`Info::validate`](crate::Info::validate)
    /// requires at least one option, and the options to be distinct and not
    /// blank.
    pub fn choice(options: impl IntoIterator<Item = impl AsRef<str>>) -> FieldKind {
        FieldKind::Choice(owned_strings(options))
    }

    /// Several of the given options.
    pub fn choices(options: impl IntoIterator<Item = impl AsRef<str>>) -> FieldKind {
        FieldKind::Choices(owned_strings(options))
    }

    /// A yes/no flag kind.
    pub fn flag() -> FieldKind {
        FieldKind::Flag
    }

    /// A calendar day kind.
    pub fn day() -> FieldKind {
        FieldKind::Day
    }

    /// A time of day kind.
    pub fn time() -> FieldKind {
        FieldKind::Time
    }

    /// A segments kind.
    pub fn segments() -> FieldKind {
        FieldKind::Segments
    }

    /// A reference to an entry of the collection `collection_id`.
    pub fn reference(collection_id: impl Into<String>) -> FieldKind {
        FieldKind::Ref(collection_id.into())
    }

    /// Starts a rows kind; add columns with [`RowsSpec::column`]. The result
    /// converts into a [`FieldKind`] wherever one is expected.
    pub fn rows() -> RowsSpec {
        RowsSpec::default()
    }
}

impl From<NumberSpec> for FieldKind {
    fn from(spec: NumberSpec) -> Self {
        FieldKind::Number(spec)
    }
}

impl From<DurationSpec> for FieldKind {
    fn from(spec: DurationSpec) -> Self {
        FieldKind::Duration(spec)
    }
}

impl From<TextSpec> for FieldKind {
    fn from(spec: TextSpec) -> Self {
        FieldKind::Text(spec)
    }
}

impl From<RowsSpec> for FieldKind {
    fn from(spec: RowsSpec) -> Self {
        FieldKind::Rows(spec)
    }
}

/// The declaration of one field: its key, how it is labelled and what it
/// holds. WIT: `manifest.field-def`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FieldDef {
    /// Key the values are stored under; unique within its owner.
    pub key: String,
    /// Label shown in forms.
    pub label: String,
    /// What the field holds.
    pub kind: FieldKind,
    /// Which phase(s) the field applies to.
    pub phase: Phase,
    /// Help text shown with the field, at most
    /// [`MAX_HELP_BYTES`](crate::MAX_HELP_BYTES) bytes.
    #[serde(default)]
    pub help: Option<String>,
    /// Placeholder of an empty input, at most
    /// [`MAX_HELP_BYTES`](crate::MAX_HELP_BYTES) bytes.
    #[serde(default)]
    pub placeholder: Option<String>,
    /// The value of a setting nobody set; settings only in 0.2. The host merges
    /// it into `ctx.settings`.
    #[serde(default)]
    pub default: Option<FieldValue>,
}

impl FieldDef {
    /// Declares a field. The label defaults to the key with underscores and
    /// dashes turned into spaces and the first letter capitalised
    /// (`weekly_increase` becomes "Weekly increase"); change it with
    /// [`FieldDef::label`].
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let def = FieldDef::new("weekly_increase", Kind::number().unit("%"), Phase::Both);
    /// assert_eq!(def.label, "Weekly increase");
    /// ```
    pub fn new(key: impl Into<String>, kind: impl Into<FieldKind>, phase: Phase) -> Self {
        let key = key.into();
        FieldDef {
            label: default_label(&key),
            key,
            kind: kind.into(),
            phase,
            help: None,
            placeholder: None,
            default: None,
        }
    }

    /// Declares a plugin setting: a field that applies in [`Phase::Both`].
    /// Add it with [`Info::setting`](crate::Info::setting).
    pub fn setting(key: impl Into<String>, kind: impl Into<FieldKind>) -> Self {
        FieldDef::new(key, kind, Phase::Both)
    }

    /// Replaces the label.
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let def = FieldDef::setting("long_run_day", Kind::day()).label("Day of the long run");
    /// assert_eq!(def.label, "Day of the long run");
    /// ```
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// Sets the help text.
    #[must_use]
    pub fn help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    /// Sets the placeholder.
    #[must_use]
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// Sets the default of a setting. [`Info::validate`](crate::Info::validate)
    /// rejects a default on anything but a setting, and one that does not
    /// pass [`FieldDef::check`].
    #[must_use]
    pub fn default(mut self, value: FieldValue) -> Self {
        self.default = Some(value);
        self
    }
}
