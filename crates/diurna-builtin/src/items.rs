//! The built-in plugin `core` ("Events and blocks"): the two item kinds the
//! calendar starts with.
//!
//! It declares the two item types and one plan field, [`BLOCK_OPEN_FIELD`]
//! ("Open for todos") on `core/block`. It implements no hooks, so every hook
//! keeps its default (no attachments, proposals, warnings or stats). The
//! field is read by the todo fill in the store, not by the plugin.
//!
//! The module is called `items` because the plugin's id is `core` ([`PLUGIN_ID`])
//! and a module named `core` would shadow the language's `core` crate.
//!
//! # Examples
//!
//! ```
//! use diurna_builtin::items::{CoreItems, PLUGIN_ID};
//! use diurna_sdk::Plugin;
//!
//! let info = CoreItems::manifest();
//! assert_eq!(info.id, PLUGIN_ID);
//! let ids: Vec<_> = info.item_types.iter().map(|t| t.id.as_str()).collect();
//! assert_eq!(ids, ["core/event", "core/block"]);
//! ```

use diurna_core::builtin::{BLOCK_LOCAL_ID, CORE_PLUGIN_ID, EVENT_LOCAL_ID};
use diurna_core::tasks;
use diurna_sdk::prelude::*;

/// Id of the plugin.
pub const PLUGIN_ID: &str = CORE_PLUGIN_ID;

/// Key of the plan field of `core/block` that marks a block as open for
/// todos: when it is on, Diurna may fill the block with todos that have an
/// estimate. The store reads it from the block's plan fields, per series or
/// per day (a missing value is off).
///
/// The value is defined in `diurna_core::tasks`, where the store can reach it
/// (the store cannot depend on the built-ins).
pub const BLOCK_OPEN_FIELD: &str = tasks::BLOCK_OPEN_FIELD;

// The Ink UI ignores manifest colours for the core types and draws them with
// its own theme. These values (the prototype's `--event` and `--block`) are a
// fallback for other views that only have the manifest.

/// Manifest colour of events.
const COLOR_EVENT: &str = "#3553F0";
/// Manifest colour of task blocks.
const COLOR_BLOCK: &str = "#0C8F6E";

/// The plugin declaring the item types `core/event` (fixed commitments, 60
/// minutes by default) and `core/block` (time set aside for work, 90 minutes
/// by default, with the plan flag [`BLOCK_OPEN_FIELD`]).
pub struct CoreItems;

impl Plugin for CoreItems {
    // No hooks, so no `upgrade`. A built-in that gains one must bump its version when it
    // changes: the host runs an `upgrade` once per recorded version (`upgraded:<id>`).
    const HOOKS: &'static [Hook] = &[];

