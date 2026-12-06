//! The main window's initialization script (the part of `window` that runs
//! without a webview).

use diurna_app::window::theme_script;

#[test]
fn api_theme_script_sets_the_attribute_before_the_page_exists() {
    let dark = theme_script("dark");
    assert!(dark.contains(r#"var m="dark""#), "{dark}");
    assert!(dark.contains("__DIURNA_THEME__"));
    assert!(dark.contains("setAttribute(\"data-theme\""));
    assert!(theme_script("light").contains(r#"var m="light""#));
    // Anything else is the system mode, which leaves the attribute alone.
    assert!(theme_script("system").contains(r#"var m="system""#));
    assert!(theme_script("\"; alert(1); //").contains(r#"var m="system""#));
}
