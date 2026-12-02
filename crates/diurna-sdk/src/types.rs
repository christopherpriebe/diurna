//! Shared data types: the WIT `types` interface.
//!
//! [`Date`], [`Minutes`] and [`Span`] are reused from
//! `diurna-core`, whose shapes match the WIT ones: a WIT `date`
//! (`"YYYY-MM-DD"` string) is a [`Date`], which serialises as that same
//! string; a WIT `minutes` (`s32`) is [`Minutes`]; a WIT
//! `span` is [`Span`]. Converting to and from the generated WIT bindings is
//! done by the guest glue (`export!`) and by the host, not here.
//!
//! Every type serialises to JSON with the WIT field names (kebab-case becomes
//! snake_case); enums and variants use their snake_case case name, so a
//! [`FieldValue`] reads `{"number": 31.0}` and a case without data reads
//! `"plugin"`. A [`Row`] is the one exception: a JSON object keyed by column.
//!
//! Plugins mostly read these types: the host builds an [`Item`] for every
//! calendar entry it hands to a hook, holding the [`PluginData`] each plugin
//! stored on it as [`Field`]s. Which fields a plugin may store is declared in
//! its manifest with [`FieldDef`](crate::FieldDef); the [`FieldValue`] variant
//! matches the declared [`FieldKind`](crate::FieldKind).
//!
//! ```
//! use diurna_sdk::prelude::*;
//!
//! let date = Date::new(2026, 10, 12).unwrap();
//! let mut run = Item::new("i1", "running/run", "Easy run", date, Span::new(420, 480));
//! run.data.push(PluginData {
//!     plugin: "running".into(),
//!     plan: vec![Field::new("distance", FieldValue::Number(8.0))],
//!     actual: vec![],
//! });
//!
//! // Look up a plugin's planned distance.
//! let distance = run
//!     .data
//!     .iter()
//!     .filter(|d| d.plugin == "running")
//!     .flat_map(|d| &d.plan)
//!     .find(|f| f.key == "distance")
//!     .map(|f| &f.value);
//! assert_eq!(distance, Some(&FieldValue::Number(8.0)));
//! ```

use std::fmt;

use diurna_core::{Date, Minutes, Span};
use serde::de::{MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// One labelled piece of a [`FieldValue::Segments`] value, e.g. a shower
/// before an event. WIT: `types.segment`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Segment {
    /// What the piece is for.
    pub label: String,
    /// Length in minutes.
    pub minutes: u32,
}

impl Segment {
    /// Builds a segment of `minutes` minutes.
    pub fn new(label: impl Into<String>, minutes: u32) -> Self {
        Segment {
            label: label.into(),
            minutes,
        }
    }
}

/// A value of one of the field kinds in [`FieldKind`](crate::FieldKind).
/// WIT: `types.field-value`.
///
/// The cases up to [`Ref`](FieldValue::Ref) are the same as [`CellValue`]'s;
/// [`Rows`](FieldValue::Rows) is the list kind.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldValue {
    /// A number in the field's unit. Must be finite: NaN and infinities are
    /// invalid plugin output, and the host rejects them when storing values.
    Number(f64),
    /// Free text.
    Text(String),
    /// A duration in seconds.
    Duration(u32),
    /// One of the options of a choice field.
    Choice(String),
    /// Several of the options of a choices field, distinct.
    Choices(Vec<String>),
    /// A yes/no flag.
    Flag(bool),
    /// A calendar day.
    Day(Date),
    /// A time of day in minutes from midnight, `0..=1440` (`1440` is
    /// "24:00").
    Time(Minutes),
    /// Labelled pieces of time.
    Segments(Vec<Segment>),
    /// The key of an entry of a collection.
    Ref(String),
    /// A list of flat rows, replaced whole on every write.
    Rows(Vec<Row>),
}

/// A value in one cell of a [`Row`]: the cases of [`FieldValue`] except
/// [`Rows`](FieldValue::Rows) (rows are flat). WIT: `types.cell-value`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CellValue {
    /// A number in the column's unit.
    Number(f64),
    /// Free text.
    Text(String),
    /// A duration in seconds.
    Duration(u32),
    /// One of the options of a choice column.
    Choice(String),
    /// Several of the options of a choices column, distinct.
    Choices(Vec<String>),
    /// A yes/no flag.
    Flag(bool),
    /// A calendar day.
    Day(Date),
    /// A time of day in minutes from midnight, `0..=1440`.
    Time(Minutes),
    /// Labelled pieces of time.
    Segments(Vec<Segment>),
    /// The key of an entry of a collection.
    Ref(String),
}

impl From<CellValue> for FieldValue {
    fn from(value: CellValue) -> Self {
        match value {
            CellValue::Number(n) => FieldValue::Number(n),
            CellValue::Text(s) => FieldValue::Text(s),
            CellValue::Duration(d) => FieldValue::Duration(d),
            CellValue::Choice(c) => FieldValue::Choice(c),
            CellValue::Choices(c) => FieldValue::Choices(c),
            CellValue::Flag(f) => FieldValue::Flag(f),
            CellValue::Day(d) => FieldValue::Day(d),
            CellValue::Time(t) => FieldValue::Time(t),
            CellValue::Segments(s) => FieldValue::Segments(s),
            CellValue::Ref(r) => FieldValue::Ref(r),
        }
    }
}

