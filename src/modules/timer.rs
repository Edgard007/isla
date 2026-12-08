use super::{IslandModule, ModuleEvent};
use anyhow::Result;
use crossbeam_channel::Sender;
use parking_lot::Mutex;
use std::{
    sync::{mpsc, Arc, OnceLock},
    time::{Duration, Instant},
};
use tracing::info;

pub const POMODORO_WORK_SECS: u64 = 25 * 60;
#[allow(dead_code)]
pub const POMODORO_BREAK_SECS: u64 = 5 * 60;

#[derive(Debug, Clone, Default)]
pub struct TimerState {
    pub remaining_secs: u64,
    pub total_secs: u64,
    pub running: bool,
    pub label: String,
}

impl TimerState {
    pub fn progress(&self) -> f32 {
        if self.total_secs == 0 {
            return 0.0;
        }
        1.0 - (self.remaining_secs as f32 / self.total_secs as f32)
    }
}

#[derive(Debug, Clone)]
pub enum TimerCmd {
    Start { secs: u64, label: String },
    Stop,
}

// Command channel stored here so callers can reach the timer thread without
// holding a reference to the module struct.
static CMD_TX: OnceLock<Arc<Mutex<Option<mpsc::SyncSender<TimerCmd>>>>> = OnceLock::new();

pub fn start_timer(secs: u64, label: impl Into<String>) {
    send_cmd(TimerCmd::Start {
        secs,
        label: label.into(),
    });
}

pub fn stop_timer() {
    send_cmd(TimerCmd::Stop);
}

fn send_cmd(cmd: TimerCmd) {
    if let Some(slot) = CMD_TX.get() {
        if let Some(tx) = slot.lock().as_ref() {
            let _ = tx.try_send(cmd);
        }
    }
}

pub struct TimerModule {
    stop_tx: Option<mpsc::SyncSender<()>>,
}

impl TimerModule {
    pub fn new() -> Self {
        Self { stop_tx: None }
    }
}

impl IslandModule for TimerModule {
    fn name(&self) -> &'static str {
        "timer"
    }

    fn start(&mut self, tx: Sender<ModuleEvent>) -> Result<()> {
        let (stop_tx, stop_rx) = mpsc::sync_channel::<()>(1);
        self.stop_tx = Some(stop_tx);

        let (cmd_tx, cmd_rx) = mpsc::sync_channel::<TimerCmd>(4);
        let slot = CMD_TX.get_or_init(|| Arc::new(Mutex::new(None)));
        *slot.lock() = Some(cmd_tx);

        std::thread::Builder::new()
            .name("isla-timer".into())
            .spawn(move || timer_thread(tx, stop_rx, cmd_rx))?;

        info!("Timer module started");
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.try_send(());
        }
        if let Some(slot) = CMD_TX.get() {
            *slot.lock() = None;
        }
    }
}

fn timer_thread(
    tx: Sender<ModuleEvent>,
    stop_rx: mpsc::Receiver<()>,
    cmd_rx: mpsc::Receiver<TimerCmd>,
) {
    let mut deadline: Option<(Instant, u64, String)> = None; // (fires_at, total_secs, label)

    loop {
        if stop_rx.try_recv().is_ok() {
            break;
        }

        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                TimerCmd::Start { secs, label } => {
                    deadline = Some((Instant::now() + Duration::from_secs(secs), secs, label));
                    info!("Timer started: {secs}s");
                }
                TimerCmd::Stop => {
                    deadline = None;
                    let _ = tx.send(ModuleEvent::Timer(TimerState::default()));
                }
            }
        }

        if let Some((fires_at, total, ref label)) = deadline {
            let now = Instant::now();
            if now >= fires_at {
                deadline = None;
                let _ = tx.send(ModuleEvent::Timer(TimerState::default()));
                let _ = tx.send(ModuleEvent::ShowBriefly { ms: 4_000 });
                info!("Timer done");
            } else {
                let remaining = fires_at.saturating_duration_since(now);
                let _ = tx.send(ModuleEvent::Timer(TimerState {
                    remaining_secs: remaining.as_secs(),
                    total_secs: total,
                    running: true,
                    label: label.clone(),
                }));
            }
        }

        std::thread::sleep(Duration::from_millis(500));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_state_progress_zero_when_no_total() {
        let s = TimerState::default();
        assert_eq!(s.progress(), 0.0);
    }

    #[test]
    fn timer_state_progress_half() {
        let s = TimerState {
            remaining_secs: 500,
            total_secs: 1000,
            running: true,
            label: "test".into(),
        };
        assert!((s.progress() - 0.5).abs() < 0.001);
    }
}
