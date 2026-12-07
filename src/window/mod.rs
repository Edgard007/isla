mod overlay;
pub use overlay::*;

use crate::config::IslandConfig;
use windows::Win32::{
    Foundation::{POINT, RECT},
    Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW},
    UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
};

/// Physical coordinates of the activation zone on the chosen monitor.
#[derive(Debug, Clone, Copy)]
pub struct ActivationRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub dpi: u32,
}

impl ActivationRect {
    /// Centre-top of the given monitor, in screen (physical) coords.
    pub fn compute(cfg: &IslandConfig) -> Self {
        let monitors = enum_monitors();
        let idx = cfg.monitor_index.min(monitors.len().saturating_sub(1));
        let mon = monitors.get(idx).copied().unwrap_or(MonitorInfo {
            rect: RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
            dpi: 96,
        });

        let scale = mon.dpi as f64 / 96.0;
        let zone_w = (cfg.activation_zone.width as f64 * scale) as i32;
        let zone_h = (cfg.activation_zone.height as f64 * scale) as i32;
        let mon_w = mon.rect.right - mon.rect.left;

        Self {
            x: mon.rect.left + (mon_w - zone_w) / 2,
            y: mon.rect.top,
            w: zone_w,
            h: zone_h,
            dpi: mon.dpi,
        }
    }

    pub fn contains_point(&self, p: POINT) -> bool {
        p.x >= self.x && p.x < self.x + self.w && p.y >= self.y && p.y < self.y + self.h
    }
}

#[derive(Clone, Copy)]
struct MonitorInfo {
    rect: RECT,
    dpi: u32,
}

fn enum_monitors() -> Vec<MonitorInfo> {
    let mut monitors: Vec<MonitorInfo> = Vec::new();
    // SAFETY: callback only runs synchronously inside EnumDisplayMonitors
    unsafe {
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(monitor_enum_proc),
            windows::Win32::Foundation::LPARAM(&mut monitors as *mut _ as isize),
        );
    }
    monitors
}

unsafe extern "system" fn monitor_enum_proc(
    hmon: HMONITOR,
    _hdc: HDC,
    _lprect: *mut RECT,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::BOOL {
    let monitors = &mut *(lparam.0 as *mut Vec<MonitorInfo>);
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    // Cast to *mut MONITORINFO; the larger MONITORINFOEXW is valid because cbSize is set.
    if GetMonitorInfoW(hmon, &mut info.monitorInfo as *mut _ as *mut _).as_bool() {
        let mut dpi_x = 0u32;
        let mut dpi_y = 0u32;
        // SAFETY: valid HMONITOR from the enum callback
        let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
        monitors.push(MonitorInfo {
            rect: info.monitorInfo.rcMonitor, // full monitor rect (not work area) so island is at screen top
            dpi: if dpi_x > 0 { dpi_x } else { 96 },
        });
    }
    true.into()
}
