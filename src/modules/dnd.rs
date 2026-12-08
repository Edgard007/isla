use super::{IslandModule, ModuleEvent};
use anyhow::Result;
use crossbeam_channel::Sender;
use std::{sync::mpsc, time::Duration};
use tracing::info;
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUERY_USER_NOTIFICATION_STATE};

const POLL_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Default)]
pub struct DndState {
    /// True if system is currently suppressing notifications.
    pub active: bool,
}

pub struct DndModule {
    stop_tx: Option<mpsc::SyncSender<()>>,
}

impl DndModule {
    pub fn new() -> Self {
        Self { stop_tx: None }
    }
}

impl IslandModule for DndModule {
    fn name(&self) -> &'static str {
        "dnd"
    }

    fn start(&mut self, tx: Sender<ModuleEvent>) -> Result<()> {
        let (stop_tx, stop_rx) = mpsc::sync_channel::<()>(1);
        self.stop_tx = Some(stop_tx);

        std::thread::Builder::new()
            .name("isla-dnd".into())
            .spawn(move || dnd_thread(tx, stop_rx))?;

        info!("DND module started");
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.try_send(());
        }
    }
}

fn dnd_thread(tx: Sender<ModuleEvent>, stop_rx: mpsc::Receiver<()>) {
    let mut last: Option<bool> = None;

    loop {
        if stop_rx.try_recv().is_ok() {
            break;
        }

        let active = read_dnd_active();
        if last != Some(active) {
            last = Some(active);
            let _ = tx.send(ModuleEvent::Dnd(DndState { active }));
        }

        std::thread::sleep(POLL_INTERVAL);
    }
}

fn read_dnd_active() -> bool {
    // SAFETY: SHQueryUserNotificationState has no invalid preconditions.
    unsafe {
        match SHQueryUserNotificationState() {
            Ok(state) => state != QUERY_USER_NOTIFICATION_STATE(5),
            Err(_) => false,
        }
    }
}

/// Open Focus Assist settings so the user can toggle DND manually.
pub fn open_focus_assist_settings() {
    // SAFETY: ShellExecuteW args are null-terminated wide strings or null handles.
    unsafe {
        windows::Win32::UI::Shell::ShellExecuteW(
            windows::Win32::Foundation::HWND(0),
            windows::core::w!("open"),
            windows::core::w!("ms-settings:quiethours"),
            None,
            None,
            windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_dnd_active_does_not_panic() {
        // Calling this on any Windows machine should not panic.
        let _ = read_dnd_active();
    }
}
