//! The 0.2 conversions: the SDK's `wit_convert!` expanded over the types
//! `wasmtime::component::bindgen!` generates for `wit/diurna-plugin.wit`.
//!
//! Every type has `From<Sdk> for Wit` and `From<Wit> for Sdk` (`TryFrom` where
//! a `date` is inside); the host uses the first direction for what it sends
//! (items, contexts, settings, views, owners, stored values) and the second for
//! what a plugin returns (manifests, attachments, proposals, warnings, stats,
//! problems, upgraded values). The parser and command types are converted
//! too, for the `parse` and command hooks.

// The macro defines the helpers of every direction; the host uses some, and
// the generated names are not part of any API, so the allow covers only them.
mod generated {
    #![allow(dead_code, unused_imports)]

    use diurna_sdk::{
        ActualEdit, Attachment, Cell, CellKind, CellValue, Collection, CollectionDef, ColumnDef,
        CommandDef, CommandTarget, Context, CoreReading, Date, DurationPrecision, DurationSpec,
        Edit, Entry, EntryDelete, EntryPut, ExtensionDef, Field, FieldClear, FieldDef, FieldEdit,
        FieldKind, FieldRef, FieldValue, HistoryRange, HistoryRequest, Hook, Info, Invocation,
        Item, ItemType, Layer, Mode, NumberSpec, Owner, ParseInput, Phase, PluginData, Prepared,
        Problem, Proposal, Reading, Row, RowsSpec, Segment, Severity, Span, Stat, Stored, Subject,
        TextSpec, View, ViewKind, Warning,
    };

    use crate::wasm::bindings::v02::diurna::plugin::{host, types as wit_types};
    use crate::wasm::bindings::v02::exports::diurna::plugin::{
        commands as wit_commands, extension as wit_ext, manifest as wit_manifest,
        migrate as wit_migrate, parser as wit_parser, planner as wit_planner, rules as wit_rules,
        stats as wit_stats, validator as wit_validator,
    };
    use crate::wasm::convert::ConvertError;
    use crate::Level;

    diurna_sdk::wit_convert!();
}

use crate::wasm::bindings::v02::diurna::plugin::host;
use crate::Level;

/// The host-side log level of a `host.log` call.
pub(crate) fn level_to_sdk(l: host::Level) -> Level {
    match l {
        host::Level::Debug => Level::Debug,
        host::Level::Info => Level::Info,
        host::Level::Warn => Level::Warn,
        host::Level::Error => Level::Error,
    }
}

#[cfg(test)]
mod tests {
    use diurna_sdk::{
        CellKind, CellValue, Collection, ColumnDef, Context, Date, Entry, Field, FieldDef,
        FieldRef, FieldValue, Hook, Info, Item, Kind, Owner, Problem, Row, Segment, Span, Stored,
        Subject, View, ViewKind, Warning,
    };

    use super::*;
    use crate::wasm::bindings::v02::diurna::plugin::types as wit_types;
    use crate::wasm::bindings::v02::exports::diurna::plugin::{
        manifest as wit_manifest, migrate as wit_migrate, rules as wit_rules, stats as wit_stats,
        validator as wit_validator,
    };
    use crate::wasm::convert::ConvertError;

    fn day() -> Date {
        Date::new(2026, 10, 13).unwrap()
    }

    #[test]
    fn wasm_convert_v02_values_of_every_kind_round_trip() {
        let rows = FieldValue::Rows(vec![Row::new()
            .cell("name", CellValue::Text("gym".into()))
            .cell("days", CellValue::Choices(vec!["mon".into()]))
            .cell("at", CellValue::Time(1440))
            .cell(
                "steps",
                CellValue::Segments(vec![Segment {
                    label: "pack".into(),
                    minutes: 10,
                }]),
            )]);
        for value in [
            FieldValue::Number(1.5),
            FieldValue::Text("t".into()),
            FieldValue::Duration(340),
            FieldValue::Choice("c".into()),
            FieldValue::Choices(vec!["a".into(), "b".into()]),
            FieldValue::Flag(true),
            FieldValue::Day(day()),
            FieldValue::Time(-5),
            FieldValue::Segments(vec![]),
            FieldValue::Ref("k".into()),
            rows,
        ] {
            let field = Field::new("k", value);
            let back = Field::try_from(wit_types::Field::from(field.clone())).unwrap();
            assert_eq!(back, field);
        }
    }

    #[test]
    fn wasm_convert_v02_a_malformed_date_is_a_convert_error() {
        let bad = wit_types::Field {
            key: "k".into(),
            value: wit_types::FieldValue::Day("tomorrow".into()),
        };
        assert_eq!(
            Field::try_from(bad),
            Err(ConvertError("tomorrow".to_owned()))
        );
        let in_a_row = wit_types::Field {
            key: "k".into(),
            value: wit_types::FieldValue::Rows(vec![wit_types::Row {
                cells: vec![wit_types::Cell {
                    key: "d".into(),
                    value: wit_types::CellValue::Day("13/10".into()),
                }],
            }]),
        };
        assert_eq!(
            Field::try_from(in_a_row),
            Err(ConvertError("13/10".to_owned()))
        );
    }

