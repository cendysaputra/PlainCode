//! Read the text the user selected in another app.
//!
//! Windows has no general "get selected text" API, so PlainCode does what a
//! person would: press Ctrl+C in the focused app, read the clipboard, then
//! put the old clipboard content back.

use std::thread::sleep;
use std::time::{Duration, Instant};

/// The selection, if there was any, cleaned for display.
pub fn clean(text: &str) -> Option<String> {
    let text = text.replace("\r\n", "\n");
    if text.trim().is_empty() {
        None
    } else {
        Some(text.trim_end_matches('\n').to_string())
    }
}

/// Poll `check` until it returns true or `timeout` passes.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn wait_until(timeout: Duration, step: Duration, mut check: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    loop {
        if check() {
            return true;
        }
        if start.elapsed() >= timeout {
            return false;
        }
        sleep(step);
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
        KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_C, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
    };

    const MODIFIERS: [VIRTUAL_KEY; 5] = [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN];

    fn is_down(key: VIRTUAL_KEY) -> bool {
        // The high bit is set while the key is held.
        unsafe { GetAsyncKeyState(key.0 as i32) < 0 }
    }

    fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: if up {
                        KEYEVENTF_KEYUP
                    } else {
                        KEYBD_EVENT_FLAGS(0)
                    },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn send(inputs: &[INPUT]) -> Result<(), String> {
        let sent = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
        if sent as usize == inputs.len() {
            Ok(())
        } else {
            Err("Windows menolak kiriman tombol Ctrl+C (mungkin aplikasi yang aktif berjalan sebagai Administrator).".into())
        }
    }

    pub fn sequence() -> u32 {
        unsafe { GetClipboardSequenceNumber() }
    }

    /// Wait for the user to let go of the hotkey's modifiers, so the app
    /// sees a clean Ctrl+C and not Ctrl+Alt+C. Release any still held.
    pub fn release_modifiers() -> Result<(), String> {
        let released = wait_until(
            Duration::from_millis(800),
            Duration::from_millis(15),
            || !MODIFIERS.iter().any(|&k| is_down(k)),
        );
        if !released {
            let ups: Vec<INPUT> = MODIFIERS
                .iter()
                .filter(|&&k| is_down(k))
                .map(|&k| key(k, true))
                .collect();
            send(&ups)?;
        }
        Ok(())
    }

    pub fn press_copy() -> Result<(), String> {
        send(&[
            key(VK_CONTROL, false),
            key(VK_C, false),
            key(VK_C, true),
            key(VK_CONTROL, true),
        ])
    }
}

/// What was on the clipboard before, so it can be put back.
enum Saved {
    Text(String),
    Image(arboard::ImageData<'static>),
    Nothing,
}

fn save(clipboard: &mut arboard::Clipboard) -> Saved {
    if let Ok(text) = clipboard.get_text() {
        return Saved::Text(text);
    }
    if let Ok(image) = clipboard.get_image() {
        return Saved::Image(image);
    }
    Saved::Nothing
}

fn restore(clipboard: &mut arboard::Clipboard, saved: Saved) {
    let result = match saved {
        Saved::Text(text) => clipboard.set_text(text),
        Saved::Image(image) => clipboard.set_image(image),
        // Other formats (files, rich text only) cannot be restored; leave
        // the copied code there rather than clearing the clipboard.
        Saved::Nothing => Ok(()),
    };
    if let Err(e) = result {
        log::warn!("could not restore the clipboard: {e}");
    }
}

/// Copy the selection from the focused app. `Ok(None)` means nothing was
/// selected. Blocking: call it from a background thread.
#[cfg(windows)]
pub fn capture(restore_clipboard: bool) -> Result<Option<String>, String> {
    let mut clipboard =
        arboard::Clipboard::new().map_err(|e| format!("Clipboard tidak bisa dibuka: {e}"))?;
    platform::release_modifiers()?;
    let saved = if restore_clipboard {
        save(&mut clipboard)
    } else {
        Saved::Nothing
    };
    let before = platform::sequence();
    platform::press_copy()?;
    let changed = wait_until(
        Duration::from_millis(700),
        Duration::from_millis(20),
        || platform::sequence() != before,
    );
    if !changed {
        // Nothing was selected, or the app ignores Ctrl+C.
        return Ok(None);
    }
    // The owner may still be writing; read with a few retries.
    let mut text = None;
    wait_until(
        Duration::from_millis(300),
        Duration::from_millis(30),
        || {
            text = clipboard.get_text().ok();
            text.is_some()
        },
    );
    if restore_clipboard {
        restore(&mut clipboard, saved);
    }
    Ok(text.as_deref().and_then(clean))
}

/// Outside Windows (development only): use what is on the clipboard.
#[cfg(not(windows))]
pub fn capture(_restore_clipboard: bool) -> Result<Option<String>, String> {
    let mut clipboard =
        arboard::Clipboard::new().map_err(|e| format!("Clipboard tidak bisa dibuka: {e}"))?;
    let _ = (save, restore); // used on Windows
    Ok(clipboard.get_text().ok().as_deref().and_then(clean))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_normalizes_line_endings_and_drops_empty() {
        assert_eq!(clean("a\r\nb\r\n"), Some("a\nb".into()));
        assert_eq!(clean("  x = 1"), Some("  x = 1".into()));
        assert_eq!(clean(" \r\n\t "), None);
        assert_eq!(clean(""), None);
    }

    #[test]
    fn wait_until_stops_on_success_or_timeout() {
        let mut n = 0;
        assert!(wait_until(
            Duration::from_secs(1),
            Duration::from_millis(1),
            || {
                n += 1;
                n == 3
            }
        ));
        assert_eq!(n, 3);
        assert!(!wait_until(
            Duration::from_millis(20),
            Duration::from_millis(5),
            || false
        ));
    }
}
