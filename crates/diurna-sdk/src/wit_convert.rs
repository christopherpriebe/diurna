//! The conversions between the SDK's types and the types `wit-bindgen`
//! (guest) or `wasmtime::component::bindgen!` (host) generate for the
//! `diurna:plugin@0.2.0` WIT.
//!
//! Both generators emit distinct Rust types with the same names and shapes for
//! the same WIT, so the conversion code is written once, as the macro
//! [`wit_convert!`](crate::wit_convert), and expanded in the module of each
//! side (`diurna_sdk::guest::convert` and the host's `wasm::convert::v02`).
//! The macro refers to everything by name, so the expanding module must have
//! in scope:
//!
//! - the SDK types it converts (`use diurna_sdk::{...}`);
//! - the aliases `wit_types`, `wit_manifest`, `wit_ext`, `wit_planner`,
//!   `wit_rules`, `wit_stats`, `wit_validator`, `wit_migrate`, `wit_parser`
//!   and `wit_commands` for the generated modules of the same-named
//!   interfaces;
//! - `ConvertError`, a tuple struct holding the offending `date` string.
//!
//! What the macro defines: `From<Sdk> for Wit` for every type, and
//! `From<Wit> for Sdk` (`TryFrom` where a `date` is inside, which can be
//! malformed) in the other direction, plus the small list and option helpers
//! they share. Types the SDK models differently on the two sides (the log
//! level) are converted by hand next to the expansion.
//!
//! This is not part of the SDK's API; it is public for the host's sake.

