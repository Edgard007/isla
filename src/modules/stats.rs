use super::{IslandModule, ModuleEvent};
use anyhow::Result;
use crossbeam_channel::Sender;
use std::{sync::mpsc, time::Duration};
use tracing::{info, warn};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

const POLL_INTERVAL: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Default)]
pub struct StatsState {
    /// CPU utilisation 0–100 %
    pub cpu_pct: f32,
    /// RAM utilisation 0–100 %
    pub mem_pct: f32,
}

pub struct StatsModule {
    stop_tx: Option<mpsc::SyncSender<()>>,
}

impl StatsModule {
    pub fn new() -> Self {
        Self { stop_tx: None }
    }
}

impl IslandModule for StatsModule {
    fn name(&self) -> &'static str {
        "stats"
    }

    fn start(&mut self, tx: Sender<ModuleEvent>) -> Result<()> {
        let (stop_tx, stop_rx) = mpsc::sync_channel::<()>(1);
        self.stop_tx = Some(stop_tx);

        std::thread::Builder::new()
            .name("isla-stats".into())
            .spawn(move || stats_thread(tx, stop_rx))?;

        info!("Stats module started");
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.try_send(());
        }
    }
}

fn stats_thread(tx: Sender<ModuleEvent>, stop_rx: mpsc::Receiver<()>) {
    // Prime the CPU delta sample.
    let mut prev = match system_times() {
        Some(t) => t,
        None => {
            warn!("GetSystemTimes unavailable; stats module exiting");
            return;
        }
    };

    loop {
        std::thread::sleep(POLL_INTERVAL);

        if stop_rx.try_recv().is_ok() {
            break;
        }

        let curr = match system_times() {
            Some(t) => t,
            None => continue,
        };

        let idle_delta = curr.0.saturating_sub(prev.0) as f64;
        let kernel_delta = curr.1.saturating_sub(prev.1) as f64;
        let user_delta = curr.2.saturating_sub(prev.2) as f64;
        prev = curr;

        // kernel_delta already includes idle; subtract to get busy kernel time.
        let total = kernel_delta + user_delta;
        let cpu_pct = if total > 0.0 {
            ((1.0 - idle_delta / total) * 100.0).clamp(0.0, 100.0) as f32
        } else {
            0.0
        };

        let mem_pct = read_mem_pct().unwrap_or(0.0);

        let _ = tx.send(ModuleEvent::Stats(StatsState { cpu_pct, mem_pct }));
    }
}

/// Returns (idle_100ns, kernel_100ns, user_100ns) or None on error.
fn system_times() -> Option<(u64, u64, u64)> {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::GetSystemTimes;
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: output pointers are valid stack allocations.
    unsafe {
        GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).ok()?;
    }
    Some((
        filetime_to_u64(idle),
        filetime_to_u64(kernel),
        filetime_to_u64(user),
    ))
}

fn filetime_to_u64(ft: windows::Win32::Foundation::FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64
}

fn read_mem_pct() -> Option<f32> {
    let mut ms = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: dwLength is set; GlobalMemoryStatusEx fills the struct.
    unsafe { GlobalMemoryStatusEx(&mut ms).ok()? };
    Some(ms.dwMemoryLoad as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filetime_combines_hi_lo() {
        let ft = windows::Win32::Foundation::FILETIME {
            dwHighDateTime: 1,
            dwLowDateTime: 0,
        };
        assert_eq!(filetime_to_u64(ft), 1u64 << 32);
    }

    #[test]
    fn read_mem_pct_returns_valid_range() {
        if let Some(pct) = read_mem_pct() {
            assert!((0.0..=100.0).contains(&pct));
        }
    }
}
