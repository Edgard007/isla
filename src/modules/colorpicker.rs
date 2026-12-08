use super::{IslandModule, ModuleEvent};
use anyhow::Result;
use crossbeam_channel::Sender;
use std::{sync::mpsc, time::Duration};
use tracing::info;
use windows::Win32::{
    Foundation::{COLORREF, HWND, POINT},
    Graphics::Gdi::{GetDC, GetPixel, ReleaseDC},
    UI::WindowsAndMessaging::GetCursorPos,
};

const POLL_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Default)]
pub struct ColorState {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl ColorState {
    pub fn hex(&self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }
}

pub struct ColorPickerModule {
    stop_tx: Option<mpsc::SyncSender<()>>,
}

impl ColorPickerModule {
    pub fn new() -> Self {
        Self { stop_tx: None }
    }
}

impl IslandModule for ColorPickerModule {
    fn name(&self) -> &'static str {
        "color_picker"
    }

    fn start(&mut self, tx: Sender<ModuleEvent>) -> Result<()> {
        let (stop_tx, stop_rx) = mpsc::sync_channel::<()>(1);
        self.stop_tx = Some(stop_tx);

        std::thread::Builder::new()
            .name("isla-colorpicker".into())
            .spawn(move || colorpicker_thread(tx, stop_rx))?;

        info!("Color picker module started");
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.try_send(());
        }
    }
}

fn colorpicker_thread(tx: Sender<ModuleEvent>, stop_rx: mpsc::Receiver<()>) {
    loop {
        if stop_rx.try_recv().is_ok() {
            break;
        }

        if let Some(state) = sample_cursor_color() {
            let _ = tx.send(ModuleEvent::Color(state));
        }

        std::thread::sleep(POLL_INTERVAL);
    }
}

fn sample_cursor_color() -> Option<ColorState> {
    // SAFETY: GetDC(NULL) returns the screen DC; ReleaseDC(NULL, hdc) releases it.
    //         GetPixel reads a single pixel; COLORREF is a plain integer.
    unsafe {
        let mut pt = POINT::default();
        GetCursorPos(&mut pt).ok()?;
        let hdc = GetDC(HWND(0));
        if hdc.is_invalid() {
            return None;
        }
        let cr: COLORREF = GetPixel(hdc, pt.x, pt.y);
        ReleaseDC(HWND(0), hdc);
        // CLR_INVALID = 0xFFFFFFFF means GetPixel failed
        if cr.0 == 0xFFFF_FFFF {
            return None;
        }
        // COLORREF = 0x00BBGGRR
        Some(ColorState {
            r: (cr.0 & 0xFF) as u8,
            g: ((cr.0 >> 8) & 0xFF) as u8,
            b: ((cr.0 >> 16) & 0xFF) as u8,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_hex_format() {
        let c = ColorState {
            r: 255,
            g: 0,
            b: 128,
        };
        assert_eq!(c.hex(), "#FF0080");
    }

    #[test]
    fn color_state_default_black() {
        let c = ColorState::default();
        assert_eq!(c.hex(), "#000000");
    }
}
