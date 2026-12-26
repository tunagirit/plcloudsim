//! PLCloudSim desktop app: the PLCloudSim web app (CPU panel and the
//! virtual PLC, in WebAssembly) in a native window.
//!
//! Engineering apps on this computer, such as the PLCloud desktop app,
//! connect to it at ws://127.0.0.1:7462/bridge. Each WebSocket text frame
//! is one message of the window bridge (docs/app.md): the relay below only
//! passes them between the socket and the web app, which serves them as it
//! serves a client window.

mod relay;

use std::sync::Arc;

use tauri::{Manager, State};

/// Sends a bridge message to a connected client.
#[tauri::command]
fn bridge_send(relay: State<'_, Arc<relay::Relay>>, conn: u64, text: String) {
    relay.send(conn, text);
}

/// Closes a client connection.
#[tauri::command]
fn bridge_close(relay: State<'_, Arc<relay::Relay>>, conn: u64) {
    relay.close(conn);
}

/// Where engineering apps connect, or why they can't (port in use).
#[tauri::command]
fn bridge_address(relay: State<'_, Arc<relay::Relay>>) -> Result<String, String> {
    relay.address()
}

/// Brings the window to the front (a client asks for it).
#[tauri::command]
fn focus_window(app: tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let relay = relay::Relay::start(app.handle().clone());
            app.manage(relay);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            bridge_send,
            bridge_close,
            bridge_address,
            focus_window
        ])
        .run(tauri::generate_context!())
        .expect("error while running PLCloudSim");
}
