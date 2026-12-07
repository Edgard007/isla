use super::{IslandModule, ModuleEvent};
use anyhow::Result;
use crossbeam_channel::Sender;
use std::{sync::mpsc, time::Duration};
use tracing::{info, warn};
use windows::Win32::{
    Foundation::HGLOBAL,
    System::{
        DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard},
        Memory::{GlobalLock, GlobalUnlock},
    },
};

const POLL_INTERVAL: Duration = Duration::from_millis(500);
const MAX_TEXT_LEN: usize = 100;

/// CF_UNICODETEXT = 13
const CF_UNICODETEXT: u32 = 13;

#[derive(Debug, Clone, Default)]
pub struct ClipboardState {
    /// Most recent clipboard text, truncated to MAX_TEXT_LEN chars.
    pub text: String,
}

pub struct ClipboardModule {
    stop_tx: Option<mpsc::SyncSender<()>>,
}

impl ClipboardModule {
    pub fn new() -> Self {
        Self { stop_tx: None }
    }
}

impl IslandModule for ClipboardModule {
    fn name(&self) -> &'static str {
        "clipboard"
    }

    fn start(&mut self, tx: Sender<ModuleEvent>) -> Result<()> {
        let (stop_tx, stop_rx) = mpsc::sync_channel::<()>(1);
        self.stop_tx = Some(stop_tx);

        std::thread::Builder::new()
            .name("isla-clipboard".into())
            .spawn(move || clipboard_thread(tx, stop_rx))?;

        info!("Clipboard module started");
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.try_send(());
        }
    }
}

fn clipboard_thread(tx: Sender<ModuleEvent>, stop_rx: mpsc::Receiver<()>) {
    let mut last_seq: u32 = 0;

    loop {
        if stop_rx.try_recv().is_ok() {
            break;
        }

        let seq = unsafe { windows::Win32::System::DataExchange::GetClipboardSequenceNumber() };
        if seq != last_seq {
            last_seq = seq;
            match read_clipboard_text() {
                Ok(text) if !text.is_empty() => {
                    let _ = tx.send(ModuleEvent::Clipboard(ClipboardState { text }));
                }
                Ok(_) => {}
                Err(e) => warn!("Clipboard read: {e:#}"),
            }
        }

        std::thread::sleep(POLL_INTERVAL);
    }
}

fn read_clipboard_text() -> Result<String> {
    // SAFETY: OpenClipboard/CloseClipboard are balanced; GlobalLock/Unlock bracket the data read.
    unsafe {
        OpenClipboard(None)?;
        let result = read_unicode_text();
        CloseClipboard()?;
        result
    }
}

unsafe fn read_unicode_text() -> Result<String> {
    let h = GetClipboardData(CF_UNICODETEXT)?;
    // SAFETY: GetClipboardData returns a global memory handle.
    //         In Win32, HANDLE (isize) and HGLOBAL (*mut c_void) are
    //         both type-safe wrappers for the same pointer-sized value.
    let hg = HGLOBAL(h.0 as *mut std::ffi::c_void);
    let ptr = GlobalLock(hg);
    if ptr.is_null() {
        anyhow::bail!("GlobalLock returned null");
    }
    let wide = ptr as *const u16;
    let mut len = 0usize;
    while *wide.add(len) != 0 && len < MAX_TEXT_LEN * 2 {
        len += 1;
    }
    let chars = std::slice::from_raw_parts(wide, len);
    let text: String = String::from_utf16_lossy(chars)
        .chars()
        .take(MAX_TEXT_LEN)
        .collect();
    let _ = GlobalUnlock(HGLOBAL(hg.0));
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_state_default_empty() {
        let s = ClipboardState::default();
        assert!(s.text.is_empty());
    }
}
