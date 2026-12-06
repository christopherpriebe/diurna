//! The version line of the Settings screen names the plugin API the SDK
//! speaks (`ui_version_line_names_the_sdk_contract_version`).

/// The UI's `PLUGIN_API_VERSION` constant, read from its source.
const SETTINGS_SCREEN: &str = include_str!("../../../../app/ui/src/components/SettingsScreen.tsx");

#[test]
fn ui_version_line_names_the_sdk_contract_version() {
    let ui = SETTINGS_SCREEN
        .lines()
        .find_map(|l| l.strip_prefix("export const PLUGIN_API_VERSION = \""))
        .and_then(|rest| rest.strip_suffix("\";"))
        .expect("the UI declares PLUGIN_API_VERSION");
    // `0.2.0` is the contract version; the UI shows major.minor.
    let mut parts = diurna_sdk::CONTRACT_VERSION.split('.');
    let major_minor = format!(
        "{}.{}",
        parts.next().expect("major"),
        parts.next().expect("minor")
    );
    assert_eq!(ui, major_minor);
}
