pub mod battery;
pub mod brightness;
pub mod calendar;
pub mod clipboard;
pub mod colorpicker;
pub mod dnd;
pub mod launcher;
pub mod media;
pub mod microphone;
pub mod peripheral;
pub mod stats;
pub mod timer;
pub mod volume;

use anyhow::Result;
use crossbeam_channel::Sender;
use tracing::warn;

/// Events emitted by any module to the main app loop.
#[derive(Debug, Clone)]
pub enum ModuleEvent {
    Media(media::MediaState),
    /// Emitted when the last GSMTC session closes; clears the media island widget.
    MediaCleared,
    Volume(volume::VolumeState),
    Microphone(microphone::MicState),
    Peripheral(Vec<peripheral::PeripheralDevice>),
    Battery(battery::BatteryState),
    Stats(stats::StatsState),
    Timer(timer::TimerState),
    Clipboard(clipboard::ClipboardState),
    Brightness(brightness::BrightnessState),
    Calendar(calendar::CalendarState),
    Color(colorpicker::ColorState),
    Dnd(dnd::DndState),
    Launcher(launcher::LauncherState),
    /// Request: show island for N ms (notification event)
    ShowBriefly {
        ms: u64,
    },
}

/// Common interface every module must implement.
pub trait IslandModule: Send + 'static {
    fn name(&self) -> &'static str;
    /// Start background work. The module sends events via `tx`.
    /// Must not block; spawn threads/tasks internally.
    fn start(&mut self, tx: Sender<ModuleEvent>) -> Result<()>;
    /// Called when the module is disabled or the app exits. Must be idempotent.
    fn stop(&mut self);
}

/// Creates and starts all configured modules.
/// Returns the running modules; call `stop()` on each before process exit.
pub fn build_modules(
    cfg: &crate::config::ModulesConfig,
    tx: Sender<ModuleEvent>,
) -> Vec<Box<dyn IslandModule>> {
    let mut candidates: Vec<Box<dyn IslandModule>> = Vec::new();

    if cfg.media {
        candidates.push(Box::new(media::MediaModule::new()));
    }
    if cfg.volume {
        candidates.push(Box::new(volume::VolumeModule::new()));
    }
    if cfg.microphone {
        candidates.push(Box::new(microphone::MicModule::new()));
    }
    if cfg.battery {
        candidates.push(Box::new(battery::SystemBatteryModule::new()));
    }
    if cfg.brightness {
        candidates.push(Box::new(brightness::BrightnessModule::new()));
    }
    if cfg.clipboard {
        candidates.push(Box::new(clipboard::ClipboardModule::new()));
    }
    if cfg.timer {
        candidates.push(Box::new(timer::TimerModule::new()));
    }
    if cfg.system {
        candidates.push(Box::new(stats::StatsModule::new()));
    }
    if cfg.do_not_disturb {
        candidates.push(Box::new(dnd::DndModule::new()));
    }
    if cfg.calendar {
        candidates.push(Box::new(calendar::CalendarModule::new()));
    }
    if cfg.color_picker {
        candidates.push(Box::new(colorpicker::ColorPickerModule::new()));
    }
    if cfg.launcher {
        candidates.push(Box::new(launcher::LauncherModule::new()));
    }
    if cfg.peripherals {
        candidates.push(Box::new(peripheral::PeripheralModule::new()));
    }

    let mut started = Vec::with_capacity(candidates.len());
    for mut m in candidates {
        match m.start(tx.clone()) {
            Ok(()) => started.push(m),
            Err(e) => warn!("{} failed to start: {e:#}", m.name()),
        }
    }
    started
}
