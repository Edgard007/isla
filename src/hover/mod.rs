mod mouse_hook;
pub use mouse_hook::*;

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use windows::Win32::Foundation::POINT;
use crate::window::ActivationRect;

/// Shared state between the low-level mouse hook and the main loop.
#[derive(Default)]
pub struct HoverState {
    /// True if the cursor is currently inside the activation zone.
    pub in_zone: AtomicBool,
    /// True if the island is currently visible.
    pub visible: AtomicBool,
}

impl HoverState {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }
}

/// Checks if the cursor is in the activation zone without needing a hook.
/// Used for polling when the hook is not installed.
pub fn cursor_in_zone(zone: &ActivationRect) -> bool {
    let mut pt = POINT { x: 0, y: 0 };
    // SAFETY: GetCursorPos never fails with a valid pointer
    unsafe { windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut pt) };
    zone.contains_point(pt)
}
