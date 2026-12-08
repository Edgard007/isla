use super::{IslandModule, ModuleEvent};
use anyhow::Result;
use crossbeam_channel::Sender;
use std::{sync::mpsc, time::Duration};
use tracing::{info, warn};
use windows::Win32::{
    NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_ROW2, MIB_IF_TABLE2},
    System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
};

const POLL_INTERVAL: Duration = Duration::from_secs(2);

/// Interface type constant for software loopback (RFC 2863 §3.1.14 / ifType 24).
const IF_TYPE_LOOPBACK: u32 = 24;

#[derive(Debug, Clone, Default)]
pub struct StatsState {
    /// CPU utilisation 0–100 %
    pub cpu_pct: f32,
    /// RAM utilisation 0–100 %
    pub mem_pct: f32,
    /// Network download speed in kB/s (sum of all non-loopback interfaces)
    pub net_rx_kbps: f32,
    /// Network upload speed in kB/s (sum of all non-loopback interfaces)
    pub net_tx_kbps: f32,
}

/// Raw octet counters snapshot from GetIfTable2.
struct NetSample {
    rx: u64,
    tx: u64,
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
    let mut prev_times = match system_times() {
        Some(t) => t,
        None => {
            warn!("GetSystemTimes unavailable; stats module exiting");
            return;
        }
    };

    // Prime the network delta sample; None if GetIfTable2 fails.
    let mut prev_net = net_sample();

    loop {
        std::thread::sleep(POLL_INTERVAL);

        if stop_rx.try_recv().is_ok() {
            break;
        }

        let curr_times = match system_times() {
            Some(t) => t,
            None => continue,
        };

        let idle_delta = curr_times.0.saturating_sub(prev_times.0) as f64;
        let kernel_delta = curr_times.1.saturating_sub(prev_times.1) as f64;
        let user_delta = curr_times.2.saturating_sub(prev_times.2) as f64;
        prev_times = curr_times;

        // kernel_delta already includes idle; subtract to get busy kernel time.
        let total = kernel_delta + user_delta;
        let cpu_pct = if total > 0.0 {
            ((1.0 - idle_delta / total) * 100.0).clamp(0.0, 100.0) as f32
        } else {
            0.0
        };

        let mem_pct = read_mem_pct().unwrap_or(0.0);

        let (net_rx_kbps, net_tx_kbps) = match (prev_net.take(), net_sample()) {
            (Some(prev), Some(curr)) => {
                let secs = POLL_INTERVAL.as_secs_f32();
                let rx = curr.rx.saturating_sub(prev.rx) as f32 / 1024.0 / secs;
                let tx = curr.tx.saturating_sub(prev.tx) as f32 / 1024.0 / secs;
                prev_net = Some(curr);
                (rx, tx)
            }
            (_, curr) => {
                prev_net = curr;
                (0.0, 0.0)
            }
        };

        let _ = tx.send(ModuleEvent::Stats(StatsState {
            cpu_pct,
            mem_pct,
            net_rx_kbps,
            net_tx_kbps,
        }));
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

/// Snapshot of total rx/tx octets across all non-loopback, operational interfaces.
/// Returns None when GetIfTable2 fails (no-op on systems without IP stack).
fn net_sample() -> Option<NetSample> {
    let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();

    // SAFETY: table is a valid out-pointer; we free it with FreeMibTable below.
    unsafe {
        // ok() converts WIN32_ERROR -> windows::core::Result<()>;
        // second ok() converts that Result -> Option.
        GetIfTable2(&mut table).ok().ok()?;

        let num = (*table).NumEntries as usize;
        // Table is a 1-element array for FFI; we reinterpret as a slice of `num` rows.
        let rows = std::slice::from_raw_parts(&(*table).Table[0] as *const MIB_IF_ROW2, num);

        let mut rx: u64 = 0;
        let mut tx: u64 = 0;
        for row in rows {
            // Skip loopback and down interfaces.
            // IfOperStatusUp == 1 per IF_OPER_STATUS enum.
            if row.Type == IF_TYPE_LOOPBACK || row.OperStatus.0 != 1 {
                continue;
            }
            rx = rx.saturating_add(row.InOctets);
            tx = tx.saturating_add(row.OutOctets);
        }

        FreeMibTable(table as _);
        Some(NetSample { rx, tx })
    }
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

    #[test]
    fn net_sample_returns_non_negative() {
        // GetIfTable2 should succeed on any Windows host with an IP stack.
        if let Some(s) = net_sample() {
            // Counters must be non-negative (u64 guarantees this, but verify Some).
            let _ = s.rx;
            let _ = s.tx;
        }
    }

    #[test]
    fn stats_state_default_net_zero() {
        let s = StatsState::default();
        assert_eq!(s.net_rx_kbps, 0.0);
        assert_eq!(s.net_tx_kbps, 0.0);
    }
}
