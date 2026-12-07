//! PlainCode: explain selected code line by line in plain Indonesian.

// Wired into the app in the next commit.
#[allow(dead_code)]
mod hotkey;
#[allow(dead_code)]
mod lang;
#[allow(dead_code)]
mod llm;
#[allow(dead_code)]
mod secrets;
#[allow(dead_code)]
mod selection;
#[allow(dead_code)]
mod settings;
#[allow(dead_code)]
mod tray;
#[allow(dead_code)]
mod window;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running PlainCode");
}
