pub mod media;
pub mod microphone;
pub mod peripheral;
pub mod volume;

use anyhow::Result;
use crossbeam_channel::Sender;
use tracing::warn;

/// Events emitted by any module to the main app loop.
#[derive(Debug, Clone)]
pub enum ModuleEvent {
    Media(media::MediaState),
    Volume(volume::VolumeState),
    Microphone(microphone::MicState),
    Peripheral(Vec<peripheral::PeripheralDevice>),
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
