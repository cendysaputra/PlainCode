//! PlainCode: explain selected code line by line in plain Indonesian.

mod commands;
mod hotkey;
mod lang;
mod llm;
mod secrets;
mod selection;
mod settings;
mod tray;
mod window;

use tauri::{AppHandle, Emitter, Manager, WindowEvent};
use tauri_plugin_global_shortcut::ShortcutState;

use commands::{
    AppState, Captured, CAPTURED_EVENT, CAPTURE_FAILED_EVENT, EXPLAIN_AGAIN_EVENT,
    NOTHING_SELECTED_EVENT,
};

/// The shortcut fired. If PlainCode itself has focus, explain the code in
/// its box again; otherwise copy the selection from the app in front.
fn on_hotkey(app: AppHandle) {
    if window::is_focused(&app) {
        let _ = app.emit(EXPLAIN_AGAIN_EVENT, ());
        return;
    }
    // Copying waits on other apps, so keep it off the event loop.
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let settings = state.settings();
        let result = selection::capture(settings.restore_clipboard);
        window::show(&app, settings.follow_cursor);
        match result {
            Ok(Some(code)) => {
                let captured = Captured::new(code);
                *state.last_capture.lock().expect("capture lock") = Some(captured.clone());
                let _ = app.emit(CAPTURED_EVENT, captured);
            }
            Ok(None) => {
                let _ = app.emit(NOTHING_SELECTED_EVENT, ());
            }
            Err(message) => {
                log::warn!("selection capture failed: {message}");
                let _ = app.emit(CAPTURE_FAILED_EVENT, message);
            }
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Must be first: a second launch just shows the running window.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            window::show(app, false);
        }))
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .build(),
        )
        .plugin(tauri_plugin_opener::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        on_hotkey(app.clone());
                    }
                })
                .build(),
        )
        .setup(|app| {
            let config_dir = app.path().app_config_dir()?;
            let state = AppState::new(settings::settings_path(&config_dir));
            let current = state.settings();
            if let Err(e) = hotkey::register(app.handle(), &current.hotkey) {
                log::warn!("hotkey not registered: {e}");
                *state.hotkey_error.lock().expect("hotkey lock") = Some(e);
            }
            app.manage(state);
            tray::create(app.handle(), &current.hotkey)?;
            if let Some(w) = window::main_window(app.handle()) {
                let _ = w.set_always_on_top(current.always_on_top);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing hides to the tray; "Keluar" in the tray menu quits.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::explain,
            commands::cancel_explain,
            commands::get_settings,
            commands::save_settings,
            commands::providers,
            commands::save_api_key,
            commands::delete_api_key,
            commands::list_models,
            commands::take_last_capture,
            commands::app_status,
            commands::hide_window,
        ])
        .run(tauri::generate_context!())
        .expect("error while running PlainCode");
}
