use super::{IslandModule, ModuleEvent};
use anyhow::Result;
use crossbeam_channel::Sender;
use std::{sync::mpsc, time::Duration};
use tracing::{debug, info};
use windows::Win32::{
    Devices::Display::{
        DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
        GetPhysicalMonitorsFromHMONITOR, SetMonitorBrightness, PHYSICAL_MONITOR,
    },
    Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY},
};

const POLL_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Default)]
pub struct BrightnessState {
    /// 0.0–1.0 normalised brightness, or 0.0 when unavailable
    pub level: f32,
    /// False when DDC/CI is not supported by the connected monitor
    pub available: bool,
}

pub struct BrightnessModule {
    stop_tx: Option<mpsc::SyncSender<()>>,
}

impl BrightnessModule {
    pub fn new() -> Self {
        Self { stop_tx: None }
    }
}

impl IslandModule for BrightnessModule {
    fn name(&self) -> &'static str {
        "brightness"
    }

    fn start(&mut self, tx: Sender<ModuleEvent>) -> Result<()> {
        let (stop_tx, stop_rx) = mpsc::sync_channel::<()>(1);
        self.stop_tx = Some(stop_tx);

        std::thread::Builder::new()
            .name("isla-brightness".into())
            .spawn(move || brightness_thread(tx, stop_rx))?;

        info!("Brightness module started");
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.try_send(());
        }
    }
}

fn brightness_thread(tx: Sender<ModuleEvent>, stop_rx: mpsc::Receiver<()>) {
    let mut last_level: f32 = -1.0;

    loop {
        if stop_rx.try_recv().is_ok() {
            break;
        }

        let state = read_brightness();
        let changed = (state.level - last_level).abs() > 0.01 || last_level < 0.0;

        if changed {
            last_level = state.level;
            let _ = tx.send(ModuleEvent::Brightness(state));
        }

        std::thread::sleep(POLL_INTERVAL);
    }
}

fn read_brightness() -> BrightnessState {
    match read_brightness_inner() {
        Ok(level) => BrightnessState {
            level,
            available: true,
        },
        Err(e) => {
            debug!("Brightness read: {e:#}");
            BrightnessState {
                level: 0.0,
                available: false,
            }
        }
    }
}

fn read_brightness_inner() -> Result<f32> {
    // SAFETY: Win32 DDC/CI API — all pointers are valid stack or Vec allocations;
    //         physical monitor handles are released with DestroyPhysicalMonitors.
    unsafe {
        let hmon = MonitorFromPoint(
            windows::Win32::Foundation::POINT { x: 0, y: 0 },
            MONITOR_DEFAULTTOPRIMARY,
        );
        anyhow::ensure!(!hmon.is_invalid(), "no primary monitor");

        let mut count: u32 = 0;
        GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count)?;
        anyhow::ensure!(count > 0, "no physical monitors");

        let mut monitors = vec![PHYSICAL_MONITOR::default(); count as usize];
        GetPhysicalMonitorsFromHMONITOR(hmon, &mut monitors)?;

        let hphys = monitors[0].hPhysicalMonitor;
        let (mut min, mut cur, mut max) = (0u32, 0u32, 0u32);
        let ok = GetMonitorBrightness(hphys, &mut min, &mut cur, &mut max);
        let _ = DestroyPhysicalMonitors(&monitors);

        if ok == 0 || max == min {
            anyhow::bail!("GetMonitorBrightness not supported");
        }

        Ok((cur - min) as f32 / (max - min) as f32)
    }
}

/// Set the primary monitor brightness (0.0–1.0).
pub fn set_brightness(level: f32) -> Result<()> {
    // SAFETY: Same invariants as read_brightness_inner.
    unsafe {
        let hmon = MonitorFromPoint(
            windows::Win32::Foundation::POINT { x: 0, y: 0 },
            MONITOR_DEFAULTTOPRIMARY,
        );
        anyhow::ensure!(!hmon.is_invalid(), "no primary monitor");

        let mut count: u32 = 0;
        GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count)?;
        anyhow::ensure!(count > 0, "no physical monitors");

        let mut monitors = vec![PHYSICAL_MONITOR::default(); count as usize];
        GetPhysicalMonitorsFromHMONITOR(hmon, &mut monitors)?;

        let hphys = monitors[0].hPhysicalMonitor;
        let (mut min, mut cur, mut max) = (0u32, 0u32, 0u32);
        GetMonitorBrightness(hphys, &mut min, &mut cur, &mut max);
        let _ = cur; // unused but needed to satisfy the pointer arg
        let target = min + ((level.clamp(0.0, 1.0) * (max - min) as f32) as u32);
        SetMonitorBrightness(hphys, target);
        let _ = DestroyPhysicalMonitors(&monitors);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brightness_state_default_unavailable() {
        let s = BrightnessState::default();
        assert!(!s.available);
    }

    #[test]
    fn read_brightness_does_not_panic() {
        // On systems without DDC/CI this returns available=false; that is correct.
        let _ = read_brightness();
    }
}