/// One named cell of a [`Row`]. WIT: `types.cell`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    /// The column key.
    pub key: String,
    /// The value.
    pub value: CellValue,
}

/// A flat row of a [`FieldValue::Rows`] value: keyed cells in column order. A
/// column without a cell is empty. WIT: `types.row`.
///
/// Stored and sent to the app as a JSON object keyed by column (empty cells
/// omitted): `{"level": {"text": "Bloodbath"}, "start": {"number": 0.0}}`.
///
/// ```
/// use diurna_sdk::prelude::*;
///
/// let row = Row::new()
///     .cell("level", CellValue::Text("Bloodbath".into()))
///     .cell("start", CellValue::Number(0.0));
/// assert_eq!(row.get("start"), Some(&CellValue::Number(0.0)));
/// assert_eq!(row.get("end"), None);
/// let json = serde_json::to_string(&row).unwrap();
/// assert_eq!(json, r#"{"level":{"text":"Bloodbath"},"start":{"number":0.0}}"#);
/// assert_eq!(serde_json::from_str::<Row>(&json).unwrap(), row);
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Row {
    /// The cells, in column order.
    pub cells: Vec<Cell>,
}

impl Row {
    /// An empty row.
    pub fn new() -> Self {
        Row::default()
    }

    /// Adds a cell. A repeated key is kept as given; [`FieldDef::check`]
    /// rejects it for declared columns.
    ///
    /// [`FieldDef::check`]: crate::FieldDef::check
    #[must_use]
    pub fn cell(mut self, key: impl Into<String>, value: CellValue) -> Self {
        self.cells.push(Cell {
            key: key.into(),
            value,
        });
        self
    }

    /// The value of the first cell named `key`.
    pub fn get(&self, key: &str) -> Option<&CellValue> {
        self.cells.iter().find(|c| c.key == key).map(|c| &c.value)
    }
}

impl Serialize for Row {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.cells.len()))?;
        for cell in &self.cells {
            map.serialize_entry(&cell.key, &cell.value)?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for Row {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct RowVisitor;

        impl<'de> Visitor<'de> for RowVisitor {
            type Value = Row;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object of cells keyed by column")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Row, A::Error> {
                let mut cells = Vec::new();
                while let Some((key, value)) = map.next_entry::<String, CellValue>()? {
                    cells.push(Cell { key, value });
                }
                Ok(Row { cells })
            }
        }

        deserializer.deserialize_map(RowVisitor)
    }
}

/// A named [`FieldValue`]. WIT: `types.field`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Field {
    /// Field key, as declared by the plugin's [`FieldDef`](crate::FieldDef).
    pub key: String,
    /// The value.
    pub value: FieldValue,
}

impl Field {
    /// Builds a field named `key` holding `value`.
    pub fn new(key: impl Into<String>, value: FieldValue) -> Self {
        Field {
            key: key.into(),
            value,
        }
    }
}

/// The field values a plugin stores on an item, under its own namespace.
/// WIT: `types.plugin-data`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginData {
    /// The owning plugin's id.
    pub plugin: String,
    /// Fields of the plan phase.
    pub plan: Vec<Field>,
    /// Fields of the actual phase.
    pub actual: Vec<Field>,
}

/// A calendar item as a plugin sees it. WIT: `types.item`.
///
/// This is a read-only view built by the host.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    /// Unique id of the item.
    pub id: String,
    /// Full type id, e.g. `"running/run"`.
    pub type_id: String,
    /// Title shown in the calendar.
    pub title: String,
    /// The local date the item belongs to; the spans below are minutes
    /// relative to its midnight.
    pub date: Date,
    /// Planned time.
    pub planned: Span,
    /// Actual time, once logged.
    pub actual: Option<Span>,
    /// The planned span plus every extension's attached time, plus the
    /// logged actual if there is one: time really spent is busy. An actual
    /// that overlaps or touches the plan joins it; one apart from the plan
    /// replaces it and takes the attachments with it (the plan was not kept).
    pub occupied: Span,
    /// Field values of every plugin that stores data on this item.
    pub data: Vec<PluginData>,
    /// Key of the proposal this item was accepted from, if any.
    pub source: Option<String>,
}

impl Item {
    /// Builds an item with nothing but its identity and planned time: no
    /// actual, `occupied` equal to `planned`, no data and no source.
    pub fn new(
        id: impl Into<String>,
        type_id: impl Into<String>,
        title: impl Into<String>,
        date: Date,
        planned: Span,
    ) -> Self {
        Item {
            id: id.into(),
            type_id: type_id.into(),
            title: title.into(),
            date,
            planned,
            actual: None,
            occupied: planned,
            data: Vec::new(),
            source: None,
        }
    }
}

/// One entry of a plugin collection: a stable key and its fields.
/// WIT: `types.entry`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// Stable key, generated by the host or chosen by the plugin.
    pub key: String,
    /// The entry's field values.
    pub fields: Vec<Field>,
}

/// A snapshot of a collection in a [`Context`](crate::Context).
/// WIT: `types.collection`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Collection {
    /// The collection id, `<plugin>/<local>`.
    pub id: String,
    /// The entries.
    pub entries: Vec<Entry>,
    /// False if the snapshot was truncated.
    pub complete: bool,
}
