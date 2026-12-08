use super::ActivationRect;
use crate::config::IslandConfig;
use crate::theme::{CANVAS_H, CANVAS_W};
use anyhow::Result;
use raw_window_handle::{HasRawWindowHandle, RawWindowHandle};
use windows::Win32::{
    Foundation::{COLORREF, HWND},
    UI::WindowsAndMessaging::*,
};
use winit::{
    dpi::{LogicalSize, PhysicalPosition},
    event_loop::EventLoopWindowTarget,
    window::{Window, WindowBuilder},
};

pub fn create_overlay(
    el: &EventLoopWindowTarget<crate::AppEvent>,
    cfg: &IslandConfig,
) -> Result<Window> {
    let zone = ActivationRect::compute(cfg);
    let scale = zone.dpi as f64 / 96.0;
    let w = (CANVAS_W as f64 * scale) as u32;
    let h = (CANVAS_H as f64 * scale) as u32;

    let win = WindowBuilder::new()
        .with_title("Isla")
        .with_inner_size(LogicalSize::new(w, h))
        .with_decorations(false)
        .with_resizable(false)
        .with_transparent(true)
        .with_visible(false)
        .build(el)?;

    let hwnd = hwnd_of(&win);
    // SAFETY: hwnd is valid; win was just created.
    unsafe {
        apply_overlay_styles(hwnd)?;
    }

    let x = zone.x + (zone.w - w as i32) / 2;
    let y = zone.y;
    win.set_outer_position(PhysicalPosition::new(x, y));

    Ok(win)
}

fn hwnd_of(win: &Window) -> HWND {
    match win.raw_window_handle() {
        RawWindowHandle::Win32(h) => HWND(h.hwnd as isize),
        _ => HWND(0),
    }
}

/// SAFETY: hwnd must be a valid, live window handle.
pub unsafe fn apply_overlay_styles(hwnd: HWND) -> Result<()> {
    let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    // WS_EX_TOPMOST cannot be changed via SetWindowLongW (Windows restriction);
    // it is set below via SetWindowPos. Keep the flag here for documentation only.
    let new_ex = (ex
        | WS_EX_TOPMOST.0
        | WS_EX_TOOLWINDOW.0
        | WS_EX_NOACTIVATE.0
        | WS_EX_LAYERED.0
        | WS_EX_TRANSPARENT.0)
        & !WS_EX_APPWINDOW.0;
    SetWindowLongW(hwnd, GWL_EXSTYLE, new_ex as i32);

    // A layered window added via SetWindowLongW is invisible until this call.
    // Alpha=255 = 100% window opacity; wgpu's premultiplied swap chain provides per-pixel alpha.
    SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;

    // WS_EX_TOPMOST must be applied via SetWindowPos, not SetWindowLongW.
    // SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE preserves geometry and focus.
    SetWindowPos(
        hwnd,
        HWND_TOPMOST,
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
    )?;

    // WDA_EXCLUDEFROMCAPTURE = 0x11 — exclude from screen capture APIs
    let _ = SetWindowDisplayAffinity(hwnd, WINDOW_DISPLAY_AFFINITY(0x11));

    Ok(())
}

/// SAFETY: hwnd must be valid.
pub unsafe fn set_clickthrough(hwnd: HWND, enable: bool) {
    let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    let new_ex = if enable {
        ex | WS_EX_TRANSPARENT.0
    } else {
        ex & !WS_EX_TRANSPARENT.0
    };
    SetWindowLongW(hwnd, GWL_EXSTYLE, new_ex as i32);
}

/// Resize the overlay to fit the settings panel (640 × 540 logical px), centred on the
/// monitor that contains the island.
///
/// SAFETY: hwnd must be a valid, live window handle.
pub unsafe fn resize_for_settings(hwnd: HWND, dpi: u32) {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    let scale = dpi as f64 / 96.0;
    // 640 × 540 logical pixels — large enough to contain the 580 × 480 settings panel
    // with 30 px margin on each side.
    let w = (640.0 * scale) as i32;
    let h = (540.0 * scale) as i32;
    let screen_w = GetSystemMetrics(SM_CXSCREEN);
    let screen_h = GetSystemMetrics(SM_CYSCREEN);
    let x = (screen_w - w) / 2;
    let y = (screen_h - h) / 2;
    let _ = SetWindowPos(
        hwnd,
        HWND_TOPMOST,
        x,
        y,
        w,
        h,
        SWP_NOACTIVATE | SWP_SHOWWINDOW,
    );
}

/// SAFETY: hwnd must be valid.
pub unsafe fn reposition_overlay(hwnd: HWND, cfg: &IslandConfig) {
    let zone = ActivationRect::compute(cfg);
    let scale = zone.dpi as f64 / 96.0;
    let w = (CANVAS_W as f64 * scale) as i32;
    let h = (CANVAS_H as f64 * scale) as i32;
    let x = zone.x + (zone.w - w) / 2;
    let y = zone.y;
    let _ = SetWindowPos(
        hwnd,
        HWND_TOPMOST,
        x,
        y,
        w,
        h,
        SWP_NOACTIVATE | SWP_SHOWWINDOW,
    );
}
