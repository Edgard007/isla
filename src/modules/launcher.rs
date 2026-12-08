use super::{IslandModule, ModuleEvent};
use anyhow::Result;
use crossbeam_channel::Sender;
use std::{
    cmp::Reverse,
    path::PathBuf,
    sync::mpsc,
    time::{Duration, SystemTime},
};
use tracing::{info, warn};

const POLL_INTERVAL: Duration = Duration::from_secs(30);
const MAX_ENTRIES: usize = 5;

#[derive(Debug, Clone)]
pub struct LauncherEntry {
    pub name: String,
    /// Path to the .lnk shortcut or executable
    pub path: String,
}

#[derive(Debug, Clone, Default)]
pub struct LauncherState {
    pub entries: Vec<LauncherEntry>,
}

pub struct LauncherModule {
    stop_tx: Option<mpsc::SyncSender<()>>,
}

impl LauncherModule {
    pub fn new() -> Self {
        Self { stop_tx: None }
    }
}

impl IslandModule for LauncherModule {
    fn name(&self) -> &'static str {
        "launcher"
    }

    fn start(&mut self, tx: Sender<ModuleEvent>) -> Result<()> {
        let (stop_tx, stop_rx) = mpsc::sync_channel::<()>(1);
        self.stop_tx = Some(stop_tx);

        std::thread::Builder::new()
            .name("isla-launcher".into())
            .spawn(move || launcher_thread(tx, stop_rx))?;

        info!("Launcher module started");
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.try_send(());
        }
    }
}

fn launcher_thread(tx: Sender<ModuleEvent>, stop_rx: mpsc::Receiver<()>) {
    loop {
        let state = scan_recent();
        let _ = tx.send(ModuleEvent::Launcher(state));

        std::thread::sleep(POLL_INTERVAL);
        if stop_rx.try_recv().is_ok() {
            break;
        }
    }
}

fn scan_recent() -> LauncherState {
    let recent = match recent_folder() {
        Some(p) => p,
        None => return LauncherState::default(),
    };

    let mut entries: Vec<(SystemTime, LauncherEntry)> = Vec::new();

    let dir = match std::fs::read_dir(&recent) {
        Ok(d) => d,
        Err(e) => {
            warn!("Launcher: cannot read recent folder: {e:#}");
            return LauncherState::default();
        }
    };

    for item in dir.flatten() {
        let path = item.path();
        if path.extension().map_or(true, |e| e != "lnk") {
            continue;
        }
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_owned();
        if name.is_empty() {
            continue;
        }
        let mtime = item
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        entries.push((
            mtime,
            LauncherEntry {
                name,
                path: path.to_string_lossy().into_owned(),
            },
        ));
    }

    entries.sort_by_key(|a| Reverse(a.0));

    LauncherState {
        entries: entries
            .into_iter()
            .take(MAX_ENTRIES)
            .map(|(_, e)| e)
            .collect(),
    }
}

fn recent_folder() -> Option<PathBuf> {
    let appdata = std::env::var("APPDATA").ok()?;
    Some(
        PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Recent"),
    )
}

/// Open a recent item (ShellExecute the .lnk file).
pub fn launch(path: &str) -> Result<()> {
    use windows::core::HSTRING;
    use windows::Win32::{
        Foundation::HWND,
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    };
    // SAFETY: ShellExecuteW parameters are valid HSTRING / null handles.
    unsafe {
        ShellExecuteW(
            HWND(0),
            windows::core::w!("open"),
            &HSTRING::from(path),
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_folder_exists_or_none() {
        // If APPDATA is set, the path should be constructible.
        // We don't assert the folder exists since CI may not have one.
        let _ = recent_folder();
    }

    #[test]
    fn launcher_state_default_empty() {
        let s = LauncherState::default();
        assert!(s.entries.is_empty());
    }
}
