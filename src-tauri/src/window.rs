//! Showing the floating window next to the mouse cursor.

use tauri::{AppHandle, Manager, PhysicalPosition, WebviewWindow};

pub const MAIN: &str = "main";
/// Gap between the cursor and the window, in physical pixels.
const GAP: i32 = 16;

/// A rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Where to put a `size` window so it sits just below and to the right of
/// the cursor, flips to the other side when there is no room, and always
/// stays inside the monitor's work area (not under the taskbar).
pub fn position_near(cursor: (i32, i32), size: (i32, i32), area: Rect) -> (i32, i32) {
    let (cx, cy) = cursor;
    let (w, h) = size;
    let right = area.x + area.width;
    let bottom = area.y + area.height;

    let mut x = cx + GAP;
    if x + w > right {
        x = cx - GAP - w;
    }
    let mut y = cy + GAP;
    if y + h > bottom {
        y = cy - GAP - h;
    }
    // Clamp; if the window is bigger than the area, pin it to the top left.
    x = x.min(right - w).max(area.x);
    y = y.min(bottom - h).max(area.y);
    (x, y)
}

pub fn main_window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(MAIN)
}

/// Bring the window to the front, next to the cursor if asked.
pub fn show(app: &AppHandle, follow_cursor: bool) {
    let Some(window) = main_window(app) else {
        return;
    };
    if follow_cursor {
        if let Err(e) = move_near_cursor(app, &window) {
            log::debug!("could not place window near cursor: {e}");
        }
    }
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}

fn move_near_cursor(app: &AppHandle, window: &WebviewWindow) -> tauri::Result<()> {
    let cursor = app.cursor_position()?;
    let Some(monitor) = app.monitor_from_point(cursor.x, cursor.y)? else {
        return Ok(());
    };
    let work = monitor.work_area();
    let area = Rect {
        x: work.position.x,
        y: work.position.y,
        width: work.size.width as i32,
        height: work.size.height as i32,
    };
    let size = window.outer_size()?;
    let (x, y) = position_near(
        (cursor.x.round() as i32, cursor.y.round() as i32),
        (size.width as i32, size.height as i32),
        area,
    );
    window.set_position(PhysicalPosition::new(x, y))
}

pub fn hide(app: &AppHandle) {
    if let Some(window) = main_window(app) {
        let _ = window.hide();
    }
}

pub fn is_focused(app: &AppHandle) -> bool {
    main_window(app)
        .map(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect {
        x: 0,
        y: 0,
        width: 1920,
        height: 1040, // 1080 minus the taskbar
    };

    #[test]
    fn opens_below_right_of_cursor() {
        assert_eq!(position_near((100, 100), (440, 600), SCREEN), (116, 116));
    }

    #[test]
    fn flips_left_and_up_near_the_edges() {
        assert_eq!(position_near((1900, 1000), (440, 600), SCREEN), (1444, 384));
    }

    #[test]
    fn stays_inside_when_neither_side_fits() {
        // Cursor in the middle of a short screen: flipped up would go above 0.
        let short = Rect {
            height: 700,
            ..SCREEN
        };
        let (_, y) = position_near((500, 350), (440, 600), short);
        assert_eq!(y, 0);
    }

    #[test]
    fn works_on_a_second_monitor_with_offset() {
        let left = Rect {
            x: -1280,
            y: 200,
            width: 1280,
            height: 984,
        };
        assert_eq!(position_near((-1270, 210), (440, 600), left), (-1254, 226));
        // Window larger than the area is pinned to its top left.
        assert_eq!(position_near((-600, 600), (2000, 2000), left), (-1280, 200));
    }
}
