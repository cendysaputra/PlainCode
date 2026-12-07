//! The global shortcut that starts an explanation.

use tauri::AppHandle;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut};

/// Keys that would break normal typing or copying if PlainCode grabbed them.
const RESERVED: [(Modifiers, Code); 6] = [
    (Modifiers::CONTROL, Code::KeyC),
    (Modifiers::CONTROL, Code::KeyV),
    (Modifiers::CONTROL, Code::KeyX),
    (Modifiers::CONTROL, Code::KeyA),
    (Modifiers::CONTROL, Code::KeyZ),
    (Modifiers::CONTROL, Code::KeyS),
];

/// Parse and check a shortcut such as `Ctrl+Alt+E`.
/// Messages are in Indonesian because they are shown in the UI.
pub fn parse(text: &str) -> Result<Shortcut, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Shortcut masih kosong.".into());
    }
    let shortcut: Shortcut = text.parse().map_err(|_| {
        format!("Shortcut \"{text}\" tidak dikenali. Contoh yang benar: Ctrl+Alt+E")
    })?;
    let strong = Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER;
    if !shortcut.mods.intersects(strong) {
        return Err("Shortcut harus memakai Ctrl, Alt atau Win, supaya tidak bentrok dengan mengetik biasa.".into());
    }
    if RESERVED.contains(&(shortcut.mods, shortcut.key)) {
        return Err(format!(
            "{text} sudah dipakai Windows untuk hal lain. Pilih kombinasi lain."
        ));
    }
    Ok(shortcut)
}

/// Replace whatever shortcut is registered with `text`.
pub fn register(app: &AppHandle, text: &str) -> Result<(), String> {
    let shortcut = parse(text)?;
    let manager = app.global_shortcut();
    manager
        .unregister_all()
        .map_err(|e| format!("Gagal melepas shortcut lama: {e}"))?;
    manager.register(shortcut).map_err(|e| {
        format!("Shortcut {text} tidak bisa dipakai, mungkin sudah dipakai aplikasi lain. ({e})")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_common_shortcuts() {
        for ok in [
            "Ctrl+Alt+E",
            "ctrl+shift+space",
            "Alt+F1",
            "Super+Shift+X",
            " Ctrl+Alt+1 ",
        ] {
            assert!(parse(ok).is_ok(), "{ok}");
        }
        let s = parse("Ctrl+Alt+E").unwrap();
        assert_eq!(s.mods, Modifiers::CONTROL | Modifiers::ALT);
        assert_eq!(s.key, Code::KeyE);
    }

    #[test]
    fn rejects_unsafe_or_broken_shortcuts() {
        assert!(parse("").is_err());
        assert!(parse("E").unwrap_err().contains("Ctrl"));
        assert!(parse("Shift+E").is_err());
        assert!(parse("Ctrl+C").unwrap_err().contains("dipakai"));
        assert!(parse("Ctrl+Alt+").is_err());
        assert!(parse("Ctrl+Banana").is_err());
    }
}
