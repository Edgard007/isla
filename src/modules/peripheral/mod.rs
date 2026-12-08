pub mod diagnosis;
pub mod hidpp;
pub mod logitech;
mod provider;
mod types;

pub use provider::BatteryProvider;
pub use types::{BatteryInfo, DeviceKind, PeripheralDevice, LOW_BATTERY_THRESHOLD};

use anyhow::Result;
use crossbeam_channel::Sender;
use std::{
    collections::HashSet,
    sync::mpsc,
    time::{Duration, Instant},
};
use tracing::info;

use super::{IslandModule, ModuleEvent};

/// Interval between full scans of all receivers.
const POLL_INTERVAL: Duration = Duration::from_secs(5 * 60);

/// Duration to display the island when a low-battery alert fires.
const LOW_BATTERY_SHOW_MS: u64 = 3_000;

pub struct PeripheralModule {
    stop_tx: Option<mpsc::SyncSender<()>>,
}

impl PeripheralModule {
    pub fn new() -> Self {
        Self { stop_tx: None }
    }
}

impl IslandModule for PeripheralModule {
    fn name(&self) -> &'static str {
        "peripheral"
    }

    fn start(&mut self, tx: Sender<ModuleEvent>) -> Result<()> {
        let (stop_tx, stop_rx) = mpsc::sync_channel::<()>(1);
        self.stop_tx = Some(stop_tx);

        let providers: Vec<Box<dyn BatteryProvider>> = vec![Box::new(logitech::LogitechProvider)];

        std::thread::Builder::new()
            .name("isla-peripheral".into())
            .spawn(move || peripheral_thread(tx, stop_rx, providers))?;

        info!("Peripheral battery module started");
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.try_send(());
        }
    }
}

fn peripheral_thread(
    tx: Sender<ModuleEvent>,
    stop_rx: mpsc::Receiver<()>,
    providers: Vec<Box<dyn BatteryProvider>>,
) {
    // Names of devices whose battery was already below the threshold, so we
    // do not fire a repeated alert every five minutes for the same device.
    let mut alerted: HashSet<String> = HashSet::new();

    loop {
        let devices: Vec<PeripheralDevice> = providers
            .iter()
            .flat_map(|p| {
                info!("Scanning {} provider", p.name());
                p.scan()
            })
            .collect();

        // Identify devices newly below the threshold since the last scan.
        let mut newly_low = false;
        for device in &devices {
            if matches!(device.battery, BatteryInfo::Level(lvl) if lvl <= LOW_BATTERY_THRESHOLD) {
                if alerted.insert(device.name.clone()) {
                    newly_low = true;
                }
            } else {
                // Battery recovered above threshold; allow alerting again later.
                alerted.remove(&device.name);
            }
        }

        if !devices.is_empty() && tx.send(ModuleEvent::Peripheral(devices)).is_err() {
            break; // main loop exited
        }

        if newly_low {
            let _ = tx.send(ModuleEvent::ShowBriefly {
                ms: LOW_BATTERY_SHOW_MS,
            });
        }

        if !sleep_until(POLL_INTERVAL, &stop_rx) {
            break;
        }
    }
}

/// Sleep for `duration`, waking early if `stop_rx` signals.
/// Returns `false` when the stop signal is received.
fn sleep_until(duration: Duration, stop_rx: &mpsc::Receiver<()>) -> bool {
    let deadline = Instant::now() + duration;
    loop {
        if stop_rx.try_recv().is_ok() {
            return false;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return true;
        }
        std::thread::sleep(remaining.min(Duration::from_millis(100)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc as std_mpsc;

    #[test]
    fn sleep_until_stops_on_signal() {
        let (tx, rx) = std_mpsc::sync_channel(1);
        tx.send(()).unwrap();
        let result = sleep_until(Duration::from_secs(60), &rx);
        assert!(!result, "should return false when stop signal received");
    }

    #[test]
    fn sleep_until_returns_true_after_duration() {
        let (_tx, rx) = std_mpsc::sync_channel::<()>(1);
        let result = sleep_until(Duration::from_millis(1), &rx);
        assert!(result, "should return true when duration elapses normally");
    }
}
