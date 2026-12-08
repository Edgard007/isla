mod mouse_hook;
pub use mouse_hook::*;

use crate::window::ActivationRect;
use windows::Win32::Foundation::POINT;

/// Returns true if the cursor is currently inside the activation zone.
pub fn cursor_in_zone(zone: &ActivationRect) -> bool {
    let mut pt = POINT { x: 0, y: 0 };
    // SAFETY: GetCursorPos only fails if the pointer is null, which it never is here.
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut pt);
    }
    zone.contains_point(pt)
}
