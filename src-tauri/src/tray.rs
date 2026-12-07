//! Tray icon: PlainCode keeps running there when the window is hidden.

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter};

use crate::window;

pub const OPEN_SETTINGS_EVENT: &str = "plaincode://open-settings";

pub fn create(app: &AppHandle, hotkey: &str) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Tampilkan PlainCode", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Pengaturan", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Keluar", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &show,
            &settings,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip(format!("PlainCode ({hotkey})"))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => window::show(app, false),
            "settings" => {
                window::show(app, false);
                let _ = app.emit(OPEN_SETTINGS_EVENT, ());
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                window::show(tray.app_handle(), false);
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

/// Keep the tooltip in step with the shortcut.
pub fn set_hotkey(app: &AppHandle, hotkey: &str) {
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_tooltip(Some(format!("PlainCode ({hotkey})")));
    }
}
