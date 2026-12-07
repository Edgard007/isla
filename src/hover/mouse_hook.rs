use std::sync::{Arc, OnceLock};
use windows::Win32::{
    Foundation::{HWND, LRESULT, POINT, WPARAM, LPARAM},
    UI::WindowsAndMessaging::*,
};
use crossbeam_channel::Sender;
use tracing::{error, info};
use crate::window::ActivationRect;

/// Events sent from the hook thread to the main loop.
#[derive(Debug, Clone)]
pub enum HoverEvent {
    Entered,
    Left,
    /// A file was dragged into the activation zone (for file tray)
    FileDrag,
}

/// Global hook state — only one hook can be active at a time.
static HOOK_SENDER: OnceLock<Sender<HoverEvent>> = OnceLock::new();
static HOOK_ZONE: OnceLock<ActivationRect> = OnceLock::new();

/// A RAII guard that removes the mouse hook on drop.
pub struct MouseHookGuard {
    hook: HHOOK,
}

// SAFETY: HHOOK is an opaque pointer; we only use it on the hook thread.
unsafe impl Send for MouseHookGuard {}

impl Drop for MouseHookGuard {
    fn drop(&mut self) {
        // SAFETY: self.hook was set by SetWindowsHookExW and is still valid.
        unsafe {
            if let Err(e) = UnhookWindowsHookEx(self.hook) {
                error!("Failed to unhook mouse hook: {e:?}");
            }
        }
        info!("Mouse hook removed");
    }
}

/// Installs WH_MOUSE_LL. Must be called on a thread that pumps messages.
/// Returns a guard that removes the hook when dropped.
pub fn install_hook(
    zone: ActivationRect,
    tx: Sender<HoverEvent>,
) -> anyhow::Result<MouseHookGuard> {
    // Store globally so the callback can access them.
    HOOK_SENDER.set(tx).map_err(|_| anyhow::anyhow!("Hook already installed"))?;
    HOOK_ZONE.set(zone).map_err(|_| anyhow::anyhow!("Zone already set"))?;

    // WH_MOUSE_LL doesn't inject into other processes — hmod must be NULL.
    // Passing the module handle causes Windows to silently suppress callbacks.
    let hook = unsafe {
        SetWindowsHookExW(WH_MOUSE_LL, Some(ll_mouse_proc), None, 0)?
    };
    info!("Mouse hook installed");
    Ok(MouseHookGuard { hook })
}

/// Low-level mouse hook procedure.
/// SAFETY: Called by Windows; parameters are valid per the hook contract.
unsafe extern "system" fn ll_mouse_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code >= 0 {
        if let (Some(tx), Some(zone)) = (HOOK_SENDER.get(), HOOK_ZONE.get()) {
            let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
            let pt = info.pt;
            let in_zone = zone.contains_point(pt);

            static LAST_IN_ZONE: std::sync::atomic::AtomicBool =
                std::sync::atomic::AtomicBool::new(false);
            let was_in = LAST_IN_ZONE.load(std::sync::atomic::Ordering::Relaxed);

            if in_zone && !was_in {
                LAST_IN_ZONE.store(true, std::sync::atomic::Ordering::Relaxed);
                let _ = tx.try_send(HoverEvent::Entered);
            } else if !in_zone && was_in {
                LAST_IN_ZONE.store(false, std::sync::atomic::Ordering::Relaxed);
                let _ = tx.try_send(HoverEvent::Left);
            }
        }
    }
    CallNextHookEx(HHOOK::default(), code, wparam, lparam)
}

/// Runs the hook message pump on the current thread until `stop` is set.
/// Must be called on the same thread as `install_hook`.
/// Uses GetMessageW (blocking) so Windows can deliver WH_MOUSE_LL callbacks
/// without racing against a sleep interval.
pub fn run_hook_pump(stop: Arc<std::sync::atomic::AtomicBool>) {
    let mut msg = MSG::default();
    // SAFETY: standard Win32 message pump pattern.
    // GetMessageW blocks until a message is available; WH_MOUSE_LL callbacks
    // are delivered as messages on this thread.
    unsafe {
        loop {
            // Check stop flag before blocking
            if stop.load(std::sync::atomic::Ordering::Relaxed) {
                break;
            }
            // GetMessageW: returns BOOL(false) only on WM_QUIT
            let ret = GetMessageW(&mut msg, HWND::default(), 0, 0);
            if ret.0 == 0 {
                break; // WM_QUIT
            }
            if ret.0 == -1 {
                break; // error
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
