//! The main window, created with an initialization script that applies the
//! saved theme before the page's own scripts run.
//!
//! The window is declared in `tauri.conf.json` with `"create": false` and
//! built here during setup, once the store is open and the theme can be read.
//! The UI's stylesheet is only loaded after its JavaScript starts, so without
//! the script a forced light or dark theme would flash the system theme for a
//! frame.

use tauri::{AppHandle, Runtime, WebviewWindow, WebviewWindowBuilder};

use crate::api::{DEFAULT_THEME, THEMES};

/// The script that makes `mode` the theme before first paint: it records the
/// mode as `window.__DIURNA_THEME__` (the UI reads it at start-up, ahead of
/// `localStorage`) and sets `<html data-theme>` for `light` and `dark`, as soon
/// as the document element exists. Any value that is not a known mode is
/// treated as `system`, so nothing but a fixed word is ever put in the script.
pub fn theme_script(mode: &str) -> String {
    let mode = if THEMES.contains(&mode) {
        mode
    } else {
        DEFAULT_THEME
    };
    format!(
        "(function(){{var m=\"{mode}\";window.__DIURNA_THEME__=m;\
         function a(){{if(m===\"light\"||m===\"dark\")document.documentElement.setAttribute(\"data-theme\",m)}}\
         if(document.documentElement)a();\
         else new MutationObserver(function(_,o){{if(document.documentElement){{a();o.disconnect()}}}}).observe(document,{{childList:true}})}})();"
    )
}

/// Builds the window labelled `main` in `tauri.conf.json` with the theme script.
///
/// # Errors
///
/// Fails if the configuration declares no `main` window or the webview cannot be
/// created.
pub fn open_main_window<R: Runtime>(
    app: &AppHandle<R>,
    theme: &str,
) -> tauri::Result<WebviewWindow<R>> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == "main")
        .ok_or(tauri::Error::WindowNotFound)?;
    WebviewWindowBuilder::from_config(app, config)?
        .initialization_script(theme_script(theme))
        .build()
}
