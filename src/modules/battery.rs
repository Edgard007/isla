use super::{IslandModule, ModuleEvent};
use anyhow::Result;
use crossbeam_channel::Sender;
use std::{sync::mpsc, time::Duration};
use tracing::{info, warn};
use windows::Win32::System::Power::GetSystemPowerStatus;

const POLL_INTERVAL: Duration = Duration::from_secs(10);
const LOW_BATTERY_PCT: u8 = 20;

#[derive(Debug, Clone, Default)]
pub struct BatteryState {
    /// 0–100 %, or 255 when unknown
    pub percent: u8,
    /// AC line is connected (charging or plugged in)
    pub charging: bool,
    /// System has a battery at all
    pub present: bool,
}

pub struct SystemBatteryModule {
    stop_tx: Option<mpsc::SyncSender<()>>,
}

impl SystemBatteryModule {
    pub fn new() -> Self {
        Self { stop_tx: None }
    }
}

impl IslandModule for SystemBatteryModule {
    fn name(&self) -> &'static str {
        "battery"
    }

    fn start(&mut self, tx: Sender<ModuleEvent>) -> Result<()> {
        let (stop_tx, stop_rx) = mpsc::sync_channel::<()>(1);
        self.stop_tx = Some(stop_tx);

        std::thread::Builder::new()
            .name("isla-battery".into())
            .spawn(move || battery_thread(tx, stop_rx))?;

        info!("Battery module started");
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.try_send(());
        }
    }
}

fn battery_thread(tx: Sender<ModuleEvent>, stop_rx: mpsc::Receiver<()>) {
    let mut last: Option<BatteryState> = None;
    let mut alerted_low = false;

    loop {
        if stop_rx.try_recv().is_ok() {
            break;
        }

        if let Some(state) = read_battery() {
            let changed = last.as_ref().map_or(true, |p| {
                p.percent != state.percent || p.charging != state.charging
            });

            if changed {
                // Alert when battery first drops below threshold and is not charging.
                if !alerted_low
                    && state.present
                    && !state.charging
                    && state.percent <= LOW_BATTERY_PCT
                    && state.percent != 255
                {
                    alerted_low = true;
                    let _ = tx.send(ModuleEvent::ShowBriefly { ms: 3_000 });
                }
                if state.charging || state.percent > LOW_BATTERY_PCT {
                    alerted_low = false;
                }

                let _ = tx.send(ModuleEvent::Battery(state.clone()));
                last = Some(state);
            }
        } else {
            warn!("GetSystemPowerStatus failed");
        }

        std::thread::sleep(POLL_INTERVAL);
    }
}

fn read_battery() -> Option<BatteryState> {
    // SAFETY: GetSystemPowerStatus fills the struct; no invariant violations.
    let status = unsafe {
        let mut s = windows::Win32::System::Power::SYSTEM_POWER_STATUS::default();
        if GetSystemPowerStatus(&mut s).is_err() {
            return None;
        }
        s
    };
    // BatteryFlag bit 128 = no battery present.
    let present = (status.BatteryFlag & 128) == 0;
    Some(BatteryState {
        percent: status.BatteryLifePercent,
        charging: status.ACLineStatus == 1,
        present,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_state_default_not_present() {
        let s = BatteryState::default();
        assert!(!s.present);
        assert!(!s.charging);
    }

    #[test]
    fn read_battery_does_not_panic() {
        // On any Windows system this should return Some without panicking.
        let _ = read_battery();
    }
}