    fn describe() -> Info {
        Info::new(PLUGIN_ID, "Events and blocks", env!("CARGO_PKG_VERSION"))
            .item_type(
                ItemType::new(EVENT_LOCAL_ID, "Event", COLOR_EVENT)
                    .layer(Layer::Block)
                    .default_minutes(60),
            )
            .item_type(
                ItemType::new(BLOCK_LOCAL_ID, "Task block", COLOR_BLOCK)
                    .layer(Layer::Block)
                    .default_minutes(90)
                    .field_def(
                        FieldDef::new(BLOCK_OPEN_FIELD, Kind::flag(), Phase::Plan)
                            .label("Open for todos")
                            .help("Diurna may fill this block with todos that have an estimate"),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use diurna_core::builtin::{BLOCK_TYPE_ID, EVENT_TYPE_ID};
    use diurna_core::quick::QuickType;

    #[test]
    fn core_items_hooks_match_the_methods_it_implements() {
        diurna_sdk::testing::assert_hooks_match::<CoreItems>();
    }

    fn item_type<'a>(info: &'a Info, id: &str) -> &'a ItemType {
        info.item_types
            .iter()
            .find(|t| t.id == id)
            .unwrap_or_else(|| panic!("no item type {id}"))
    }

    #[test]
    fn builtin_core_manifest_validates() {
        let info = CoreItems::manifest();
        assert_eq!(info.validate(), Ok(()));
        assert_eq!(info.id, "core");
        assert_eq!(info.name, "Events and blocks");
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
        assert!(info.extensions.is_empty());
        assert!(info.settings.is_empty());
        assert!(info.permissions.is_empty());
    }

    #[test]
    fn builtin_core_types_have_expected_ids_labels_layers_defaults() {
        let info = CoreItems::manifest();
        assert_eq!(info.item_types.len(), 2);

        let event = item_type(&info, "core/event");
        assert_eq!(event.label, "Event");
        assert_eq!(event.color, "#3553F0");
        assert_eq!(event.layer, Layer::Block);
        assert_eq!(event.default_minutes, 60);
        assert!(event.fields.is_empty());

        let block = item_type(&info, "core/block");
        assert_eq!(block.label, "Task block");
        assert_eq!(block.color, "#0C8F6E");
        assert_eq!(block.layer, Layer::Block);
        assert_eq!(block.default_minutes, 90);
        assert_eq!(block.fields.len(), 1);
    }

    #[test]
    fn core_block_declares_open_flag() {
        let info = CoreItems::manifest();
        let block = item_type(&info, "core/block");
        assert_eq!(BLOCK_OPEN_FIELD, "open");
        let [open] = block.fields.as_slice() else {
            panic!("core/block should declare exactly one field");
        };
        assert_eq!(open.key, BLOCK_OPEN_FIELD);
        assert_eq!(open.label, "Open for todos");
        assert_eq!(open.kind, FieldKind::Flag);
        assert_eq!(open.phase, Phase::Plan);
        assert_eq!(
            open.help.as_deref(),
            Some("Diurna may fill this block with todos that have an estimate")
        );
        // Off unless set: a plan field has no default.
        assert_eq!(open.default, None);
        // Events have no fields.
        assert!(item_type(&info, "core/event").fields.is_empty());
    }

    #[test]
    fn builtin_core_hooks_are_defaults() {
        let ctx = Context::new(
            Date::new(2026, 10, 12).unwrap(),
            0,
            Date::new(2026, 10, 26).unwrap(),
            vec![],
            vec![],
        );
        assert_eq!(CoreItems::plan(&ctx), Ok(vec![]));
        assert!(CoreItems::check(&ctx).is_empty());
    }

    #[cfg(feature = "host")]
    #[test]
    fn builtin_core_registers_alongside_another_plugin() {
        use diurna_host::{LogBuffer, NativeRuntime, Registry};

        struct Other;
        impl Plugin for Other {
            const HOOKS: &'static [Hook] = Hook::CLASSIC;

            fn describe() -> Info {
                Info::new("other", "Other", "0.1.0")
                    .item_type(ItemType::new("thing", "Thing", "#fff"))
            }
        }

        let buffer = LogBuffer::default();
        let registry = Registry::new();
        registry
            .register(NativeRuntime::<Other>::with_log_buffer(&buffer).unwrap())
            .unwrap();
        registry
            .register(NativeRuntime::<CoreItems>::with_log_buffer(&buffer).unwrap())
            .unwrap();

        let mut ids: Vec<_> = registry.list().into_iter().map(|s| s.id).collect();
        ids.sort();
        assert_eq!(ids, ["core", "other"]);
        assert_eq!(registry.info("core").unwrap(), CoreItems::manifest());
    }

    #[test]
    fn builtin_core_type_ids_match_the_shared_ids() {
        let info = CoreItems::manifest();
        let ids: Vec<&str> = info.item_types.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, [EVENT_TYPE_ID, BLOCK_TYPE_ID]);
    }

    #[test]
    fn builtin_core_labels_and_durations_match_quick_add() {
        let info = CoreItems::manifest();
        for quick in [QuickType::event(), QuickType::block()] {
            let ty = item_type(&info, &quick.type_id);
            assert_eq!(ty.label, quick.label);
            assert_eq!(
                i64::from(ty.default_minutes),
                i64::from(quick.default_minutes)
            );
        }
    }
}
