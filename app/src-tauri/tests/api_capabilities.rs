//! What the main window may ask of Tauri itself (`api_capabilities_*`).
//!
//! The app's own commands need no permission, but the UI listens to the
//! `plugins:update` event with Tauri's event plugin, and that call is checked
//! against the capability of the window. The mock context of the other tests
//! has no capabilities, so this one builds the app with the real context
//! (`tauri.conf.json` and `capabilities/`), the way `run` does.
//!
//! Without the permission the UI's `listen` is rejected, the UI never hears of
//! a recompute and keeps what the one read at start-up gave it: overhead,
//! sleep and warnings computed afterwards (a window the plugins had not yet
//! computed, an edit) never reach the grid.

use serde_json::{json, Value};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{get_ipc_response, mock_builder, INVOKE_KEY};
use tauri::webview::InvokeRequest;
use tauri::WebviewWindowBuilder;

/// Sends `plugin:event|<command>` from the main window with the real
/// capabilities and returns its result or rejection.
fn event_plugin(command: &str, args: Value) -> Result<Value, Value> {
    let app = mock_builder()
        .build(tauri::generate_context!())
        .expect("the app builds with its real context");
    let webview = WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .expect("the main window");
    let request = InvokeRequest {
        cmd: format!("plugin:event|{command}"),
        callback: CallbackFn(0),
        error: CallbackFn(1),
        url: if cfg!(any(windows, target_os = "android")) {
            "http://tauri.localhost"
        } else {
            "tauri://localhost"
        }
        .parse()
        .expect("origin URL"),
        body: InvokeBody::Json(args),
        headers: Default::default(),
        invoke_key: INVOKE_KEY.to_string(),
    };
    get_ipc_response(&webview, request)
        .map(|body| body.deserialize::<Value>().expect("JSON response"))
}

#[test]
fn api_capabilities_the_main_window_may_listen_to_plugin_updates() {
    let listened = event_plugin(
        "listen",
        json!({ "event": "plugins:update", "target": { "kind": "Any" }, "handler": 7 }),
    );
    assert!(
        listened.is_ok(),
        "the UI could not subscribe to plugins:update: {listened:?}"
    );
}

#[test]
fn api_capabilities_the_main_window_may_stop_listening() {
    let stopped = event_plugin(
        "unlisten",
        json!({ "event": "plugins:update", "eventId": 7 }),
    );
    assert!(
        stopped.is_ok(),
        "the UI could not unsubscribe from plugins:update: {stopped:?}"
    );
}

/// The grant stays minimal, and the check above is live in this test: the
/// window may not send events, which `core:event:default` would allow.
#[test]
fn api_capabilities_the_main_window_may_not_emit_events() {
    let emitted = event_plugin(
        "emit",
        json!({ "event": "plugins:update", "payload": null }),
    );
    let refusal = emitted.expect_err("emitting is not granted");
    assert!(
        refusal.to_string().contains("not allowed"),
        "refused for another reason: {refusal}"
    );
}