/// Expands to the conversions described in the [module docs](self).
#[doc(hidden)]
#[macro_export]
macro_rules! wit_convert {
    () => {
        /// Parses a WIT `date`.
        fn date(s: &str) -> Result<Date, ConvertError> {
            Date::parse(s).map_err(|_| ConvertError(s.to_owned()))
        }

        /// Converts every element, stopping at the first failure.
        fn try_vec<A, B>(items: Vec<A>) -> Result<Vec<B>, ConvertError>
        where
            B: TryFrom<A, Error = ConvertError>,
        {
            items.into_iter().map(B::try_from).collect()
        }

        /// Converts every element of a list that cannot fail.
        fn vec<A, B: From<A>>(items: Vec<A>) -> Vec<B> {
            items.into_iter().map(B::from).collect()
        }

        /// Converts an optional value that cannot fail.
        fn opt<A, B: From<A>>(value: Option<A>) -> Option<B> {
            value.map(B::from)
        }

        /// Converts an optional value, failing if the value does.
        fn try_opt<A, B>(value: Option<A>) -> Result<Option<B>, ConvertError>
        where
            B: TryFrom<A, Error = ConvertError>,
        {
            value.map(B::try_from).transpose()
        }

        /// A WIT `span` as the SDK span (the same two minutes).
        fn span_to_sdk(s: wit_types::Span) -> Span {
            Span::new(s.start, s.end)
        }

        /// An SDK span as the WIT `span` (the same two minutes).
        fn span_to_wit(s: Span) -> wit_types::Span {
            wit_types::Span {
                start: s.start,
                end: s.end,
            }
        }

        // ---- types ----

        impl From<Segment> for wit_types::Segment {
            fn from(s: Segment) -> Self {
                wit_types::Segment {
                    label: s.label,
                    minutes: s.minutes,
                }
            }
        }

        impl From<wit_types::Segment> for Segment {
            fn from(s: wit_types::Segment) -> Self {
                Segment {
                    label: s.label,
                    minutes: s.minutes,
                }
            }
        }

        impl From<Phase> for wit_types::Phase {
            fn from(p: Phase) -> Self {
                match p {
                    Phase::Plan => Self::Plan,
                    Phase::Actual => Self::Actual,
                    Phase::Both => Self::Both,
                }
            }
        }

        impl From<wit_types::Phase> for Phase {
            fn from(p: wit_types::Phase) -> Self {
                match p {
                    wit_types::Phase::Plan => Self::Plan,
                    wit_types::Phase::Actual => Self::Actual,
                    wit_types::Phase::Both => Self::Both,
                }
            }
        }

        impl From<CellValue> for wit_types::CellValue {
            fn from(v: CellValue) -> Self {
                match v {
                    CellValue::Number(n) => Self::Number(n),
                    CellValue::Text(s) => Self::Text(s),
                    CellValue::Duration(d) => Self::Duration(d),
                    CellValue::Choice(c) => Self::Choice(c),
                    CellValue::Choices(c) => Self::Choices(c),
                    CellValue::Flag(f) => Self::Flag(f),
                    CellValue::Day(d) => Self::Day(d.to_string()),
                    CellValue::Time(t) => Self::Time(t),
                    CellValue::Segments(s) => Self::Segments(vec(s)),
                    CellValue::Ref(r) => Self::Ref(r),
                }
            }
        }

        impl TryFrom<wit_types::CellValue> for CellValue {
            type Error = ConvertError;

            fn try_from(v: wit_types::CellValue) -> Result<Self, ConvertError> {
                Ok(match v {
                    wit_types::CellValue::Number(n) => Self::Number(n),
                    wit_types::CellValue::Text(s) => Self::Text(s),
                    wit_types::CellValue::Duration(d) => Self::Duration(d),
                    wit_types::CellValue::Choice(c) => Self::Choice(c),
                    wit_types::CellValue::Choices(c) => Self::Choices(c),
                    wit_types::CellValue::Flag(f) => Self::Flag(f),
                    wit_types::CellValue::Day(d) => Self::Day(date(&d)?),
                    wit_types::CellValue::Time(t) => Self::Time(t),
                    wit_types::CellValue::Segments(s) => Self::Segments(vec(s)),
                    wit_types::CellValue::Ref(r) => Self::Ref(r),
                })
            }
        }

        impl From<Cell> for wit_types::Cell {
            fn from(c: Cell) -> Self {
                wit_types::Cell {
                    key: c.key,
                    value: c.value.into(),
                }
            }
        }

        impl TryFrom<wit_types::Cell> for Cell {
            type Error = ConvertError;

            fn try_from(c: wit_types::Cell) -> Result<Self, ConvertError> {
                Ok(Cell {
                    key: c.key,
                    value: c.value.try_into()?,
                })
            }
        }

        impl From<Row> for wit_types::Row {
            fn from(r: Row) -> Self {
                wit_types::Row {
                    cells: vec(r.cells),
                }
            }
        }

        impl TryFrom<wit_types::Row> for Row {
            type Error = ConvertError;

            fn try_from(r: wit_types::Row) -> Result<Self, ConvertError> {
                Ok(Row {
                    cells: try_vec(r.cells)?,
                })
            }
        }

        impl From<FieldValue> for wit_types::FieldValue {
            fn from(v: FieldValue) -> Self {
                match v {
                    FieldValue::Number(n) => Self::Number(n),
                    FieldValue::Text(s) => Self::Text(s),
                    FieldValue::Duration(d) => Self::Duration(d),
                    FieldValue::Choice(c) => Self::Choice(c),
                    FieldValue::Choices(c) => Self::Choices(c),
                    FieldValue::Flag(f) => Self::Flag(f),
                    FieldValue::Day(d) => Self::Day(d.to_string()),
                    FieldValue::Time(t) => Self::Time(t),
                    FieldValue::Segments(s) => Self::Segments(vec(s)),
                    FieldValue::Ref(r) => Self::Ref(r),
                    FieldValue::Rows(rows) => Self::Rows(vec(rows)),
                }
            }
        }

        impl TryFrom<wit_types::FieldValue> for FieldValue {
            type Error = ConvertError;

            fn try_from(v: wit_types::FieldValue) -> Result<Self, ConvertError> {
                Ok(match v {
                    wit_types::FieldValue::Number(n) => Self::Number(n),
                    wit_types::FieldValue::Text(s) => Self::Text(s),
                    wit_types::FieldValue::Duration(d) => Self::Duration(d),
                    wit_types::FieldValue::Choice(c) => Self::Choice(c),
                    wit_types::FieldValue::Choices(c) => Self::Choices(c),
                    wit_types::FieldValue::Flag(f) => Self::Flag(f),
                    wit_types::FieldValue::Day(d) => Self::Day(date(&d)?),
                    wit_types::FieldValue::Time(t) => Self::Time(t),
                    wit_types::FieldValue::Segments(s) => Self::Segments(vec(s)),
                    wit_types::FieldValue::Ref(r) => Self::Ref(r),
                    wit_types::FieldValue::Rows(rows) => Self::Rows(try_vec(rows)?),
                })
            }
        }

        impl From<Field> for wit_types::Field {
            fn from(f: Field) -> Self {
                wit_types::Field {
                    key: f.key,
                    value: f.value.into(),
                }
            }
        }

        impl TryFrom<wit_types::Field> for Field {
            type Error = ConvertError;

            fn try_from(f: wit_types::Field) -> Result<Self, ConvertError> {
                Ok(Field {
                    key: f.key,
                    value: f.value.try_into()?,
                })
            }
        }

        impl From<PluginData> for wit_types::PluginData {
            fn from(d: PluginData) -> Self {
                wit_types::PluginData {
                    plugin: d.plugin,
                    plan: vec(d.plan),
                    actual: vec(d.actual),
                }
            }
        }

        impl TryFrom<wit_types::PluginData> for PluginData {
            type Error = ConvertError;

            fn try_from(d: wit_types::PluginData) -> Result<Self, ConvertError> {
                Ok(PluginData {
                    plugin: d.plugin,
                    plan: try_vec(d.plan)?,
                    actual: try_vec(d.actual)?,
                })
            }
        }

        impl From<Item> for wit_types::Item {
            fn from(i: Item) -> Self {
                wit_types::Item {
                    id: i.id,
                    type_id: i.type_id,
                    title: i.title,
                    date: i.date.to_string(),
                    planned: span_to_wit(i.planned),
                    actual: i.actual.map(span_to_wit),
                    occupied: span_to_wit(i.occupied),
                    data: vec(i.data),
                    source: i.source,
                }
            }
        }

        impl TryFrom<wit_types::Item> for Item {
            type Error = ConvertError;

            fn try_from(i: wit_types::Item) -> Result<Self, ConvertError> {
                Ok(Item {
                    id: i.id,
                    type_id: i.type_id,
                    title: i.title,
                    date: date(&i.date)?,
                    planned: span_to_sdk(i.planned),
                    actual: i.actual.map(span_to_sdk),
                    occupied: span_to_sdk(i.occupied),
                    data: try_vec(i.data)?,
                    source: i.source,
                })
            }
        }

        impl From<Entry> for wit_types::Entry {
            fn from(e: Entry) -> Self {
                wit_types::Entry {
                    key: e.key,
                    fields: vec(e.fields),
                }
            }
        }

        impl TryFrom<wit_types::Entry> for Entry {
            type Error = ConvertError;

            fn try_from(e: wit_types::Entry) -> Result<Self, ConvertError> {
                Ok(Entry {
                    key: e.key,
                    fields: try_vec(e.fields)?,
                })
            }
        }

        impl From<Collection> for wit_types::Collection {
            fn from(c: Collection) -> Self {
                wit_types::Collection {
                    id: c.id,
                    entries: vec(c.entries),
                    complete: c.complete,
                }
            }
        }

        impl TryFrom<wit_types::Collection> for Collection {
            type Error = ConvertError;

            fn try_from(c: wit_types::Collection) -> Result<Self, ConvertError> {
                Ok(Collection {
                    id: c.id,
                    entries: try_vec(c.entries)?,
                    complete: c.complete,
                })
            }
        }

        impl From<Context> for wit_types::Context {
            fn from(c: Context) -> Self {
                wit_types::Context {
                    today: c.today.to_string(),
                    now: c.now,
                    horizon_end: c.horizon_end.to_string(),
                    items: vec(c.items),
                    settings: vec(c.settings),
                    dismissed: c.dismissed,
                    collections: vec(c.collections),
                }
            }
        }

        impl TryFrom<wit_types::Context> for Context {
            type Error = ConvertError;

            fn try_from(c: wit_types::Context) -> Result<Self, ConvertError> {
                Ok(Context {
                    today: date(&c.today)?,
                    now: c.now,
                    horizon_end: date(&c.horizon_end)?,
                    items: try_vec(c.items)?,
                    settings: try_vec(c.settings)?,
                    dismissed: c.dismissed,
                    collections: try_vec(c.collections)?,
                })
            }
        }

        // ---- manifest ----

        impl From<Layer> for wit_manifest::Layer {
            fn from(l: Layer) -> Self {
                match l {
                    Layer::Block => Self::Block,
                    Layer::Background => Self::Background,
                    Layer::Marker => Self::Marker,
                }
            }
        }

        impl From<wit_manifest::Layer> for Layer {
            fn from(l: wit_manifest::Layer) -> Self {
                match l {
                    wit_manifest::Layer::Block => Self::Block,
                    wit_manifest::Layer::Background => Self::Background,
                    wit_manifest::Layer::Marker => Self::Marker,
                }
            }
        }

        impl From<Hook> for wit_manifest::Hook {
            fn from(h: Hook) -> Self {
                match h {
                    Hook::Timing => Self::Timing,
                    Hook::Plan => Self::Plan,
                    Hook::Check => Self::Check,
                    Hook::Summarize => Self::Summarize,
                    Hook::Parse => Self::Parse,
                    Hook::Command => Self::Command,
                    Hook::Validate => Self::Validate,
                    Hook::Upgrade => Self::Upgrade,
                }
            }
        }

        impl From<wit_manifest::Hook> for Hook {
            fn from(h: wit_manifest::Hook) -> Self {
                match h {
                    wit_manifest::Hook::Timing => Self::Timing,
                    wit_manifest::Hook::Plan => Self::Plan,
                    wit_manifest::Hook::Check => Self::Check,
                    wit_manifest::Hook::Summarize => Self::Summarize,
                    wit_manifest::Hook::Parse => Self::Parse,
                    wit_manifest::Hook::Command => Self::Command,
                    wit_manifest::Hook::Validate => Self::Validate,
                    wit_manifest::Hook::Upgrade => Self::Upgrade,
                }
            }
        }

        impl From<NumberSpec> for wit_manifest::NumberSpec {
            fn from(n: NumberSpec) -> Self {
                wit_manifest::NumberSpec {
                    unit: n.unit,
                    min: n.min,
                    max: n.max,
                    step: n.step,
                }
            }
        }

        impl From<wit_manifest::NumberSpec> for NumberSpec {
            fn from(n: wit_manifest::NumberSpec) -> Self {
                NumberSpec {
                    unit: n.unit,
                    min: n.min,
                    max: n.max,
                    step: n.step,
                }
            }
        }

        impl From<DurationPrecision> for wit_manifest::DurationPrecision {
            fn from(p: DurationPrecision) -> Self {
                match p {
                    DurationPrecision::Seconds => Self::Seconds,
                    DurationPrecision::Minutes => Self::Minutes,
                }
            }
        }

        impl From<wit_manifest::DurationPrecision> for DurationPrecision {
            fn from(p: wit_manifest::DurationPrecision) -> Self {
                match p {
                    wit_manifest::DurationPrecision::Seconds => Self::Seconds,
                    wit_manifest::DurationPrecision::Minutes => Self::Minutes,
                }
            }
        }

        impl From<DurationSpec> for wit_manifest::DurationSpec {
            fn from(d: DurationSpec) -> Self {
                wit_manifest::DurationSpec {
                    unit: d.unit,
                    min: d.min,
                    max: d.max,
                    precision: d.precision.into(),
                }
            }
        }

        impl From<wit_manifest::DurationSpec> for DurationSpec {
            fn from(d: wit_manifest::DurationSpec) -> Self {
                DurationSpec {
                    unit: d.unit,
                    min: d.min,
                    max: d.max,
                    precision: d.precision.into(),
                }
            }
        }

        impl From<TextSpec> for wit_manifest::TextSpec {
            fn from(t: TextSpec) -> Self {
                wit_manifest::TextSpec {
                    multiline: t.multiline,
                }
            }
        }

        impl From<wit_manifest::TextSpec> for TextSpec {
            fn from(t: wit_manifest::TextSpec) -> Self {
                TextSpec {
                    multiline: t.multiline,
                }
            }
        }

        impl From<CellKind> for wit_manifest::CellKind {
            fn from(k: CellKind) -> Self {
                match k {
                    CellKind::Number(n) => Self::Number(n.into()),
                    CellKind::Text(t) => Self::Text(t.into()),
                    CellKind::Duration(d) => Self::Duration(d.into()),
                    CellKind::Choice(c) => Self::Choice(c),
                    CellKind::Choices(c) => Self::Choices(c),
                    CellKind::Flag => Self::Flag,
                    CellKind::Day => Self::Day,
                    CellKind::Time => Self::Time,
                    CellKind::Segments => Self::Segments,
                    CellKind::Ref(r) => Self::Ref(r),
                }
            }
        }

        impl From<wit_manifest::CellKind> for CellKind {
            fn from(k: wit_manifest::CellKind) -> Self {
                match k {
                    wit_manifest::CellKind::Number(n) => Self::Number(n.into()),
                    wit_manifest::CellKind::Text(t) => Self::Text(t.into()),
                    wit_manifest::CellKind::Duration(d) => Self::Duration(d.into()),
                    wit_manifest::CellKind::Choice(c) => Self::Choice(c),
                    wit_manifest::CellKind::Choices(c) => Self::Choices(c),
                    wit_manifest::CellKind::Flag => Self::Flag,
                    wit_manifest::CellKind::Day => Self::Day,
                    wit_manifest::CellKind::Time => Self::Time,
                    wit_manifest::CellKind::Segments => Self::Segments,
                    wit_manifest::CellKind::Ref(r) => Self::Ref(r),
                }
            }
        }

        impl From<ColumnDef> for wit_manifest::ColumnDef {
            fn from(c: ColumnDef) -> Self {
                wit_manifest::ColumnDef {
                    key: c.key,
                    label: c.label,
                    kind: c.kind.into(),
                    required: c.required,
                    help: c.help,
                    placeholder: c.placeholder,
                    default: opt(c.default),
                }
            }
        }

        impl TryFrom<wit_manifest::ColumnDef> for ColumnDef {
            type Error = ConvertError;

            fn try_from(c: wit_manifest::ColumnDef) -> Result<Self, ConvertError> {
                Ok(ColumnDef {
                    key: c.key,
                    label: c.label,
                    kind: c.kind.into(),
                    required: c.required,
                    help: c.help,
                    placeholder: c.placeholder,
                    default: try_opt(c.default)?,
                })
            }
        }

        impl From<RowsSpec> for wit_manifest::RowsSpec {
            fn from(r: RowsSpec) -> Self {
                wit_manifest::RowsSpec {
                    columns: vec(r.columns),
                    max_rows: r.max_rows,
                    unique: r.unique,
                }
            }
        }

        impl TryFrom<wit_manifest::RowsSpec> for RowsSpec {
            type Error = ConvertError;

            fn try_from(r: wit_manifest::RowsSpec) -> Result<Self, ConvertError> {
                Ok(RowsSpec {
                    columns: try_vec(r.columns)?,
                    max_rows: r.max_rows,
                    unique: r.unique,
                })
            }
        }

        impl From<FieldKind> for wit_manifest::FieldKind {
            fn from(k: FieldKind) -> Self {
                match k {
                    FieldKind::Number(n) => Self::Number(n.into()),
                    FieldKind::Text(t) => Self::Text(t.into()),
                    FieldKind::Duration(d) => Self::Duration(d.into()),
                    FieldKind::Choice(c) => Self::Choice(c),
                    FieldKind::Choices(c) => Self::Choices(c),
                    FieldKind::Flag => Self::Flag,
                    FieldKind::Day => Self::Day,
                    FieldKind::Time => Self::Time,
                    FieldKind::Segments => Self::Segments,
                    FieldKind::Ref(r) => Self::Ref(r),
                    FieldKind::Rows(r) => Self::Rows(r.into()),
                }
            }
        }

        impl TryFrom<wit_manifest::FieldKind> for FieldKind {
            type Error = ConvertError;

            fn try_from(k: wit_manifest::FieldKind) -> Result<Self, ConvertError> {
                Ok(match k {
                    wit_manifest::FieldKind::Number(n) => Self::Number(n.into()),
                    wit_manifest::FieldKind::Text(t) => Self::Text(t.into()),
                    wit_manifest::FieldKind::Duration(d) => Self::Duration(d.into()),
                    wit_manifest::FieldKind::Choice(c) => Self::Choice(c),
                    wit_manifest::FieldKind::Choices(c) => Self::Choices(c),
                    wit_manifest::FieldKind::Flag => Self::Flag,
                    wit_manifest::FieldKind::Day => Self::Day,
                    wit_manifest::FieldKind::Time => Self::Time,
                    wit_manifest::FieldKind::Segments => Self::Segments,
                    wit_manifest::FieldKind::Ref(r) => Self::Ref(r),
                    wit_manifest::FieldKind::Rows(r) => Self::Rows(r.try_into()?),
                })
            }
        }

        impl From<FieldDef> for wit_manifest::FieldDef {
            fn from(f: FieldDef) -> Self {
                wit_manifest::FieldDef {
                    key: f.key,
                    label: f.label,
                    kind: f.kind.into(),
                    phase: f.phase.into(),
                    help: f.help,
                    placeholder: f.placeholder,
                    default: opt(f.default),
                }
            }
        }

        impl TryFrom<wit_manifest::FieldDef> for FieldDef {
            type Error = ConvertError;

            fn try_from(f: wit_manifest::FieldDef) -> Result<Self, ConvertError> {
                Ok(FieldDef {
                    key: f.key,
                    label: f.label,
                    kind: f.kind.try_into()?,
                    phase: f.phase.into(),
                    help: f.help,
                    placeholder: f.placeholder,
                    default: try_opt(f.default)?,
                })
            }
        }

        impl From<ItemType> for wit_manifest::ItemType {
            fn from(t: ItemType) -> Self {
                wit_manifest::ItemType {
                    id: t.id,
                    label: t.label,
                    color: t.color,
                    layer: t.layer.into(),
                    default_minutes: t.default_minutes,
                    fields: vec(t.fields),
                }
            }
        }

        impl TryFrom<wit_manifest::ItemType> for ItemType {
            type Error = ConvertError;

            fn try_from(t: wit_manifest::ItemType) -> Result<Self, ConvertError> {
                Ok(ItemType {
                    id: t.id,
                    label: t.label,
                    color: t.color,
                    layer: t.layer.into(),
                    default_minutes: t.default_minutes,
                    fields: try_vec(t.fields)?,
                })
            }
        }

        impl From<ExtensionDef> for wit_manifest::ExtensionDef {
            fn from(e: ExtensionDef) -> Self {
                wit_manifest::ExtensionDef {
                    id: e.id,
                    applies_to: e.applies_to,
                    fields: vec(e.fields),
                }
            }
        }

        impl TryFrom<wit_manifest::ExtensionDef> for ExtensionDef {
            type Error = ConvertError;

            fn try_from(e: wit_manifest::ExtensionDef) -> Result<Self, ConvertError> {
                Ok(ExtensionDef {
                    id: e.id,
                    applies_to: e.applies_to,
                    fields: try_vec(e.fields)?,
                })
            }
        }

        impl From<HistoryRange> for wit_manifest::HistoryRange {
            fn from(h: HistoryRange) -> Self {
                wit_manifest::HistoryRange {
                    type_ids: h.type_ids,
                    days_back: h.days_back,
                    days_ahead: h.days_ahead,
                }
            }
        }

        impl From<wit_manifest::HistoryRange> for HistoryRange {
            fn from(h: wit_manifest::HistoryRange) -> Self {
                HistoryRange {
                    type_ids: h.type_ids,
                    days_back: h.days_back,
                    days_ahead: h.days_ahead,
                }
            }
        }

        impl From<HistoryRequest> for wit_manifest::HistoryRequest {
            fn from(h: HistoryRequest) -> Self {
                wit_manifest::HistoryRequest {
                    ranges: vec(h.ranges),
                }
            }
        }

        impl From<wit_manifest::HistoryRequest> for HistoryRequest {
            fn from(h: wit_manifest::HistoryRequest) -> Self {
                HistoryRequest {
                    ranges: vec(h.ranges),
                }
            }
        }

        impl From<CollectionDef> for wit_manifest::CollectionDef {
            fn from(c: CollectionDef) -> Self {
                wit_manifest::CollectionDef {
                    id: c.id,
                    label: c.label,
                    fields: vec(c.fields),
                    title: c.title,
                    unique: c.unique,
                    max_entries: c.max_entries,
                }
            }
        }

        impl TryFrom<wit_manifest::CollectionDef> for CollectionDef {
            type Error = ConvertError;

            fn try_from(c: wit_manifest::CollectionDef) -> Result<Self, ConvertError> {
                Ok(CollectionDef {
                    id: c.id,
                    label: c.label,
                    fields: try_vec(c.fields)?,
                    title: c.title,
                    unique: c.unique,
                    max_entries: c.max_entries,
                })
            }
        }

        impl From<CommandTarget> for wit_manifest::CommandTarget {
            fn from(t: CommandTarget) -> Self {
                match t {
                    CommandTarget::None => Self::None,
                    CommandTarget::Item => Self::Item,
                    CommandTarget::Day => Self::Day,
                }
            }
        }

        impl From<wit_manifest::CommandTarget> for CommandTarget {
            fn from(t: wit_manifest::CommandTarget) -> Self {
                match t {
                    wit_manifest::CommandTarget::None => Self::None,
                    wit_manifest::CommandTarget::Item => Self::Item,
                    wit_manifest::CommandTarget::Day => Self::Day,
                }
            }
        }

        impl From<CommandDef> for wit_manifest::CommandDef {
            fn from(c: CommandDef) -> Self {
                wit_manifest::CommandDef {
                    id: c.id,
                    label: c.label,
                    keywords: c.keywords,
                    target: c.target.into(),
                }
            }
        }

        impl From<wit_manifest::CommandDef> for CommandDef {
            fn from(c: wit_manifest::CommandDef) -> Self {
                CommandDef {
                    id: c.id,
                    label: c.label,
                    keywords: c.keywords,
                    target: c.target.into(),
                }
            }
        }

        impl From<Info> for wit_manifest::Info {
            fn from(i: Info) -> Self {
                wit_manifest::Info {
                    id: i.id,
                    name: i.name,
                    version: i.version,
                    item_types: vec(i.item_types),
                    extensions: vec(i.extensions),
                    settings: vec(i.settings),
                    history: i.history.into(),
                    permissions: i.permissions,
                    hooks: vec(i.hooks),
                    collections: vec(i.collections),
                    reads: i.reads,
                    parse_keywords: i.parse_keywords,
                    commands: vec(i.commands),
                }
            }
        }

        impl TryFrom<wit_manifest::Info> for Info {
            type Error = ConvertError;

            fn try_from(i: wit_manifest::Info) -> Result<Self, ConvertError> {
                Ok(Info {
                    id: i.id,
                    name: i.name,
                    version: i.version,
                    item_types: try_vec(i.item_types)?,
                    extensions: try_vec(i.extensions)?,
                    settings: try_vec(i.settings)?,
                    history: i.history.into(),
                    permissions: i.permissions,
                    hooks: vec(i.hooks),
                    collections: try_vec(i.collections)?,
                    reads: i.reads,
                    parse_keywords: i.parse_keywords,
                    commands: vec(i.commands),
                })
            }
        }

        // ---- extension, planner, rules, stats ----

        impl From<Attachment> for wit_ext::Attachment {
            fn from(a: Attachment) -> Self {
                wit_ext::Attachment {
                    label: a.label,
                    span: span_to_wit(a.span),
                }
            }
        }

        impl From<wit_ext::Attachment> for Attachment {
            fn from(a: wit_ext::Attachment) -> Self {
                Attachment {
                    label: a.label,
                    span: span_to_sdk(a.span),
                }
            }
        }

        impl From<Mode> for wit_planner::Mode {
            fn from(m: Mode) -> Self {
                match m {
                    Mode::Ghost => Self::Ghost,
                    Mode::Standing => Self::Standing,
                }
            }
        }

        impl From<wit_planner::Mode> for Mode {
            fn from(m: wit_planner::Mode) -> Self {
                match m {
                    wit_planner::Mode::Ghost => Self::Ghost,
                    wit_planner::Mode::Standing => Self::Standing,
                }
            }
        }

        impl From<Proposal> for wit_planner::Proposal {
            fn from(p: Proposal) -> Self {
                wit_planner::Proposal {
                    key: p.key,
                    type_id: p.type_id,
                    title: p.title,
                    date: p.date.to_string(),
                    planned: span_to_wit(p.planned),
                    plan: vec(p.plan),
                    reason: p.reason,
                    mode: p.mode.into(),
                }
            }
        }

        impl TryFrom<wit_planner::Proposal> for Proposal {
            type Error = ConvertError;

            fn try_from(p: wit_planner::Proposal) -> Result<Self, ConvertError> {
                Ok(Proposal {
                    key: p.key,
                    type_id: p.type_id,
                    title: p.title,
                    date: date(&p.date)?,
                    planned: span_to_sdk(p.planned),
                    plan: try_vec(p.plan)?,
                    reason: p.reason,
                    mode: p.mode.into(),
                })
            }
        }

        impl From<Severity> for wit_rules::Severity {
            fn from(s: Severity) -> Self {
                match s {
                    Severity::Info => Self::Info,
                    Severity::Warn => Self::Warn,
                    Severity::Conflict => Self::Conflict,
                }
            }
        }

        impl From<wit_rules::Severity> for Severity {
            fn from(s: wit_rules::Severity) -> Self {
                match s {
                    wit_rules::Severity::Info => Self::Info,
                    wit_rules::Severity::Warn => Self::Warn,
                    wit_rules::Severity::Conflict => Self::Conflict,
                }
            }
        }

        impl From<Subject> for wit_rules::Subject {
            fn from(s: Subject) -> Self {
                match s {
                    Subject::Item(id) => Self::Item(id),
                    Subject::Day(d) => Self::Day(d.to_string()),
                    Subject::Plugin => Self::Plugin,
                }
            }
        }

        impl TryFrom<wit_rules::Subject> for Subject {
            type Error = ConvertError;

            fn try_from(s: wit_rules::Subject) -> Result<Self, ConvertError> {
                Ok(match s {
                    wit_rules::Subject::Item(id) => Self::Item(id),
                    wit_rules::Subject::Day(d) => Self::Day(date(&d)?),
                    wit_rules::Subject::Plugin => Self::Plugin,
                })
            }
        }

        impl From<FieldRef> for wit_rules::FieldRef {
            fn from(f: FieldRef) -> Self {
                wit_rules::FieldRef {
                    key: f.key,
                    row: f.row,
                }
            }
        }

        impl From<wit_rules::FieldRef> for FieldRef {
            fn from(f: wit_rules::FieldRef) -> Self {
                FieldRef {
                    key: f.key,
                    row: f.row,
                }
            }
        }

        impl From<Warning> for wit_rules::Warning {
            fn from(w: Warning) -> Self {
                wit_rules::Warning {
                    subject: w.subject.into(),
                    field: opt(w.field),
                    severity: w.severity.into(),
                    message: w.message,
                }
            }
        }

        impl TryFrom<wit_rules::Warning> for Warning {
            type Error = ConvertError;

            fn try_from(w: wit_rules::Warning) -> Result<Self, ConvertError> {
                Ok(Warning {
                    subject: w.subject.try_into()?,
                    field: opt(w.field),
                    severity: w.severity.into(),
                    message: w.message,
                })
            }
        }

        impl From<Stat> for wit_stats::Stat {
            fn from(s: Stat) -> Self {
                wit_stats::Stat {
                    label: s.label,
                    value: s.value,
                }
            }
        }

        impl From<wit_stats::Stat> for Stat {
            fn from(s: wit_stats::Stat) -> Self {
                Stat {
                    label: s.label,
                    value: s.value,
                }
            }
        }

        impl From<ViewKind> for wit_stats::ViewKind {
            fn from(k: ViewKind) -> Self {
                match k {
                    ViewKind::Day => Self::Day,
                    ViewKind::Week => Self::Week,
                    ViewKind::Month => Self::Month,
                }
            }
        }

        impl From<wit_stats::ViewKind> for ViewKind {
            fn from(k: wit_stats::ViewKind) -> Self {
                match k {
                    wit_stats::ViewKind::Day => Self::Day,
                    wit_stats::ViewKind::Week => Self::Week,
                    wit_stats::ViewKind::Month => Self::Month,
                }
            }
        }

        impl From<View> for wit_stats::View {
            fn from(v: View) -> Self {
                wit_stats::View {
                    kind: v.kind.into(),
                    start: v.start.to_string(),
                    end: v.end.to_string(),
                }
            }
        }

        impl TryFrom<wit_stats::View> for View {
            type Error = ConvertError;

            fn try_from(v: wit_stats::View) -> Result<Self, ConvertError> {
                Ok(View {
                    kind: v.kind.into(),
                    start: date(&v.start)?,
                    end: date(&v.end)?,
                })
            }
        }

        // ---- validator, migrate ----

        impl From<Owner> for wit_validator::Owner {
            fn from(o: Owner) -> Self {
                match o {
                    Owner::ItemType(id) => Self::ItemType(id),
                    Owner::Extension(id) => Self::Extension(id),
                    Owner::Setting => Self::Setting,
                    Owner::Collection(id) => Self::Collection(id),
                }
            }
        }

        impl From<wit_validator::Owner> for Owner {
            fn from(o: wit_validator::Owner) -> Self {
                match o {
                    wit_validator::Owner::ItemType(id) => Self::ItemType(id),
                    wit_validator::Owner::Extension(id) => Self::Extension(id),
                    wit_validator::Owner::Setting => Self::Setting,
                    wit_validator::Owner::Collection(id) => Self::Collection(id),
                }
            }
        }

        impl From<Problem> for wit_validator::Problem {
            fn from(p: Problem) -> Self {
                wit_validator::Problem {
                    row: p.row,
                    column: p.column,
                    message: p.message,
                }
            }
        }

        impl From<wit_validator::Problem> for Problem {
            fn from(p: wit_validator::Problem) -> Self {
                Problem {
                    row: p.row,
                    column: p.column,
                    message: p.message,
                }
            }
        }

        impl From<Stored> for wit_migrate::Stored {
            fn from(s: Stored) -> Self {
                wit_migrate::Stored {
                    owner: s.owner.into(),
                    key: s.key,
                    value: s.value.into(),
                }
            }
        }

        impl TryFrom<wit_migrate::Stored> for Stored {
            type Error = ConvertError;

            fn try_from(s: wit_migrate::Stored) -> Result<Self, ConvertError> {
                Ok(Stored {
                    owner: s.owner.into(),
                    key: s.key,
                    value: s.value.try_into()?,
                })
            }
        }

        // ---- parser ----

        impl From<CoreReading> for wit_parser::CoreReading {
            fn from(c: CoreReading) -> Self {
                wit_parser::CoreReading {
                    date: c.date.to_string(),
                    planned: c.planned.map(span_to_wit),
                    words: c.words,
                }
            }
        }

        impl TryFrom<wit_parser::CoreReading> for CoreReading {
            type Error = ConvertError;

            fn try_from(c: wit_parser::CoreReading) -> Result<Self, ConvertError> {
                Ok(CoreReading {
                    date: date(&c.date)?,
                    planned: c.planned.map(span_to_sdk),
                    words: c.words,
                })
            }
        }

        impl From<ParseInput> for wit_parser::ParseInput {
            fn from(p: ParseInput) -> Self {
                wit_parser::ParseInput {
                    text: p.text,
                    today: p.today.to_string(),
                    now: p.now,
                    selected: p.selected.to_string(),
                    core: p.core.into(),
                    settings: vec(p.settings),
                }
            }
        }

        impl TryFrom<wit_parser::ParseInput> for ParseInput {
            type Error = ConvertError;

            fn try_from(p: wit_parser::ParseInput) -> Result<Self, ConvertError> {
                Ok(ParseInput {
                    text: p.text,
                    today: date(&p.today)?,
                    now: p.now,
                    selected: date(&p.selected)?,
                    core: p.core.try_into()?,
                    settings: try_vec(p.settings)?,
                })
            }
        }

        impl From<Reading> for wit_parser::Reading {
            fn from(r: Reading) -> Self {
                wit_parser::Reading {
                    score: r.score,
                    type_id: r.type_id,
                    title: r.title,
                    date: r.date.to_string(),
                    planned: r.planned.map(span_to_wit),
                    plan: vec(r.plan),
                    summary: r.summary,
                }
            }
        }

        impl TryFrom<wit_parser::Reading> for Reading {
            type Error = ConvertError;

            fn try_from(r: wit_parser::Reading) -> Result<Self, ConvertError> {
                Ok(Reading {
                    score: r.score,
                    type_id: r.type_id,
                    title: r.title,
                    date: date(&r.date)?,
                    planned: r.planned.map(span_to_sdk),
                    plan: try_vec(r.plan)?,
                    summary: r.summary,
                })
            }
        }

        // ---- commands ----

        impl From<Invocation> for wit_commands::Invocation {
            fn from(i: Invocation) -> Self {
                wit_commands::Invocation {
                    command: i.command,
                    item: opt(i.item),
                    day: i.day.map(|d| d.to_string()),
                    ctx: i.ctx.into(),
                }
            }
        }

        impl TryFrom<wit_commands::Invocation> for Invocation {
            type Error = ConvertError;

            fn try_from(i: wit_commands::Invocation) -> Result<Self, ConvertError> {
                Ok(Invocation {
                    command: i.command,
                    item: try_opt(i.item)?,
                    day: i.day.as_deref().map(date).transpose()?,
                    ctx: i.ctx.try_into()?,
                })
            }
        }

        impl From<Edit> for wit_commands::Edit {
            fn from(e: Edit) -> Self {
                match e {
                    Edit::SetField(f) => Self::SetField(wit_commands::FieldEdit {
                        item_id: f.item_id,
                        phase: f.phase.into(),
                        field: f.field.into(),
                    }),
                    Edit::ClearField(f) => Self::ClearField(wit_commands::FieldClear {
                        item_id: f.item_id,
                        phase: f.phase.into(),
                        key: f.key,
                    }),
                    Edit::SetSetting(f) => Self::SetSetting(f.into()),
                    Edit::ClearSetting(key) => Self::ClearSetting(key),
                    Edit::PutEntry(p) => Self::PutEntry(wit_commands::EntryPut {
                        collection: p.collection,
                        key: p.key,
                        fields: vec(p.fields),
                    }),
                    Edit::DeleteEntry(d) => Self::DeleteEntry(wit_commands::EntryDelete {
                        collection: d.collection,
                        key: d.key,
                    }),
                    Edit::CreateItem(p) => Self::CreateItem(p.into()),
                    Edit::LogActual(a) => Self::LogActual(wit_commands::ActualEdit {
                        item_id: a.item_id,
                        actual: span_to_wit(a.actual),
                    }),
                }
            }
        }

        impl TryFrom<wit_commands::Edit> for Edit {
            type Error = ConvertError;

            fn try_from(e: wit_commands::Edit) -> Result<Self, ConvertError> {
                Ok(match e {
                    wit_commands::Edit::SetField(f) => Self::SetField(FieldEdit {
                        item_id: f.item_id,
                        phase: f.phase.into(),
                        field: f.field.try_into()?,
                    }),
                    wit_commands::Edit::ClearField(f) => Self::ClearField(FieldClear {
                        item_id: f.item_id,
                        phase: f.phase.into(),
                        key: f.key,
                    }),
                    wit_commands::Edit::SetSetting(f) => Self::SetSetting(f.try_into()?),
                    wit_commands::Edit::ClearSetting(key) => Self::ClearSetting(key),
                    wit_commands::Edit::PutEntry(p) => Self::PutEntry(EntryPut {
                        collection: p.collection,
                        key: p.key,
                        fields: try_vec(p.fields)?,
                    }),
                    wit_commands::Edit::DeleteEntry(d) => Self::DeleteEntry(EntryDelete {
                        collection: d.collection,
                        key: d.key,
                    }),
                    wit_commands::Edit::CreateItem(p) => Self::CreateItem(p.try_into()?),
                    wit_commands::Edit::LogActual(a) => Self::LogActual(ActualEdit {
                        item_id: a.item_id,
                        actual: span_to_sdk(a.actual),
                    }),
                })
            }
        }

        impl From<Prepared> for wit_commands::Prepared {
            fn from(p: Prepared) -> Self {
                wit_commands::Prepared {
                    summary: p.summary,
                    details: p.details,
                    edits: vec(p.edits),
                }
            }
        }

        impl TryFrom<wit_commands::Prepared> for Prepared {
            type Error = ConvertError;

            fn try_from(p: wit_commands::Prepared) -> Result<Self, ConvertError> {
                Ok(Prepared {
                    summary: p.summary,
                    details: p.details,
                    edits: try_vec(p.edits)?,
                })
            }
        }
    };
}
