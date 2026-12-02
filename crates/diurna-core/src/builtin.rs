//! Ids of the built-in plugins and item types, defined once.
//!
//! The core types `core/event` and `core/block` are declared by the built-in
//! plugin `core` (`diurna-builtin`), parsed by [`quick`](crate::quick), listed
//! by [`slash`](crate::slash) and read by the store's todo fill. The sleep
//! plugin's night type is read by other plugins (D22). Every one of them takes
//! its id from here; the plugin SDK re-exports this module as
//! `diurna_sdk::builtin`.
//!
//! The plugin id is `core` (not `core-events`): see D20. Local ids are what a
//! manifest declares; the SDK qualifies them with the plugin id into the full
//! `type_id`s, which is why each full id is checked against its parts in the
//! tests.

/// Id of the built-in plugin that declares the event and block types.
pub const CORE_PLUGIN_ID: &str = "core";

/// Local id of the event type, as declared in the manifest of [`CORE_PLUGIN_ID`].
pub const EVENT_LOCAL_ID: &str = "event";
/// Local id of the block type, as declared in the manifest of [`CORE_PLUGIN_ID`].
pub const BLOCK_LOCAL_ID: &str = "block";

/// Full `type_id` of the built-in event type (a fixed commitment).
pub const EVENT_TYPE_ID: &str = "core/event";
/// Full `type_id` of the built-in task block type (time set aside for work).
pub const BLOCK_TYPE_ID: &str = "core/block";

/// Id of the built-in sleep plugin.
pub const SLEEP_PLUGIN_ID: &str = "core-sleep";
/// Local id of the night type, as declared in the manifest of [`SLEEP_PLUGIN_ID`].
pub const SLEEP_NIGHT_LOCAL_ID: &str = "night";
/// Full `type_id` of the sleep plugin's night type.
pub const SLEEP_NIGHT_TYPE_ID: &str = "core-sleep/night";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_ids_are_plugin_id_slash_local_id() {
        assert_eq!(EVENT_TYPE_ID, format!("{CORE_PLUGIN_ID}/{EVENT_LOCAL_ID}"));
        assert_eq!(BLOCK_TYPE_ID, format!("{CORE_PLUGIN_ID}/{BLOCK_LOCAL_ID}"));
        assert_eq!(
            SLEEP_NIGHT_TYPE_ID,
            format!("{SLEEP_PLUGIN_ID}/{SLEEP_NIGHT_LOCAL_ID}")
        );
    }
}