    #[test]
    fn wasm_convert_v02_context_keeps_dismissed_collections_and_settings() {
        let mut ctx = Context::new(
            day(),
            600,
            day().add_days(7).unwrap(),
            vec![Item::new("i", "t/x", "T", day(), Span::new(60, 90))],
            vec![Field::new("rows", FieldValue::Rows(vec![Row::new()]))],
        );
        ctx.dismissed = vec!["newest".into(), "older".into()];
        ctx.collections = vec![Collection {
            id: "t/levels".into(),
            entries: vec![Entry {
                key: "e1".into(),
                fields: vec![Field::new("name", FieldValue::Text("x".into()))],
            }],
            complete: false,
        }];
        let wit = wit_types::Context::from(ctx.clone());
        assert_eq!(wit.dismissed, ["newest", "older"]);
        assert_eq!(wit.collections[0].entries[0].key, "e1");
        assert!(!wit.collections[0].complete);
        assert_eq!(Context::try_from(wit).unwrap(), ctx);
    }

    #[test]
    fn wasm_convert_v02_warnings_keep_subject_and_field_ref() {
        let wit = |subject, field| wit_rules::Warning {
            subject,
            field,
            severity: wit_rules::Severity::Warn,
            message: "m".into(),
        };
        let item = Warning::try_from(wit(
            wit_rules::Subject::Item("i1".into()),
            Some(wit_rules::FieldRef {
                key: "climbs".into(),
                row: Some(2),
            }),
        ))
        .unwrap();
        assert_eq!(item.subject, Subject::Item("i1".into()));
        assert_eq!(item.field, Some(FieldRef::row("climbs", 2)));
        let on_day = Warning::try_from(wit(wit_rules::Subject::Day("2026-10-13".into()), None));
        assert_eq!(on_day.unwrap().subject, Subject::Day(day()));
        let plugin = Warning::try_from(wit(wit_rules::Subject::Plugin, None)).unwrap();
        assert_eq!(plugin.subject, Subject::Plugin);
        assert_eq!(
            Warning::try_from(wit(wit_rules::Subject::Day("soon".into()), None)),
            Err(ConvertError("soon".to_owned()))
        );
    }

    #[test]
    fn wasm_convert_v02_manifests_keep_hooks_ranges_defaults_and_columns() {
        let info = Info::new("p", "P", "1.0.0")
            .hooks([Hook::Plan, Hook::Validate, Hook::Upgrade])
            .history(["p/x", "*"], 3, 4)
            .history_range(["core/event"], 1, 0)
            .setting(
                FieldDef::setting(
                    "presets",
                    Kind::rows()
                        .column(ColumnDef::new("name", CellKind::text()).required())
                        .column(ColumnDef::new("before", CellKind::Segments))
                        .unique(["name"])
                        .max_rows(20),
                )
                .help("Named chains"),
            )
            .setting(FieldDef::setting("at", Kind::time()).default(FieldValue::Time(480)))
            .parse_keywords(["gym"]);
        let back = Info::try_from(wit_manifest::Info::from(info.clone())).unwrap();
        assert_eq!(back, info);
        assert_eq!(back.hooks, [Hook::Plan, Hook::Validate, Hook::Upgrade]);
        assert_eq!(back.history.ranges.len(), 2);
    }

    #[test]
    fn wasm_convert_v02_views_owners_and_stored_values_go_down_and_problems_come_up() {
        let view = View {
            kind: ViewKind::Month,
            start: day(),
            end: day().add_days(30).unwrap(),
        };
        let wit = wit_stats::View::from(view);
        assert!(matches!(wit.kind, wit_stats::ViewKind::Month));
        assert_eq!(
            (wit.start.as_str(), wit.end.as_str()),
            ("2026-10-13", "2026-11-12")
        );

        for owner in [
            Owner::ItemType("p/x".into()),
            Owner::Extension("p/e".into()),
            Owner::Setting,
            Owner::Collection("p/c".into()),
        ] {
            assert_eq!(
                Owner::from(wit_validator::Owner::from(owner.clone())),
                owner
            );
        }
        let stored = Stored {
            owner: Owner::Setting,
            key: "presets".into(),
            value: FieldValue::Text("[]".into()),
        };
        let down = wit_migrate::Stored::from(stored.clone());
        assert_eq!(Stored::try_from(down).unwrap(), stored);

        let problem = Problem::from(wit_validator::Problem {
            row: Some(1),
            column: Some("name".into()),
            message: "taken".into(),
        });
        assert_eq!(problem, Problem::cell(1, "name", "taken"));
    }

    #[test]
    fn wasm_convert_v02_log_levels_map_one_to_one() {
        assert_eq!(level_to_sdk(host::Level::Debug), Level::Debug);
        assert_eq!(level_to_sdk(host::Level::Info), Level::Info);
        assert_eq!(level_to_sdk(host::Level::Warn), Level::Warn);
        assert_eq!(level_to_sdk(host::Level::Error), Level::Error);
    }
}
